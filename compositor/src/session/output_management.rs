//! Screen programs (`wlr-randr`, `kanshi`): `wlr-output-management`. They are told what screens there are and may ask
//! for another arrangement. Like reading the screen, this is not for every program: only one the compositor started for
//! it (`ZOHARA_SCREEN_PROGRAM`) may, or all with `ZOHARA_ALLOW_SCREEN_CONFIG=1`.

use std::sync::{Arc, Mutex};

use smithay::reexports::{
    wayland_protocols_wlr::output_management::v1::server::{
        zwlr_output_configuration_head_v1::{self as config_head, ZwlrOutputConfigurationHeadV1},
        zwlr_output_configuration_v1::{self as configuration, ZwlrOutputConfigurationV1},
        zwlr_output_head_v1::{self as head, ZwlrOutputHeadV1},
        zwlr_output_manager_v1::{self as manager, ZwlrOutputManagerV1},
        zwlr_output_mode_v1::{self as output_mode, ZwlrOutputModeV1},
    },
    wayland_server::{
        Client, DataInit, DisplayHandle, New, Resource, WEnum,
        backend::ClientId,
        protocol::wl_output::Transform,
    },
};
use smithay::wayland::{Dispatch2, GlobalDispatch2};

use crate::{
    screens::{ModeInfo, Rules, Wish},
    state::{ClientState, State},
};

/// What a program is told about one screen.
#[derive(Debug, Clone, PartialEq)]
pub struct HeadInfo {
    pub name: String,
    pub millimetres: (i32, i32),
    pub modes: Vec<ModeInfo>,
    pub preferred: usize,
    pub enabled: bool,
    pub mode: usize,
    pub position: (i32, i32),
    pub scale: f64,
    pub transform: smithay::utils::Transform,
}

struct SentHead {
    info: HeadInfo,
    resource: ZwlrOutputHeadV1,
    modes: Vec<ZwlrOutputModeV1>,
}

struct Listener {
    manager: ZwlrOutputManagerV1,
    heads: Vec<SentHead>,
}

#[derive(Default)]
pub struct Management {
    listeners: Vec<Listener>,
    /// The screens as last told, and the number that goes with that.
    known: Vec<HeadInfo>,
    serial: u32,
}

impl Management {
    pub fn new(dh: &DisplayHandle) -> Self {
        dh.create_global::<State, ZwlrOutputManagerV1, _>(4, ManagerGlobal);
        Self::default()
    }

    /// The screens changed (or may have): every listening program is told what did.
    pub fn announce(&mut self, dh: &DisplayHandle, now: Vec<HeadInfo>) {
        if now == self.known {
            return;
        }
        self.known = now;
        self.serial = self.serial.wrapping_add(1);
        let (known, serial) = (&self.known, self.serial);
        for listener in &mut self.listeners {
            tell(dh, listener, known);
            listener.manager.done(serial);
        }
    }
}

/// Brings one program up to date with as few events as possible: a screen that is still there keeps its objects.
fn tell(dh: &DisplayHandle, listener: &mut Listener, now: &[HeadInfo]) {
    listener.heads.retain(|sent| {
        let stays = now.iter().any(|h| h.name == sent.info.name && h.modes == sent.info.modes);
        if !stays {
            sent.modes.iter().for_each(|m| m.finished());
            sent.resource.finished();
        }
        stays
    });
    let Some(client) = listener.manager.client() else { return };
    let version = listener.manager.version();
    for info in now {
        if let Some(sent) = listener.heads.iter_mut().find(|s| s.info.name == info.name) {
            if sent.info != *info {
                sent.info = info.clone();
                state_of(sent);
            }
            continue;
        }
        let Ok(resource) = client.create_resource::<ZwlrOutputHeadV1, _, State>(dh, version, HeadData(info.name.clone())) else { continue };
        listener.manager.head(&resource);
        resource.name(info.name.clone());
        resource.description(info.name.clone());
        if info.millimetres.0 > 0 && info.millimetres.1 > 0 {
            resource.physical_size(info.millimetres.0, info.millimetres.1);
        }
        let mut modes = Vec::new();
        for (index, m) in info.modes.iter().enumerate() {
            let data = ModeData { head: info.name.clone(), mode: *m };
            let Ok(mode) = client.create_resource::<ZwlrOutputModeV1, _, State>(dh, version.min(3), data) else { continue };
            resource.mode(&mode);
            mode.size(m.width, m.height);
            mode.refresh(m.refresh);
            if index == info.preferred {
                mode.preferred();
            }
            modes.push(mode);
        }
        if version >= 2 {
            resource.make("Unknown".into());
            resource.model("Unknown".into());
        }
        let sent = SentHead { info: info.clone(), resource, modes };
        state_of(&sent);
        listener.heads.push(sent);
    }
}

fn state_of(sent: &SentHead) {
    let (head, info) = (&sent.resource, &sent.info);
    head.enabled(i32::from(info.enabled));
    if !info.enabled {
        return;
    }
    if let Some(mode) = sent.modes.get(info.mode) {
        head.current_mode(mode);
    }
    head.position(info.position.0, info.position.1);
    head.transform(info.transform.into());
    head.scale(info.scale);
    if head.version() >= 4 {
        head.adaptive_sync(head::AdaptiveSyncState::Disabled);
    }
}

struct ManagerGlobal;
struct ManagerData;
struct HeadData(String);
struct ModeData {
    head: String,
    mode: ModeInfo,
}

/// The transform a program names, as the screen's own.
fn turn_of_wire(t: Transform) -> smithay::utils::Transform {
    use smithay::utils::Transform as Turn;
    match t {
        Transform::Normal => Turn::Normal,
        Transform::_90 => Turn::_90,
        Transform::_180 => Turn::_180,
        Transform::_270 => Turn::_270,
        Transform::Flipped => Turn::Flipped,
        Transform::Flipped90 => Turn::Flipped90,
        Transform::Flipped180 => Turn::Flipped180,
        Transform::Flipped270 => Turn::Flipped270,
        _ => Turn::Normal,
    }
}

/// What one head of a configuration asks.
#[derive(Debug, Default)]
struct Asked {
    wish: Wish,
    transform_set: bool,
    adaptive_set: bool,
    /// Something this compositor cannot do.
    impossible: bool,
}

#[derive(Default)]
struct Draft {
    /// In the order they were named; `None` switches the screen off.
    heads: Vec<(String, Option<Arc<Mutex<Asked>>>)>,
    used: bool,
}

struct ConfigData {
    serial: u32,
    draft: Mutex<Draft>,
}

struct ConfigHeadData {
    head: String,
    asked: Arc<Mutex<Asked>>,
}

fn may_configure(client: &Client) -> bool {
    crate::x11::may_use(client)
        && (std::env::var_os("ZOHARA_ALLOW_SCREEN_CONFIG").is_some_and(|v| v == "1")
            || client.get_data::<ClientState>().is_some_and(|c| c.screen_program))
}

impl GlobalDispatch2<ZwlrOutputManagerV1, State> for ManagerGlobal {
    fn bind(&self, state: &mut State, dh: &DisplayHandle, _client: &Client, resource: New<ZwlrOutputManagerV1>, data_init: &mut DataInit<'_, State>) {
        let manager = data_init.init(resource, ManagerData);
        let management = &mut state.management;
        let mut listener = Listener { manager, heads: Vec::new() };
        tell(dh, &mut listener, &management.known);
        listener.manager.done(management.serial);
        management.listeners.push(listener);
    }

    fn can_view(&self, client: &Client) -> bool {
        may_configure(client)
    }
}

impl Dispatch2<ZwlrOutputManagerV1, State> for ManagerData {
    fn request(&self, state: &mut State, _client: &Client, resource: &ZwlrOutputManagerV1, request: manager::Request, _dh: &DisplayHandle, data_init: &mut DataInit<'_, State>) {
        match request {
            manager::Request::CreateConfiguration { id, serial } => {
                data_init.init(id, ConfigData { serial, draft: Mutex::default() });
            }
            manager::Request::Stop => {
                state.management.listeners.retain(|l| &l.manager != resource);
                resource.finished();
            }
            _ => {}
        }
    }

    fn destroyed(&self, state: &mut State, _client: ClientId, resource: &ZwlrOutputManagerV1) {
        state.management.listeners.retain(|l| &l.manager != resource);
    }
}

impl Dispatch2<ZwlrOutputHeadV1, State> for HeadData {
    fn request(&self, _: &mut State, _: &Client, _: &ZwlrOutputHeadV1, _: head::Request, _: &DisplayHandle, _: &mut DataInit<'_, State>) {}
}

impl Dispatch2<ZwlrOutputModeV1, State> for ModeData {
    fn request(&self, _: &mut State, _: &Client, _: &ZwlrOutputModeV1, _: output_mode::Request, _: &DisplayHandle, _: &mut DataInit<'_, State>) {}
}

impl Dispatch2<ZwlrOutputConfigurationV1, State> for ConfigData {
    fn request(&self, state: &mut State, _client: &Client, resource: &ZwlrOutputConfigurationV1, request: configuration::Request, _dh: &DisplayHandle, data_init: &mut DataInit<'_, State>) {
        use configuration::{Error, Request};
        let Ok(mut draft) = self.draft.lock() else { return };
        let (id, head) = match request {
            Request::EnableHead { id, head } => (Some(id), head),
            Request::DisableHead { head } => (None, head),
            Request::Apply => return self.finish(state, resource, &mut draft, true),
            Request::Test => return self.finish(state, resource, &mut draft, false),
            _ => return,
        };
        if draft.used {
            resource.post_error(Error::AlreadyUsed, "this configuration was already used");
            return;
        }
        let Some(name) = head.data::<HeadData>().map(|d| d.0.clone()) else { return };
        if draft.heads.iter().any(|(n, _)| *n == name) {
            resource.post_error(Error::AlreadyConfiguredHead, "this screen was already configured");
            // the object the program asked for still has to exist
            if let Some(id) = id {
                data_init.init(id, ConfigHeadData { head: name, asked: Arc::default() });
            }
            return;
        }
        let asked = id.map(|id| {
            let asked: Arc<Mutex<Asked>> = Arc::default();
            data_init.init(id, ConfigHeadData { head: name.clone(), asked: asked.clone() });
            asked
        });
        draft.heads.push((name, asked));
    }
}

impl ConfigData {
    /// `apply` or only `test`.
    fn finish(&self, state: &mut State, resource: &ZwlrOutputConfigurationV1, draft: &mut Draft, apply: bool) {
        use configuration::Error;
        if draft.used {
            resource.post_error(Error::AlreadyUsed, "this configuration was already used");
            return;
        }
        draft.used = true;
        if self.serial != state.management.serial {
            resource.cancelled();
            return;
        }
        let every_head = state.management.known.iter().all(|h| draft.heads.iter().any(|(n, _)| *n == h.name));
        if !every_head {
            resource.post_error(Error::UnconfiguredHead, "every screen must be enabled or disabled");
            return;
        }
        let mut wanted = Rules::new();
        for (name, asked) in &draft.heads {
            let mut wish = Wish { enabled: Some(false), ..Default::default() };
            if let Some(asked) = asked {
                let Ok(asked) = asked.lock() else { continue };
                if asked.impossible {
                    resource.failed();
                    return;
                }
                wish = Wish { enabled: Some(true), ..asked.wish.clone() };
            }
            wanted.insert(name.clone(), wish);
        }
        match state.configure_screens(wanted, apply) {
            Ok(()) => resource.succeeded(),
            Err(e) => {
                eprintln!("zohara-session: screen arrangement refused: {e}");
                resource.failed();
            }
        }
    }
}

impl Dispatch2<ZwlrOutputConfigurationHeadV1, State> for ConfigHeadData {
    fn request(&self, _state: &mut State, _client: &Client, resource: &ZwlrOutputConfigurationHeadV1, request: config_head::Request, _dh: &DisplayHandle, _data_init: &mut DataInit<'_, State>) {
        use config_head::{Error, Request};
        let Ok(mut asked) = self.asked.lock() else { return };
        let twice = || resource.post_error(Error::AlreadySet, "this was already set");
        match request {
            Request::SetMode { mode } => match mode.data::<ModeData>() {
                Some(data) if data.head == self.head => {
                    if asked.wish.mode.is_some() {
                        return twice();
                    }
                    asked.wish.mode = Some((data.mode.width, data.mode.height, Some(data.mode.refresh)));
                }
                _ => resource.post_error(Error::InvalidMode, "not a mode of this screen"),
            },
            Request::SetCustomMode { width, height, refresh } => {
                if width <= 0 || height <= 0 || refresh < 0 {
                    resource.post_error(Error::InvalidCustomMode, "no such mode");
                } else if asked.wish.mode.is_some() {
                    twice();
                } else {
                    // only one of the screen's own modes, by its size, can be used
                    asked.wish.mode = Some((width, height, (refresh > 0).then_some(refresh)));
                }
            }
            Request::SetPosition { x, y } => {
                if asked.wish.position.is_some() {
                    return twice();
                }
                asked.wish.position = Some((x, y));
            }
            Request::SetTransform { transform } => match transform {
                WEnum::Value(t) => {
                    if asked.transform_set {
                        return twice();
                    }
                    asked.transform_set = true;
                    asked.wish.turn = Some(turn_of_wire(t));
                }
                WEnum::Unknown(_) => resource.post_error(Error::InvalidTransform, "no such transform"),
            },
            Request::SetScale { scale } => {
                if scale <= 0.0 {
                    resource.post_error(Error::InvalidScale, "a scale must be more than 0");
                } else if asked.wish.scale.is_some() {
                    twice();
                } else {
                    asked.wish.scale = Some(scale);
                }
            }
            Request::SetAdaptiveSync { state } => {
                if asked.adaptive_set {
                    return twice();
                }
                asked.adaptive_set = true;
                asked.impossible |= !matches!(state, WEnum::Value(head::AdaptiveSyncState::Disabled));
            }
            _ => {}
        }
    }
}
