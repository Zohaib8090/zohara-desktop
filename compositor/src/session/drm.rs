// Parts adapted from Smithay's anvil example (https://github.com/Smithay/smithay, rev 840be4e6, anvil/src/udev.rs).
// MIT licence, (c) 2017 Victor Berger and Victoria Brekenfeld. See THIRD-PARTY-LICENSES.md.
//! The compositor on the real screen: a session from the system (logind or seatd), the graphics card through DRM/KMS,
//! and the keyboard, mouse and touch screen through libinput. Start it from a text console, not from inside another desktop.
//!
//! The main graphics card draws; other cards with a screen on them are used too. Which screens are on, and where, is
//! worked out in `screens` and carried out here (`arrange`).

use std::{collections::{BTreeMap, HashMap, HashSet}, path::Path, time::Duration};

use smithay::{
    backend::{
        allocator::{
            Fourcc,
            dmabuf::Dmabuf,
            format::FormatSet,
            gbm::{GbmAllocator, GbmBufferFlags, GbmDevice},
        },
        drm::{
            DrmDevice, DrmDeviceFd, DrmEvent, DrmEventMetadata, DrmEventTime, DrmNode, NodeType,
            compositor::{FrameFlags, PrimaryPlaneElement},
            exporter::gbm::GbmFramebufferExporter,
            output::{DrmOutput, DrmOutputManager, DrmOutputRenderElements},
        },
        egl::EGLDevice,
        input::InputEvent,
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::{
            Bind, ExportMem, ImportDma, Offscreen,
            damage::OutputDamageTracker,
            element::{AsRenderElements, surface::WaylandSurfaceRenderElement, utils::{Relocate, RelocateRenderElement}},
            gles::GlesRenderbuffer,
            gles::GlesRenderer,
            multigpu::{GpuManager, MultiRenderer, gbm::GbmGlesBackend},
            utils::Buffer as Picture,
        },
        session::{Event as SessionEvent, Session, libseat::LibSeatSession},
        udev::{UdevBackend, UdevEvent, all_gpus, primary_gpu},
    },
    output::{Mode as WlMode, Output, PhysicalProperties, Subpixel},
    reexports::{
        calloop::{
            EventLoop, LoopHandle,
            timer::{TimeoutAction, Timer},
        },
        drm::control::{Device as ControlDevice, ModeTypeFlags, connector, crtc},
        input::Libinput,
        rustix::fs::OFlags,
        wayland_server::{DisplayHandle, backend::GlobalId},
    },
    utils::{Buffer as BufferCoords, DeviceFd, IsAlive, Logical, Physical, Point, Rectangle, Scale, Size, Transform},
    wayland::{dmabuf::DmabufFeedbackBuilder, image_copy_capture::CaptureFailureReason, presentation::Refresh},
};
use smithay::reexports::input::{AccelProfile, ClickMethod, DeviceCapability, Led, ScrollMethod, SendEventsMode};
use input::{DragLockState, TapButtonMap, ThreeFingerDragState};
use smithay_drm_extras::drm_scanner::{DrmScanEvent, DrmScanner};
use zohara_shm_write::write_picture;

use smithay::desktop::Window;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;

use crate::{
    config::{Acceleration, Config, DragLock, Pointing, ScrollBy, SecondaryClick, TapButtons, Trackpoint},
    frame_timing::{Shown, Timing, refresh_of},
    output_management::HeadInfo,
    screen_memory,
    screens::{self, Head, ModeInfo, Place},
    render::{self, Elements},
    state::State,
};

type Api = GbmGlesBackend<GlesRenderer, DrmDeviceFd>;
type Allocator = GbmAllocator<DrmDeviceFd>;
type Exporter = GbmFramebufferExporter<DrmDeviceFd>;
type Manager = DrmOutputManager<Allocator, Exporter, Sent, DrmDeviceFd>;
type Screen = DrmOutput<Allocator, Exporter, Sent, DrmDeviceFd>;
type Rend<'a> = MultiRenderer<'a, 'a, Api, Api>;

/// What goes with a picture on its way to a screen, until the screen shows it.
struct Sent {
    /// The programs that want to know when.
    timing: Timing,
    /// The programs' own pictures it is drawn from: they are not given back while the card may still read them.
    _read: Vec<Picture>,
}

struct Device {
    manager: Manager,
    scanner: DrmScanner,
    render_node: DrmNode,
    screens: HashMap<crtc::Handle, (Output, Screen)>,
    /// The screens plugged into this card, lit or not.
    plugged: HashMap<crtc::Handle, Plugged>,
    /// What announces each screen to programs.
    announced: HashMap<crtc::Handle, GlobalId>,
    /// Screens whose picture on its way was made while locked.
    sent_locked: HashSet<crtc::Handle>,
    /// The count of refreshes each screen last gave.
    counted: HashMap<crtc::Handle, u64>,
    /// The colour temperature each screen was last given.
    coloured: HashMap<crtc::Handle, Option<u32>>,
    /// Screens that could not be coloured: whether the night light was on its way on or off when it was said.
    complained: HashMap<crtc::Handle, bool>,
}

struct Plugged {
    connector: connector::Info,
    head: Head,
    /// The order in which screens appeared.
    since: u64,
}

/// What a change of screens took back: the screens as they were, and the wishes that held then.
pub struct ScreenUndo {
    places: Vec<Place>,
    rules: screens::Rules,
    /// [`DrmBackend::asked`] once the change was made.
    pub asked: u64,
    /// [`DrmBackend::lid_off`] before the change.
    lid_off: Vec<screens::LidChange>,
}

/// Every window, with its screen and its place on it, and the screens plugged: as it was before a screen goes.
struct Before {
    windows: Vec<(Window, String, (i32, i32))>,
    heads: Vec<Head>,
}

pub struct DrmBackend {
    session: LibSeatSession,
    gpus: GpuManager<Api>,
    primary: DrmNode,
    devices: HashMap<DrmNode, Device>,
    libinput: Libinput,
    /// The main card, waiting to be set up as soon as this session is the one in front.
    waiting: Option<std::path::PathBuf>,
    /// True while another console is in front: nothing can be drawn then, and coming back draws everything again.
    paused: bool,
    /// Whether the input devices have been taken up yet.
    input_started: bool,
    /// The input devices, to set them up again when the settings change.
    devices_in: Vec<smithay::reexports::input::Device>,
    plugged_so_far: u64,
    /// Which lit screen shows whose picture: a mirror's name and the name of the screen it shows.
    mirrors: BTreeMap<String, String>,
    /// Counts the arrangements asked for by the settings file or a screen program.
    asked: u64,
    /// The make, model and serial of the screen last plugged into each connector.
    seen: BTreeMap<String, Option<String>>,
    /// The set of screens whose remembered layout was last looked for (see `screen_memory`); empty before any.
    set_applied: String,
    /// What the lid changed to turn the panel off, to be put back when it opens.
    lid_off: Vec<screens::LidChange>,
    /// Whether the settings file has been looked at: nothing remembered is recalled before.
    settings_read: bool,
    /// The panel named for tests (`ZOHARA_TEST_PANEL`), read once when the session starts.
    test_panel: Option<String>,
}

impl DrmBackend {
    /// Another console is in front.
    pub fn paused(&self) -> bool {
        self.paused
    }
}

/// Colour formats to try, best first.
const COLOR_FORMATS: &[Fourcc] = &[Fourcc::Abgr2101010, Fourcc::Argb2101010, Fourcc::Abgr8888, Fourcc::Argb8888];

pub fn init(event_loop: &mut EventLoop<'static, State>, state: &mut State) -> Result<(), Box<dyn std::error::Error>> {
    // a session from the system: this is what lets a normal user use the screen and the input devices
    let (session, notifier) = LibSeatSession::new().map_err(|e| format!("no session for the screen (start this from a text console, not from inside another desktop): {e}"))?;
    let seat = session.seat();

    let primary_path = primary_gpu(&seat)?.ok_or("no graphics card found")?;
    let primary = DrmNode::from_path(&primary_path)?;
    let gpus = GpuManager::new(GbmGlesBackend::<GlesRenderer, DrmDeviceFd>::default())?;

    // keyboard, mouse and touch: the devices can only be opened while this session is in front, so they are taken up then
    let libinput = Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(session.clone().into());

    state.drm = Some(DrmBackend { session: session.clone(), gpus, primary, devices: HashMap::new(), libinput: libinput.clone(), waiting: None, paused: false, input_started: false, devices_in: Vec::new(), plugged_so_far: 0, mirrors: BTreeMap::new(), asked: 0, seen: BTreeMap::new(), set_applied: String::new(), lid_off: Vec::new(), settings_read: false, test_panel: test_panel() });

    // switching to another text console (Ctrl+Alt+F1...F12)
    let mut vt_session = session.clone();
    state.change_vt = Some(Box::new(move |n| {
        if let Err(e) = vt_session.change_vt(n) {
            eprintln!("zohara-session: could not switch to console {n}: {e}");
        }
    }));

    // our session is paused when the person switches away, and resumed when they come back
    event_loop.handle().insert_source(notifier, move |event, &mut (), state| {
        let Some(b) = state.drm.as_mut() else { return };
        match event {
            SessionEvent::PauseSession => {
                state.capture.give_up(None);
                b.paused = true;
                b.libinput.suspend();
                for d in b.devices.values_mut() {
                    d.manager.pause();
                    d.sent_locked.clear();
                }
                // another console is in front: nothing of ours is seen, so a waiting lock is in effect
                state.lock_screens_dark();
                // a swipe or a held finger does not go on behind another console
                state.drop_gesture();
            }
            SessionEvent::ActivateSession => {
                b.paused = false;
                if b.libinput.resume().is_err() {
                    eprintln!("zohara-session: could not use the input devices again");
                }
                // started while another console was in front: the card and the input devices can only be used now
                if let Some(path) = b.waiting.take() {
                    start_input(state);
                    start_card(state, &path);
                    return;
                }
                for d in b.devices.values_mut() {
                    let _ = d.manager.lock().activate(false);
                    // the other console may have changed the colours
                    d.coloured.clear();
                }
                let wanted: Vec<(DrmNode, crtc::Handle)> = b.devices.iter().flat_map(|(n, d)| d.screens.keys().map(move |c| (*n, *c))).collect();
                for (node, crtc) in wanted {
                    state.handle.insert_idle(move |s| render_screen(s, node, crtc));
                }
                // screens may have been plugged in while another console was in front
                start_other_cards(state);
                state.arrange_screens();
                // and the lid opened
                state.ask_lid();
            }
        }
    })?;

    // the card: now, or when this session comes to the front
    let udev = UdevBackend::new(&seat)?;
    if session.is_active() {
        start_input(state);
        start_card(state, &primary_path);
    } else {
        eprintln!("zohara-session: waiting for this console to be in front");
        state.drm.as_mut().unwrap().waiting = Some(primary_path.clone());
    }
    event_loop.handle().insert_source(udev, |event, _, state| match event {
        UdevEvent::Changed { device_id } => {
            if let Ok(node) = DrmNode::from_dev_id(device_id) {
                let node = node.node_with_type(NodeType::Primary).and_then(Result::ok).unwrap_or(node);
                if state.drm.as_ref().is_some_and(|b| b.devices.contains_key(&node)) {
                    device_changed(state, node);
                } else {
                    // a screen was plugged into a card not in use yet
                    add_other_card(state, node);
                }
            }
        }
        // the main card is never added or removed while we run; a card that is not in use is looked at when it changes
        UdevEvent::Added { .. } | UdevEvent::Removed { .. } => {}
    })?;
    Ok(())
}

/// Takes up the keyboard, mouse and touch devices of this seat.
fn start_input(state: &mut State) {
    let Some(b) = state.drm.as_mut() else { return };
    if b.input_started {
        return;
    }
    b.input_started = true;
    let seat = b.session.seat();
    let mut libinput = b.libinput.clone();
    if libinput.udev_assign_seat(&seat).is_err() {
        eprintln!("zohara-session: could not use the input devices of seat {seat}");
        return;
    }
    let read = state.handle.insert_source(LibinputInputBackend::new(libinput), |event, _, state| {
        match &event {
            InputEvent::DeviceAdded { device } => state.add_device(device.clone()),
            InputEvent::DeviceRemoved { device } => {
                if let Some(b) = state.drm.as_mut() {
                    b.devices_in.retain(|d| d != device);
                }
            }
            _ => {}
        }
        state.process_input_event(event);
    });
    if let Err(e) = read {
        eprintln!("zohara-session: could not read the input devices: {e}");
    }
}

/// Sets up the main graphics card and its screens.
fn start_card(state: &mut State, path: &Path) {
    let Some(node) = state.drm.as_ref().map(|b| b.primary) else { return };
    if let Err(e) = device_added(state, node, path) {
        // without the card there is nothing to see: end, so that the login can offer something else
        eprintln!("zohara-session: could not use {}: {e}", path.display());
        state.failed = true;
        state.loop_signal.stop();
        return;
    }
    // the card opened but no screen could be started: the same
    if state.space.outputs().next().is_none() {
        eprintln!("zohara-session: no screen could be started");
        state.failed = true;
        state.loop_signal.stop();
        return;
    }
    start_other_cards(state);
}

/// Whether the session is to stay on its main card (`ZOHARA_ONLY_PRIMARY_GPU=1`: the way to keep to one card, for
/// example to keep the second one asleep, or to rule it out).
fn only_primary_card() -> bool {
    std::env::var_os("ZOHARA_ONLY_PRIMARY_GPU").is_some_and(|v| v == "1")
}

/// Whether any screen is plugged into this card, as the kernel says (`sys` is normally `/sys/class/drm`, `card` is a
/// name such as `card0`). Nothing is opened, so a card with no screen on it can stay asleep.
fn has_connected_screen(sys: &Path, card: &str) -> bool {
    let prefix = format!("{card}-");
    let Ok(entries) = std::fs::read_dir(sys) else { return false };
    entries.flatten().any(|entry| {
        entry.file_name().to_str().is_some_and(|name| name.starts_with(&prefix))
            && std::fs::read_to_string(entry.path().join("status")).is_ok_and(|status| status.trim() == "connected")
    })
}

/// Sets up the cards other than the main one that have a screen plugged in.
fn start_other_cards(state: &mut State) {
    let Some(seat) = state.drm.as_ref().map(|b| b.session.seat()) else { return };
    let Ok(cards) = all_gpus(&seat) else { return };
    for path in cards {
        if let Ok(node) = DrmNode::from_path(&path) {
            add_other_card(state, node);
        }
    }
}

/// Starts using a card other than the main one, if a screen is plugged into it. A card that cannot be used is left
/// alone: the screens of the main card go on.
fn add_other_card(state: &mut State, node: DrmNode) {
    if only_primary_card() {
        return;
    }
    let Some(b) = state.drm.as_ref() else { return };
    // the card cannot be opened while another console is in front; coming back looks again
    if b.paused || node == b.primary || b.devices.contains_key(&node) || !b.devices.contains_key(&b.primary) {
        return;
    }
    let Some(path) = node.dev_path_with_type(NodeType::Primary) else { return };
    let Some(card) = path.file_name().and_then(|n| n.to_str()).map(str::to_owned) else { return };
    if !has_connected_screen(Path::new("/sys/class/drm"), &card) {
        return;
    }
    match device_added(state, node, &path) {
        Ok(()) => eprintln!("zohara-session: also using graphics card {}", path.display()),
        Err(e) => eprintln!("zohara-session: could not use {}: {e}; going on without it", path.display()),
    }
}

/// The renderer that draws for a screen of the card whose render node is `render`: that card's own for the main card;
/// for any other card the main card's, which also holds the programs' pictures, with the finished picture copied over.
fn renderer_for(gpus: &mut GpuManager<Api>, primary_render: DrmNode, render: DrmNode) -> Result<Rend<'_>, String> {
    if primary_render == render {
        gpus.single_renderer(&render).map_err(|e| e.to_string())
    } else {
        gpus.renderer(&primary_render, &render, Fourcc::Abgr8888).map_err(|e| e.to_string())
    }
}

fn device_added(state: &mut State, node: DrmNode, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let b = state.drm.as_mut().unwrap();
    let fd = b.session.open(path, OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK).map_err(|e| format!("{e:?}"))?;
    let fd = DrmDeviceFd::new(DeviceFd::from(fd));
    let (drm, notifier) = DrmDevice::new(fd.clone(), true)?;
    let gbm = GbmDevice::new(fd.clone())?;

    state.handle.insert_source(notifier, move |event, meta, state| match event {
        DrmEvent::VBlank(crtc) => frame_shown(state, node, crtc, meta.as_ref()),
        DrmEvent::Error(e) => eprintln!("zohara-session: graphics card error: {e}"),
    })?;

    // a card with no separate render node (a virtual machine) renders through its card node
    let render_node = node.node_with_type(NodeType::Render).and_then(Result::ok).unwrap_or(node);
    b.gpus.as_mut().add_node(render_node, gbm.clone())?;
    let renderer = b.gpus.single_renderer(&render_node)?;
    let software = EGLDevice::device_for_display(renderer.as_ref().egl_context().display()).map(|d| d.is_software()).unwrap_or(false);
    let render_formats: FormatSet = renderer.as_ref().egl_context().dmabuf_render_formats().iter().copied().collect();
    let picture_formats = renderer.dmabuf_formats();
    drop(renderer);
    eprintln!("zohara-session: graphics card {} ({})", path.display(), if software { "software drawing" } else { "hardware drawing" });
    // programs that draw with the graphics card hand over their pictures without copying them
    if !software && !state.protocols.offers_gpu_buffers() {
        match DmabufFeedbackBuilder::new(render_node.dev_id(), picture_formats).build() {
            Ok(feedback) => state.protocols.offer_gpu_buffers(&state.display_handle, &feedback),
            Err(e) => eprintln!("zohara-session: programs will draw through shared memory: {e}"),
        }
    }

    let allocator = GbmAllocator::new(gbm.clone(), GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT);
    let exporter = GbmFramebufferExporter::new(gbm.clone(), render_node.into());
    let manager = DrmOutputManager::new(drm, allocator, exporter, Some(gbm), COLOR_FORMATS.iter().copied(), render_formats);
    b.devices.insert(node, Device { manager, scanner: DrmScanner::new(), render_node, screens: HashMap::new(), plugged: HashMap::new(), announced: HashMap::new(), sent_locked: HashSet::new(), counted: HashMap::new(), coloured: HashMap::new(), complained: HashMap::new() });
    // and say when they are done drawing them; the main card is the first one here
    if state.protocols.offers_gpu_buffers() {
        state.offer_explicit_sync(fd);
    }
    device_changed(state, node);
    Ok(())
}

impl State {
    /// Whether the graphics card can show a picture a program made on it.
    pub fn import_gpu_buffer(&mut self, buffer: &Dmabuf) -> bool {
        let Some(b) = self.drm.as_mut() else { return false };
        let Some(render_node) = b.devices.get(&b.primary).map(|d| d.render_node) else { return false };
        b.gpus.single_renderer(&render_node).is_ok_and(|mut r| r.import_dmabuf(buffer, None).is_ok())
    }
}

impl State {
    /// Sets each screen's colours to the night light's now. Called every round, so a fade moves even with no picture.
    pub fn sync_colours(&mut self, now: std::time::Instant) {
        let wanted = self.night_kelvin(now);
        let target = self.night_wanted.unwrap_or(false);
        // a dark screen is coloured when it is on again
        if self.idle.screens_off {
            return;
        }
        let Some(b) = self.drm.as_mut().filter(|b| !b.paused) else { return };
        for d in b.devices.values_mut() {
            let crtcs: Vec<crtc::Handle> = d.screens.keys().copied().collect();
            for crtc in crtcs {
                if d.coloured.get(&crtc).copied().unwrap_or(None) != wanted {
                    // noted even if it fails, so it is not tried again at every round
                    d.coloured.insert(crtc, wanted);
                    if let Err(e) = colour(d.manager.device(), crtc, wanted) {
                        // said once for each switch, not at every step of its fade
                        if d.complained.insert(crtc, target) != Some(target) {
                            eprintln!("zohara-session: night light: {e}");
                        }
                    }
                }
            }
        }
    }

    /// Gives the screens their usual colours back: the next session would keep what was set.
    pub fn colours_back(&mut self) {
        let Some(b) = self.drm.as_mut().filter(|b| !b.paused) else { return };
        for d in b.devices.values_mut() {
            for (crtc, kelvin) in std::mem::take(&mut d.coloured) {
                if kelvin.is_some() {
                    if let Err(e) = colour(d.manager.device(), crtc, None) {
                        eprintln!("zohara-session: could not put the colours back: {e}");
                    }
                }
            }
        }
    }

    /// Switches one screen off or on by its output name, for a program with the power protocol. The idle timer and the
    /// drawing keep their own rules: a screen is drawn again only when nothing keeps it off. Returns false when the panel
    /// could not be switched off.
    pub fn screen_power_named(&mut self, name: &str, on: bool) -> bool {
        // another console is in front: nothing of ours is seen
        let Some(b) = self.drm.as_mut().filter(|b| !b.paused) else { return true };
        let mut wanted = Vec::new();
        let mut dark = Vec::new();
        let mut done = true;
        for (node, d) in b.devices.iter_mut() {
            for (crtc, (output, screen)) in d.screens.iter_mut() {
                if output.name() != name {
                    continue;
                }
                if on {
                    screen.with_compositor(|c| c.reset_buffers());
                    wanted.push((*node, *crtc));
                } else {
                    match screen.with_compositor(|c| c.clear()) {
                        Ok(()) => {
                            d.sent_locked.remove(crtc);
                            dark.push(output.clone());
                        }
                        Err(e) => {
                            eprintln!("zohara-session: could not switch a screen off: {e}");
                            done = false;
                        }
                    }
                }
            }
        }
        for (node, crtc) in wanted {
            self.handle.insert_idle(move |s| render_screen(s, node, crtc));
        }
        // the same as when all screens go off: no picture of it can be taken, and a lock need not wait for it
        for output in dark {
            self.capture.give_up(Some(&output));
            self.lock_shown_on(&output);
        }
        done
    }

    /// Switches the screens off (nobody is there).
    pub fn screens_off(&mut self) {
        self.capture.give_up(None);
        let Some(b) = self.drm.as_mut().filter(|b| !b.paused) else {
            self.lock_screens_dark();
            return;
        };
        let mut all_dark = true;
        for d in b.devices.values_mut() {
            d.sent_locked.clear();
            for (_, screen) in d.screens.values_mut() {
                if let Err(e) = screen.with_compositor(|c| c.clear()) {
                    eprintln!("zohara-session: could not switch a screen off: {e}");
                    all_dark = false;
                }
            }
        }
        // a lock being asked for is confirmed only now, and not while a screen may still show the desktop
        if all_dark {
            self.lock_screens_dark();
        }
    }

    pub fn screens_on(&mut self) {
        let Some(b) = self.drm.as_mut().filter(|b| !b.paused) else { return };
        let mut wanted = Vec::new();
        for (node, d) in b.devices.iter_mut() {
            for (crtc, (_, screen)) in d.screens.iter_mut() {
                // everything is drawn again: what was on the screen is gone
                screen.with_compositor(|c| c.reset_buffers());
                wanted.push((*node, *crtc));
            }
        }
        for (node, crtc) in wanted {
            self.handle.insert_idle(move |s| render_screen(s, node, crtc));
        }
    }

    /// The lit screens that mirror another: they are not in the space.
    pub fn mirror_outputs(&self) -> Vec<Output> {
        let Some(b) = self.drm.as_ref() else { return Vec::new() };
        let lit = b.devices.values().flat_map(|d| d.screens.values().map(|(o, _)| o));
        lit.filter(|o| b.mirrors.contains_key(&o.name())).cloned().collect()
    }

    /// The screen the touch screen `device` (its system name) lies on, when that can be told.
    pub fn touched_screen(&self, device: &str) -> Option<Output> {
        let b = self.drm.as_ref()?;
        let device = b.devices_in.iter().find(|d| d.sysname() == device)?;
        let outputs: Vec<&Output> = self.space.outputs().collect();
        let sizes: Vec<_> = outputs
            .iter()
            .map(|o| {
                let mm = o.physical_properties().size;
                (o.name(), (f64::from(mm.w), f64::from(mm.h)))
            })
            .collect();
        let named = device.output_name();
        let i = screens::touch_screen(device.size(), named.as_deref(), &sizes)?;
        outputs.get(i).map(|o| (*o).clone())
    }

    /// Whether this screen is being drawn now.
    pub fn screen_is_drawn(&self, output: &Output) -> bool {
        !self.idle.screens_off
            && !self.power.off.contains(&output.name())
            && self.drm.as_ref().is_some_and(|b| !b.paused && b.devices.values().any(|d| d.screens.values().any(|(o, _)| o == output)))
    }

    fn add_device(&mut self, mut device: smithay::reexports::input::Device) {
        set_up_device(&mut device, &self.config, self.touchpad_off, self.touch.off);
        if let Some(b) = self.drm.as_mut() {
            b.devices_in.push(device);
        }
    }

    /// The lights of the keyboards show the state of the keyboard: Num, Caps and Scroll Lock.
    pub fn show_leds(&mut self, leds: smithay::input::keyboard::LedState) {
        let Some(b) = self.drm.as_mut() else { return };
        let lit = led_lights(leds);
        for device in b.devices_in.iter_mut().filter(|d| d.has_capability(DeviceCapability::Keyboard)) {
            device.led_update(lit);
        }
    }

    /// Mouse and touchpad settings, again.
    pub fn configure_devices(&mut self) {
        let Some(b) = self.drm.as_mut() else { return };
        for device in &mut b.devices_in {
            set_up_device(device, &self.config, self.touchpad_off, self.touch.off);
        }
    }

    /// Whether there is a touchpad that can be switched off.
    pub fn has_touchpad(&self) -> bool {
        self.drm.as_ref().is_some_and(|b| b.devices_in.iter().any(|d| d.config_tap_finger_count() > 0))
    }

    /// Whether there is a touch screen (one that can be switched off).
    pub fn has_touch_screen(&self) -> bool {
        self.drm.as_ref().is_some_and(|b| b.devices_in.iter().any(|d| d.has_capability(DeviceCapability::Touch)))
    }

    /// Whether a keyboard, a mouse or a touchpad is there to use instead of a touch screen. A power button or a lid is a
    /// "keyboard" to libinput too, so a keyboard must have letters.
    pub fn touch_has_other_input(&self) -> bool {
        const KEY_A: u32 = 30;
        self.drm.as_ref().is_some_and(|b| {
            b.devices_in.iter().any(|d| {
                (d.has_capability(DeviceCapability::Keyboard) && d.keyboard_has_key(KEY_A).unwrap_or(false))
                    || (d.has_capability(DeviceCapability::Pointer) && !d.has_capability(DeviceCapability::Touch))
            })
        })
    }
}

/// The lights a keyboard should show, as libinput takes them.
fn led_lights(leds: smithay::input::keyboard::LedState) -> Led {
    let mut lit = Led::empty();
    lit.set(Led::NUMLOCK, leds.num == Some(true));
    lit.set(Led::CAPSLOCK, leds.caps == Some(true));
    lit.set(Led::SCROLLLOCK, leds.scroll == Some(true));
    lit
}

/// What a device cannot do is left alone.
fn set_up_device(device: &mut smithay::reexports::input::Device, config: &Config, touchpad_off: bool, touch_off: bool) {
    // a touch screen is switched off at the device where the device offers it; the compositor drops its touches too
    if device.has_capability(DeviceCapability::Touch) {
        let modes = device.config_send_events_modes();
        if modes.contains(SendEventsMode::DISABLED) {
            let _ = device.config_send_events_set_mode(if touch_off { SendEventsMode::DISABLED } else { SendEventsMode::ENABLED });
        }
    }
    let touchpad = device.config_tap_finger_count() > 0;
    let wanted = if touchpad { &config.touchpad } else { &config.mouse };
    let stick = !touchpad && is_pointing_stick(device.sysname());
    let plan = pointer_plan(wanted, stick.then_some(&config.trackpoint), &offer(device));
    apply(device, &plan);
    if touchpad {
        let _ = device.config_tap_set_enabled(wanted.tap);
        if device.config_dwt_is_available() {
            let _ = device.config_dwt_set_enabled(wanted.disable_while_typing);
        }
        // the touchpad key, else libinput turns the touchpad off while an external mouse is there, when the device can
        let modes = device.config_send_events_modes();
        let mode = if touchpad_off {
            SendEventsMode::DISABLED
        } else if wanted.off_with_mouse && modes.contains(SendEventsMode::DISABLED_ON_EXTERNAL_MOUSE) {
            SendEventsMode::DISABLED_ON_EXTERNAL_MOUSE
        } else {
            SendEventsMode::ENABLED
        };
        if modes.intersects(SendEventsMode::DISABLED | SendEventsMode::DISABLED_ON_EXTERNAL_MOUSE) {
            let _ = device.config_send_events_set_mode(mode);
        }
        if let Some(method) = wanted_click_method(wanted.secondary_click, &device.config_click_methods()) {
            let _ = device.config_click_set_method(method);
        }
    }
    if device.config_scroll_has_natural_scroll() {
        let _ = device.config_scroll_set_natural_scroll_enabled(plan.natural_scroll);
    }
    if device.config_accel_is_available() {
        if let Some(profile) = wanted_accel_profile(plan.acceleration, &device.config_accel_profiles()) {
            let _ = device.config_accel_set_profile(profile);
        }
        let _ = device.config_accel_set_speed(plan.speed);
    }
    if device.config_left_handed_is_available() {
        let _ = device.config_left_handed_set(wanted.left_handed);
    }
}

/// What a device offers, and what it does of its own, for the choices that are left out.
#[derive(Debug, Clone, Default)]
struct Offer {
    tap_fingers: u32,
    drag: bool,
    drag_lock: Option<DragLockState>,
    tap_buttons: Option<TapButtonMap>,
    scroll_methods: Vec<ScrollMethod>,
    scroll: Option<ScrollMethod>,
    /// The device can ignore the touchpad while the stick is used, and whether it does by itself.
    dwtp: Option<bool>,
    middle: Option<bool>,
    drag3_fingers: u32,
    drag3: Option<ThreeFingerDragState>,
}

/// The values to apply. None: the device has no such choice and is left alone.
#[derive(Debug, Clone, PartialEq, Default)]
struct Plan {
    drag: Option<bool>,
    drag_lock: Option<DragLockState>,
    tap_buttons: Option<TapButtonMap>,
    scroll: Option<ScrollMethod>,
    dwtp: Option<bool>,
    middle: Option<bool>,
    drag3: Option<ThreeFingerDragState>,
    natural_scroll: bool,
    speed: f64,
    acceleration: Option<Acceleration>,
}

/// The settings for one device: `wanted` is [touchpad] for a touchpad and [mouse] otherwise, `stick` is [trackpoint] for
/// a pointing stick. A choice left out is the device's own, so a removed key goes back; one the device lacks is skipped.
fn pointer_plan(wanted: &Pointing, stick: Option<&Trackpoint>, offer: &Offer) -> Plan {
    let tap = offer.tap_fingers > 0;
    let scroll = match wanted.scroll_method {
        Some(ScrollBy::TwoFinger) => Some(ScrollMethod::TwoFinger),
        Some(ScrollBy::Edge) => Some(ScrollMethod::Edge),
        Some(ScrollBy::None) => Some(ScrollMethod::NoScroll),
        None => offer.scroll,
    };
    let drag_lock = match wanted.drag_lock {
        Some(DragLock::Off) => Some(DragLockState::Disabled),
        Some(DragLock::Timeout) => Some(DragLockState::EnabledTimeout),
        Some(DragLock::Sticky) => Some(DragLockState::EnabledSticky),
        None => offer.drag_lock,
    };
    let tap_buttons = match wanted.tap_buttons {
        Some(TapButtons::LeftRightMiddle) => Some(TapButtonMap::LeftRightMiddle),
        Some(TapButtons::LeftMiddleRight) => Some(TapButtonMap::LeftMiddleRight),
        None => offer.tap_buttons,
    };
    Plan {
        drag: tap.then(|| wanted.tap_drag.unwrap_or(offer.drag)),
        drag_lock: drag_lock.filter(|_| tap),
        tap_buttons: tap_buttons.filter(|_| tap),
        // a mouse and a stick keep their button scrolling: [touchpad] is the only section with this key
        scroll: scroll.filter(|method| tap && offer.scroll_methods.iter().chain([&ScrollMethod::NoScroll]).any(|m| m == method)),
        dwtp: offer.dwtp.map(|own| wanted.disable_while_trackpointing.unwrap_or(own)),
        middle: offer.middle.map(|own| stick.and_then(|s| s.middle_emulation).or(wanted.middle_emulation).unwrap_or(own)),
        drag3: offer.drag3.filter(|_| offer.drag3_fingers >= 3).map(|own| if wanted.three_finger_drag { ThreeFingerDragState::EnabledThreeFinger } else { own }),
        natural_scroll: stick.and_then(|s| s.natural_scroll).unwrap_or(wanted.natural_scroll),
        speed: stick.and_then(|s| s.speed).unwrap_or(wanted.speed),
        acceleration: stick.and_then(|s| s.acceleration).or(wanted.acceleration),
    }
}

fn offer(device: &smithay::reexports::input::Device) -> Offer {
    let tap_fingers = device.config_tap_finger_count();
    let drag3_fingers = device.config_3fg_drag_get_finger_count();
    Offer {
        tap_fingers,
        drag: tap_fingers > 0 && device.config_tap_default_drag_enabled(),
        drag_lock: (tap_fingers > 0).then(|| device.config_tap_default_drag_lock_enabled()),
        tap_buttons: device.config_tap_default_button_map(),
        scroll_methods: device.config_scroll_methods(),
        scroll: device.config_scroll_default_method(),
        dwtp: device.config_dwtp_is_available().then(|| device.config_dwtp_default_enabled()),
        middle: device.config_middle_emulation_is_available().then(|| device.config_middle_emulation_default_enabled()),
        drag3_fingers,
        drag3: (drag3_fingers >= 3).then(|| device.config_3fg_drag_get_default_enabled()),
    }
}

/// The choices a device refuses are left as they are.
fn apply(device: &mut smithay::reexports::input::Device, plan: &Plan) {
    if let Some(on) = plan.drag {
        let _ = device.config_tap_set_drag_enabled(on);
    }
    if let Some(lock) = plan.drag_lock {
        let _ = device.config_tap_set_drag_lock_enabled(lock);
    }
    if let Some(map) = plan.tap_buttons {
        let _ = device.config_tap_set_button_map(map);
    }
    if let Some(method) = plan.scroll {
        let _ = device.config_scroll_set_method(method);
    }
    if let Some(on) = plan.dwtp {
        let _ = device.config_dwtp_set_enabled(on);
    }
    if let Some(on) = plan.middle {
        let _ = device.config_middle_emulation_set_enabled(on);
    }
    if let Some(state) = plan.drag3 {
        let _ = device.config_3fg_drag_set_enabled(state);
    }
}

/// Whether udev calls this event device a pointing stick (what libinput itself goes by). Button scrolling alone does not
/// tell: a mouse with a middle button and no wheel has it too.
fn is_pointing_stick(sysname: &str) -> bool {
    stick_by_udev(Path::new("/sys/class/input"), Path::new("/run/udev/data"), sysname)
}

fn stick_by_udev(sys: &Path, udev: &Path, sysname: &str) -> bool {
    let read = |path: std::path::PathBuf| {
        use std::io::Read;
        let mut text = String::new();
        std::fs::File::open(path).ok()?.take(64 * 1024).read_to_string(&mut text).ok()?;
        Some(text)
    };
    // "13:67"
    let Some(dev) = read(sys.join(sysname).join("dev")) else { return false };
    let dev = dev.trim();
    if !dev.chars().all(|c| c.is_ascii_digit() || c == ':') {
        return false;
    }
    read(udev.join(format!("c{dev}"))).is_some_and(|text| text.lines().any(|l| l == "E:ID_INPUT_POINTINGSTICK=1"))
}

/// The click method that gives the secondary click, if the touchpad has it.
fn wanted_click_method(secondary: SecondaryClick, available: &[ClickMethod]) -> Option<ClickMethod> {
    let method = match secondary {
        SecondaryClick::TwoFingers => ClickMethod::Clickfinger,
        SecondaryClick::Corner => ClickMethod::ButtonAreas,
    };
    available.contains(&method).then_some(method)
}

/// The acceleration profile the person chose, if the device has it. Nothing chosen: the device keeps its own.
fn wanted_accel_profile(wanted: Option<Acceleration>, available: &[AccelProfile]) -> Option<AccelProfile> {
    let profile = match wanted? {
        Acceleration::Adaptive => AccelProfile::Adaptive,
        Acceleration::Flat => AccelProfile::Flat,
    };
    available.contains(&profile).then_some(profile)
}

/// Looks at which screens are connected, and arranges them anew when that changed.
fn device_changed(state: &mut State, node: DrmNode) {
    let events: Vec<DrmScanEvent> = {
        let Some(d) = state.drm.as_mut().and_then(|b| b.devices.get_mut(&node)) else { return };
        match d.scanner.scan_connectors(d.manager.device()) {
            Ok(result) => result.iter().collect(),
            Err(e) => {
                eprintln!("zohara-session: could not look for screens: {e}");
                return;
            }
        }
    };
    let before = state.before_screens_change();
    let mut changed = false;
    let mut removed = false;
    for event in events {
        match event {
            DrmScanEvent::Connected { connector, crtc: Some(crtc) } => {
                changed = true;
                screen_plugged(state, node, connector, crtc);
            }
            DrmScanEvent::Disconnected { crtc: Some(crtc), .. } => {
                changed = true;
                removed = true;
                // the screen is still plugged while it goes: its names are kept with its windows
                screen_removed(state, node, crtc, &before);
                if let Some(d) = state.drm.as_mut().and_then(|b| b.devices.get_mut(&node)) {
                    d.plugged.remove(&crtc);
                }
            }
            _ => {}
        }
    }
    if changed {
        state.arrange_screens();
        state.lid_follows_screens(removed);
    }
}

fn screen_plugged(state: &mut State, node: DrmNode, connector: connector::Info, crtc: crtc::Handle) {
    let Some(b) = state.drm.as_mut() else { return };
    let Some(d) = b.devices.get_mut(&node) else { return };
    let modes: Vec<ModeInfo> = connector
        .modes()
        .iter()
        .map(|m| {
            let m = WlMode::from(*m);
            ModeInfo { width: m.size.w, height: m.size.h, refresh: m.refresh }
        })
        .collect();
    if modes.is_empty() {
        return;
    }
    let preferred = connector.modes().iter().position(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED)).unwrap_or(0);
    let name = format!("{}-{}", connector.interface().as_str(), connector.interface_id());
    let pixels = (modes[preferred].width, modes[preferred].height);
    let built_in = matches!(connector.interface(), connector::Interface::EmbeddedDisplayPort | connector::Interface::LVDS | connector::Interface::DSI);
    let size_mm = test_screen_mm().or_else(|| connector.size());
    let dpi = screens::dpi(size_mm, pixels);
    let dpi_scale = screens::dpi_scale(size_mm, pixels, built_in);
    let alias = identity(d.manager.device(), &connector).map(|i| i.text());
    if let Some(alias) = &alias {
        eprintln!("zohara-session: screen {name} is \"{alias}\"");
    }
    b.plugged_so_far += 1;
    let another = b.seen.insert(name.clone(), alias.clone()).is_some_and(|before| before != alias);
    d.plugged.insert(crtc, Plugged { connector, head: Head { name: name.clone(), modes, preferred, alias, dpi, dpi_scale }, since: b.plugged_so_far });
    if another {
        screens::forget_wish(&mut state.screen_rules, &state.file_screens, &name);
    }
}

/// The panel named by `ZOHARA_TEST_PANEL`, for tests in a virtual machine. Empty and overlong names are not used.
fn test_panel() -> Option<String> {
    std::env::var("ZOHARA_TEST_PANEL").ok().filter(|v| !v.is_empty() && v.len() <= 64 && !v.chars().any(char::is_control))
}

/// The size in millimetres named by `ZOHARA_TEST_SCREEN_MM=WxH`, for tests in a virtual machine.
fn test_screen_mm() -> Option<(u32, u32)> {
    let text = std::env::var("ZOHARA_TEST_SCREEN_MM").ok()?;
    let (w, h) = text.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

/// The make, model and serial number of a screen, from its EDID. None when the card does not give one.
fn identity(device: &impl ControlDevice, connector: &connector::Info) -> Option<crate::edid::Ident> {
    let props = device.get_properties(connector.handle()).ok()?;
    let blob = props.iter().find_map(|(id, value)| (device.get_property(*id).ok()?.name().to_bytes() == b"EDID").then_some(*value))?;
    crate::edid::parse(&device.get_property_blob(blob).ok()?)
}

/// The plugged screens, oldest first.
fn plugged(b: &DrmBackend) -> Vec<(DrmNode, crtc::Handle, &Plugged)> {
    let mut all: Vec<_> = b.devices.iter().flat_map(|(n, d)| d.plugged.iter().map(move |(c, p)| (*n, *c, p))).collect();
    all.sort_by_key(|(_, _, p)| p.since);
    all
}

impl State {
    /// The make, model and serial number of a screen, when its card told them.
    pub fn screen_identity(&self, output: &Output) -> Option<String> {
        self.drm.as_ref()?.seen.get(&output.name())?.clone()
    }

    fn heads(&self) -> Vec<Head> {
        self.drm.as_ref().map(|b| plugged(b).iter().map(|(_, _, p)| p.head.clone()).collect()).unwrap_or_default()
    }

    /// Each screen as it is now; what [`screens::plan`] would be told to leave everything alone.
    fn screens_now(&self) -> Vec<Place> {
        let Some(b) = self.drm.as_ref() else { return Vec::new() };
        let usual = self.chosen_scale();
        plugged(b)
            .into_iter()
            .map(|(node, crtc, p)| {
                let lit = b.devices.get(&node).and_then(|d| d.screens.get(&crtc)).map(|(o, _)| o);
                let wish = screens::wish_for(&self.screen_rules, &p.head);
                let mode = lit
                    .and_then(|o| o.current_mode())
                    .and_then(|m| p.head.modes.iter().position(|i| (i.width, i.height, i.refresh) == (m.size.w, m.size.h, m.refresh)))
                    .unwrap_or(p.head.preferred);
                Place {
                    name: p.head.name.clone(),
                    enabled: lit.is_some(),
                    mode,
                    position: lit.map(|o| (o.current_location().x, o.current_location().y)).unwrap_or_default(),
                    scale: lit.map(|o| o.current_scale().fractional_scale()).unwrap_or_else(|| screens::scale_for(&p.head, wish.and_then(|w| w.scale), usual)),
                    turn: lit.map(|o| o.current_transform()).or_else(|| wish.and_then(|w| w.turn)).unwrap_or(Transform::Normal),
                    mirror: b.mirrors.get(&p.head.name).cloned(),
                }
            })
            .collect()
    }

    /// The built-in screen's turn as it is lit now, and the turn the settings give it. None when it is not lit, shows
    /// another screen's picture (it has that screen's turn), or another console is in front.
    pub fn panel_turns_now(&self) -> Option<(Transform, Transform)> {
        let b = self.drm.as_ref().filter(|b| !b.paused)?;
        let test = self.test_panel_name();
        let (node, crtc, p) = plugged(b).into_iter().find(|(_, _, p)| screens::is_panel(&p.head.name, test.as_deref()))?;
        // nor while another screen shows the panel's picture: that one would turn with it, and outside screens never turn
        if b.mirrors.contains_key(&p.head.name) || b.mirrors.values().any(|source| *source == p.head.name) {
            return None;
        }
        let lit = b.devices.get(&node).and_then(|d| d.screens.get(&crtc)).map(|(o, _)| o.current_transform())?;
        let settings = screens::wish_for(&self.screen_rules, &p.head).and_then(|w| w.turn).unwrap_or(Transform::Normal);
        Some((lit, settings))
    }

    /// `rules`, but the panel the sensor turned stays as it is lit: arranging the screens anew (a settings change, a
    /// screen plugged in, a screen program) must not turn it back for the sensor to turn it again. `sync_rotation` gives
    /// the settings' turn back once the sensor is no longer followed. Only for planning: `rules` as given are what is kept.
    fn rules_as_turned(&self, rules: &screens::Rules) -> screens::Rules {
        let mut turned = rules.clone();
        if let Some((lit, _)) = self.panel_turns_now().filter(|_| self.rotation.turned()) {
            screens::keep_turn(&mut turned, &self.screen_rules, &self.heads(), self.test_panel_name().as_deref(), lit);
        }
        turned
    }

    /// Turns the built-in screen to `turn` (the sensor's, or the settings'). Nothing is saved: the settings file and the
    /// remembered layout keep what they had, and nobody is asked to keep the screens.
    pub fn turn_panel_now(&mut self, turn: Transform) -> Result<(), String> {
        let test = self.test_panel_name();
        let heads = self.heads();
        let mut rules = self.screen_rules.clone();
        for head in heads.iter().filter(|h| screens::is_panel(&h.name, test.as_deref())) {
            let mut wish = screens::wish_for(&rules, head).cloned().unwrap_or_default();
            wish.turn = Some(turn);
            rules.insert(head.name.clone(), wish);
        }
        // planned anew, not only turned: a panel stood upright is narrower, and the screens beside it move with it
        let (places, _) = screens::plan_anyway(&heads, &rules, self.chosen_scale());
        eprintln!("zohara-session: built-in screen turn {turn:?}");
        self.show_screens(&places)
    }

    /// Screens were plugged or unplugged: there is always an arrangement, and what was asked is followed as far as it
    /// still can be.
    pub fn arrange_screens(&mut self) {
        let heads = self.heads();
        self.recall_layout(&heads);
        let (places, gave_up) = screens::plan_anyway(&heads, &self.rules_as_turned(&self.screen_rules), self.chosen_scale());
        if let Some(why) = gave_up {
            eprintln!("zohara-session: the screens are not arranged as asked: {why}");
        }
        for place in places.iter().filter(|p| p.enabled) {
            let dpi = heads.iter().find(|h| h.name == place.name).and_then(|h| h.dpi);
            eprintln!("zohara-session: screen {} DPI {}, scale {}", place.name, dpi.map_or("unknown".into(), |d| format!("{d:.0}")), place.scale);
        }
        if let Err(e) = self.show_screens(&places) {
            eprintln!("zohara-session: {e}");
        }
    }

    /// A set of screens that was not arranged before: the layout kept for it is used when it lights a screen. The lid
    /// holds its own panel rules until it opens, so nothing is recalled meanwhile.
    fn recall_layout(&mut self, heads: &[Head]) {
        let key = screen_memory::set_key(heads);
        let Some(b) = self.drm.as_mut() else { return };
        if !b.settings_read || key.is_empty() || b.set_applied == key || !b.lid_off.is_empty() {
            return;
        }
        b.set_applied = key.clone();
        let scale = self.chosen_scale();
        let Some(file) = screen_memory::path() else { return };
        let Some(rules) = screen_memory::remembered(heads, &self.file_screens, &file) else { return };
        // the settings file's wishes stay for the screens the memory says nothing about
        let mut merged = self.file_screens.clone();
        for head in heads {
            if screens::wish_for(&rules, head).is_some() {
                merged.remove(&head.name);
                if let Some(alias) = &head.alias {
                    merged.remove(alias);
                }
            }
        }
        merged.extend(rules);
        if screens::plan(heads, &merged, scale).is_ok_and(|p| p.iter().any(|p| p.enabled)) {
            eprintln!("zohara-session: the screens are arranged as kept before for this set");
            self.screen_rules = merged;
        }
    }

    /// The layout just kept on the displays panel (or one that needed no question) is remembered for the screens plugged.
    /// The panel the lid turned off is remembered as it was. Nothing is kept when nothing would be lit.
    pub fn remember_screens(&mut self) {
        let heads = self.heads();
        let mut rules = self.screen_rules.clone();
        if let Some(b) = self.drm.as_ref() {
            screens::lid_restore(&mut rules, &b.lid_off);
        }
        let Ok(places) = screens::plan(&heads, &rules, self.chosen_scale()) else { return };
        if !places.iter().any(|p| p.enabled) {
            return;
        }
        let Some(file) = screen_memory::path() else { return };
        if let Err(e) = screen_memory::remember(&file, &heads, &rules, &self.file_screens, screen_memory::now()) {
            eprintln!("zohara-session: the layout could not be remembered: {e}");
        }
    }

    /// The lid closed: with another screen lit, the laptop's own panel goes dark and its windows move to that screen.
    pub fn lid_closed_panel(&mut self) {
        let Some(test) = self.drm.as_ref().map(|b| b.test_panel.clone()) else { return };
        // a "Keep these screens?" still open goes back first: its count could light the panel under the shut lid
        self.go_back_display();
        let now = self.screens_now();
        let names = screens::lid_panels(&now, test.as_deref());
        if names.is_empty() || self.drm.as_ref().is_some_and(|b| !b.lid_off.is_empty()) {
            return;
        }
        let heads = self.heads();
        let (rules, off) = screens::lid_rules(&heads, &self.screen_rules, &names);
        let places = match screens::plan(&heads, &rules, self.chosen_scale()) {
            Ok(places) => places,
            Err(e) => {
                eprintln!("zohara-session: the panel stays on: {e}");
                return;
            }
        };
        match self.follow_rules(rules, &places, &now) {
            Ok(_) => {
                if let Some(b) = self.drm.as_mut() {
                    b.lid_off = off;
                }
            }
            Err(e) => eprintln!("zohara-session: the panel stays on: {e}"),
        }
    }

    /// The lid opened: the panel goes back to what its wish said.
    pub fn lid_opened_panel(&mut self) {
        let Some(off) = self.drm.as_mut().map(|b| std::mem::take(&mut b.lid_off)) else { return };
        if off.is_empty() {
            return;
        }
        screens::lid_restore(&mut self.screen_rules, &off);
        self.arrange_screens();
    }

    /// Screens came or went, or were arranged anew, under a shut lid: the panel goes dark when another screen is lit, and
    /// is given back when none is. `unplugged` says that a screen was taken away.
    pub fn lid_follows_screens(&mut self, unplugged: bool) {
        if !self.sleep.lid_shut || self.drm.as_ref().is_none_or(|b| b.paused) {
            return;
        }
        // a question asked before the change goes back first
        self.go_back_display();
        let test = self.test_panel_name();
        match screens::lid_step(&self.screens_now(), test.as_deref(), self.panel_held_dark()) {
            screens::LidStep::Darken => self.lid_closed_panel(),
            screens::LidStep::Restore => self.lid_opened_panel(),
            screens::LidStep::Nothing => {}
        }
        if unplugged {
            // does nothing while another screen is lit
            self.suspend_under_shut_lid();
        }
    }

    /// The panel the lid darkened is still held so.
    pub fn panel_held_dark(&self) -> bool {
        self.drm.as_ref().is_some_and(|b| !b.lid_off.is_empty())
    }

    /// The screen a test names as the laptop's panel.
    pub fn test_panel_name(&self) -> Option<String> {
        self.drm.as_ref().and_then(|b| b.test_panel.clone())
    }

    /// The settings file has been looked at (there may be none): what was remembered for the screens is used from here.
    pub fn recall_screens(&mut self) {
        let Some(b) = self.drm.as_mut() else { return };
        b.settings_read = true;
        if !b.paused {
            self.arrange_screens();
        }
    }

    /// The settings file was read. What it asks of the screens is done if it can be; if not, they stay as they are.
    pub fn settings_screens(&mut self) {
        // a screen program's arrangement holds until the file asks something else
        let asked_anew = self.config.screens != self.file_screens;
        if asked_anew {
            self.file_screens = self.config.screens.clone();
            self.screen_rules = self.file_screens.clone();
            // the settings file says what the panel is now; a shut lid darkens it again below
            if let Some(b) = self.drm.as_mut() {
                b.lid_off.clear();
            }
        }
        match screens::plan(&self.heads(), &self.rules_as_turned(&self.screen_rules), self.chosen_scale()) {
            Ok(places) => {
                if asked_anew {
                    self.count_asked();
                }
                if let Err(e) = self.show_screens(&places) {
                    eprintln!("zohara-session: {e}");
                }
                if asked_anew {
                    self.lid_follows_screens(false);
                }
            }
            Err(why) if asked_anew => eprintln!("zohara-session: the screens stay as they are: {why}"),
            // something else changed (the size of everything, say): what was asked earlier is followed as far as it goes
            Err(_) => self.arrange_screens(),
        }
    }

    /// A screen program asks for this. Nothing changes unless all of it can be done (`apply` false only asks).
    pub fn configure_screens(&mut self, wanted: screens::Rules, apply: bool) -> Result<(), String> {
        if self.drm.as_ref().is_none_or(|b| b.paused) {
            return Err("another console is in front".into());
        }
        let heads = self.heads();
        let now = self.screens_now();
        let usual = self.chosen_scale();
        // what is left out stays as it is
        let mut rules = self.screen_rules.clone();
        let mut moved = false;
        for (head, now) in heads.iter().zip(&now) {
            let Some(want) = wanted.get(&head.name) else { continue };
            let current = head.modes[now.mode];
            let kept = screens::wish_for(&rules, head).cloned().unwrap_or_default();
            // a mirror takes its mode, scale, turn and place from the screen it shows: only what it mirrors is kept
            if let Some(mirror) = want.mirror.clone().or(kept.mirror.clone()) {
                let source = wanted.get(&mirror).and_then(|w| w.position);
                if want.mirror.is_none() && screens::asks_of_mirror(want, now, current, source) {
                    return Err(format!("{} mirrors {mirror}: it takes the mode, scale, turn and place of that screen", head.name));
                }
                rules.insert(head.name.clone(), screens::Wish { enabled: want.enabled, mirror: Some(mirror), ..Default::default() });
                continue;
            }
            let new_place = want.position.filter(|p| !now.enabled || *p != now.position);
            moved |= new_place.is_some();
            rules.insert(
                head.name.clone(),
                screens::Wish {
                    enabled: want.enabled,
                    mode: want.mode.or_else(|| now.enabled.then_some((current.width, current.height, Some(current.refresh)))).or(kept.mode),
                    position: want.position.or_else(|| now.enabled.then_some(now.position)).or(kept.position),
                    // a size or a place nobody changed stays free to follow the settings
                    scale: want.scale.filter(|s| *s != now.scale).or(kept.scale),
                    // a turn nobody changed is not kept: the one lit now may be the sensor's (see rotate.rs)
                    turn: want.turn.filter(|t| *t != now.turn).or(kept.turn),
                    mirror: None,
                },
            );
        }
        let planned = self.rules_as_turned(&rules);
        let places = screens::plan(&heads, &planned, usual).or_else(|why| {
            // nobody asked to move anything, but a screen changed size or went off: close up the row
            if moved {
                return Err(why);
            }
            let mut loose = planned.clone();
            loose.values_mut().for_each(|w| w.position = None);
            screens::plan(&heads, &loose, usual).map_err(|_| why)
        })?;
        if !apply {
            return Ok(());
        }
        let previous = self.follow_rules(rules, &places, &now)?;
        // places asked for are remembered as they came out; the others are not pinned
        for place in places.iter().filter(|p| p.enabled && p.mirror.is_none()) {
            let Some(head) = heads.iter().find(|h| h.name == place.name) else { continue };
            // under the connector, or else under its make, model and serial
            let Some(key) = std::iter::once(head.name.clone()).chain(head.alias.clone()).find(|k| self.screen_rules.contains_key(k)) else { continue };
            if let Some(wish) = self.screen_rules.get_mut(&key) {
                wish.position = if moved { Some(place.position) } else { screens::wish_for(&previous, head).and_then(|w| w.position) };
            }
        }
        Ok(())
    }

    /// Puts `places` in place, worked out from `rules`, which hold from then on. The rules before are given back. When it
    /// fails the screens go back to `now`.
    fn follow_rules(&mut self, rules: screens::Rules, places: &[Place], now: &[Place]) -> Result<screens::Rules, String> {
        let previous = std::mem::replace(&mut self.screen_rules, rules);
        if let Err(e) = self.show_screens(places) {
            self.screen_rules = previous;
            if let Err(again) = self.show_screens(now) {
                eprintln!("zohara-session: could not put the screens back: {again}");
                self.arrange_screens();
            }
            return Err(e);
        }
        self.count_asked();
        Ok(previous)
    }

    /// A layout of the displays panel, opened on screen `this` of `names` (the plugged screens in order).
    fn configure_layout(&mut self, names: &[String], layout: screens::Layout, this: usize, apply: bool) -> Result<(), String> {
        let heads = self.heads();
        let mirrored = heads.iter().any(|h| screens::wish_for(&self.screen_rules, h).is_some_and(|w| w.mirror.is_some()));
        if layout != screens::Layout::Mirror && !mirrored {
            return self.configure_screens(screens::lit_rules(names, &layout.lit(names.len(), this)), apply);
        }
        if self.drm.as_ref().is_none_or(|b| b.paused) {
            return Err("another console is in front".into());
        }
        let now = self.screens_now();
        let mode = now.get(this).map_or(0, |p| p.mode);
        let mut rules = screens::mirror_rules(layout, &heads, this, mode, &self.screen_rules, &self.file_screens)?;
        let places = screens::plan(&heads, &rules, self.chosen_scale()).or_else(|_| {
            // the places of the file may need a screen that is off now
            rules.values_mut().for_each(|w| w.position = None);
            screens::plan(&heads, &rules, self.chosen_scale())
        })?;
        if apply { self.follow_rules(rules, &places, &now).map(drop) } else { Ok(()) }
    }

    /// Whether a screen that was lit before the change that gave `undo` shows another mode or picture now.
    pub fn picture_changed(&self, undo: &ScreenUndo) -> bool {
        let now = self.screens_now();
        undo.places.iter().filter(|p| p.enabled).any(|was| now.iter().any(|p| p.name == was.name && p.enabled && (p.mode, &p.mirror) != (was.mode, &was.mirror)))
    }

    /// Each plugged screen's connector name and whether it is lit, in the order they were plugged.
    pub fn screens_lit(&self) -> Vec<(String, bool)> {
        self.screens_now().into_iter().map(|p| (p.name, p.enabled)).collect()
    }

    /// Puts a layout of the displays panel in place, opened on screen `this` of `names`. What it took
    /// back is kept for [`State::go_back_screens`]. Nothing changes when the arrangement cannot be done.
    pub fn light_screens(&mut self, names: &[String], layout: screens::Layout, this: usize) -> Result<ScreenUndo, String> {
        let lid_off = self.drm.as_ref().map(|b| b.lid_off.clone()).unwrap_or_default();
        let mut undo = ScreenUndo { places: self.screens_now(), rules: self.screen_rules.clone(), asked: 0, lid_off };
        self.configure_layout(names, layout, this, true)?;
        // the person chose what every screen shows: the lid no longer holds the panel, so a chosen "off" stays off
        if let Some(b) = self.drm.as_mut() {
            b.lid_off.clear();
        }
        undo.asked = self.screens_asked();
        Ok(undo)
    }

    /// Whether the layout can be put in place (nothing is changed).
    pub fn can_light_screens(&mut self, names: &[String], layout: screens::Layout, this: usize) -> bool {
        self.configure_layout(names, layout, this, false).is_ok()
    }

    /// How many arrangements the settings file and screen programs have asked for.
    pub fn screens_asked(&self) -> u64 {
        self.drm.as_ref().map_or(0, |b| b.asked)
    }

    fn count_asked(&mut self) {
        if let Some(b) = self.drm.as_mut() {
            b.asked += 1;
        }
    }

    /// Puts the screens back as they were before the change that gave `undo`. Not when something newer has been asked
    /// since: that stands. When other screens are plugged than then, the old wishes are followed for those there are.
    pub fn go_back_screens(&mut self, undo: ScreenUndo) {
        if self.screens_asked() != undo.asked {
            return;
        }
        self.screen_rules = undo.rules;
        let same = screens::same_screens(&undo.places, &self.heads());
        if let Some(b) = self.drm.as_mut() {
            b.lid_off = undo.lid_off;
            // other screens are plugged now: the layout kept for this set is looked up again
            if !same {
                b.set_applied.clear();
            }
        }
        if !same {
            self.arrange_screens();
            return;
        }
        if let Err(e) = self.show_screens(&undo.places) {
            eprintln!("zohara-session: could not put the screens back: {e}");
            self.arrange_screens();
        }
    }

    /// Lights, changes and darkens screens until they are as `places` says, and moves what was on them along.
    fn show_screens(&mut self, places: &[Place]) -> Result<(), String> {
        let before = self.layout_of_outputs();
        let had_none = before.is_empty();
        // taken before anything moves: a screen that stays lit may move over the place of one that goes dark
        let was = self.before_screens_change();
        let mut result = Ok(());
        if let Some(b) = self.drm.as_mut() {
            b.mirrors = places.iter().filter(|p| p.enabled).filter_map(|p| Some((p.name.clone(), p.mirror.clone()?))).collect();
        }
        // lit before darkened, so that a failure does not leave nothing
        for place in places.iter().filter(|p| p.enabled) {
            if let Err(e) = light(self, place) {
                result = Err(e);
            }
        }
        // turned or mirrored screens say so in the log (a screen as usual says nothing)
        for place in places.iter().filter(|p| p.enabled && (p.turn != Transform::Normal || p.mirror.is_some())) {
            let mirror = place.mirror.as_deref().map(|m| format!(" mirrors {m}")).unwrap_or_default();
            eprintln!("zohara-session: screen {} turn {:?}{mirror}", place.name, place.turn);
        }
        if result.is_ok() {
            for place in places.iter().filter(|p| !p.enabled) {
                let found = self.drm.as_ref().and_then(|b| plugged(b).into_iter().find(|(_, _, p)| p.head.name == place.name).map(|(n, c, _)| (n, c)));
                if let Some((node, crtc)) = found {
                    screen_removed(self, node, crtc, &was);
                }
            }
        }
        let after = self.layout_of_outputs();
        let lit: Vec<String> = after.iter().map(|(n, _, _)| n.clone()).filter(|n| !before.iter().any(|(b, _, _)| b == n)).collect();
        if after != before {
            for (window, name, at) in was.windows {
                let geo = self.space.outputs().find(|o| o.name() == name).and_then(|o| self.space.output_geometry(o));
                if let Some(geo) = geo {
                    if let Some((_, old, _)) = before.iter().find(|(n, _, _)| *n == name) {
                        crate::windows::carry_restore(&window, geo.loc - old.loc);
                    }
                    self.set_place(&window, geo.loc + smithay::utils::Point::from(at));
                }
            }
            for screen in &lit {
                self.bring_back(screen);
            }
            self.tell_scales();
            if had_none {
                // the pointer starts in the middle of the first screen
                let first = self.space.outputs().next().and_then(|o| self.space.output_geometry(o));
                if let Some(g) = first {
                    let middle = (f64::from(g.loc.x) + f64::from(g.size.w) / 2.0, f64::from(g.loc.y) + f64::from(g.size.h) / 2.0).into();
                    self.pointer_to(middle, smithay::backend::input::InputTime::now());
                }
            } else {
                self.pointer_to(self.pointer_location, smithay::backend::input::InputTime::now());
            }
        }
        // where the system puts the windows is noted once it has put them there
        self.refit();
        self.gather_hidden();
        self.remember_placed();
        self.tell_screen_programs();
        result
    }

    fn before_screens_change(&self) -> Before {
        let windows = self
            .all_windows()
            .filter_map(|w| {
                let output = self.output_for(w)?;
                let at = self.place_of(w) - self.space.output_geometry(&output)?.loc;
                Some((w.clone(), output.name(), (at.x, at.y)))
            })
            .collect();
        Before { windows, heads: self.heads() }
    }

    /// Where a window is now, or will come back to: on which screen, and how.
    fn placed_of(&self, window: &Window) -> Option<screens::Placed> {
        let output = self.output_for(window)?;
        let at = self.place_of(window) - self.space.output_geometry(&output)?.loc;
        let size = window.geometry().size;
        let shape = match crate::windows::mode(window) {
            // a stretched window follows its screen's size, so like a filled one it is not compared by size
            crate::windows::Mode::Normal if crate::windows::stretch_of(window).is_none() => screens::Shape::Free { offset: (at.x, at.y), size: (size.w, size.h) },
            filled => screens::Shape::Filled(filled),
        };
        Some(screens::Placed { screen: output.name(), shape })
    }

    /// A screen is lit again: the windows parked under its names go back to their place on it, if the person has not
    /// moved them since the system put them elsewhere.
    fn bring_back(&mut self, screen: &str) {
        let Some(origin) = self.space.outputs().find(|o| o.name() == screen).and_then(|o| self.space.output_geometry(o)).map(|g| g.loc) else { return };
        let names = screens::names_of(screen, &self.heads());
        let mut aways = std::mem::take(&mut self.away);
        let back = screens::take_back(&mut aways, &names, |w| self.placed_of(w));
        self.away = aways;
        for (window, (x, y)) in back.into_iter().filter(|(w, _)| w.alive()) {
            self.set_place(&window, origin + smithay::utils::Point::from((x, y)));
        }
    }

    /// Notes where the system has put each parked window, once the screens are arranged. Closed windows are forgotten.
    fn remember_placed(&mut self) {
        let mut aways = std::mem::take(&mut self.away);
        screens::note_placed(&mut aways, |w| w.alive(), |w| self.placed_of(w));
        self.away = aways;
    }

    fn layout_of_outputs(&self) -> Vec<(String, Rectangle<i32, smithay::utils::Logical>, f64)> {
        self.space
            .outputs()
            .filter_map(|o| Some((o.name(), self.space.output_geometry(o)?, o.current_scale().fractional_scale())))
            .collect()
    }

    fn tell_screen_programs(&mut self) {
        let now = self.screens_now();
        let Some(b) = self.drm.as_ref() else { return };
        let heads = plugged(b)
            .into_iter()
            .zip(now)
            .map(|((_, _, p), place)| {
                let (w, h) = p.connector.size().unwrap_or((0, 0));
                HeadInfo {
                    name: place.name,
                    millimetres: (w as i32, h as i32),
                    modes: p.head.modes.clone(),
                    preferred: p.head.preferred,
                    enabled: place.enabled,
                    mode: place.mode,
                    position: place.position,
                    scale: place.scale,
                    transform: place.turn,
                }
            })
            .collect();
        self.management.announce(&self.display_handle, heads);
    }
}

/// Makes one screen be lit as `place` says.
fn light(state: &mut State, place: &Place) -> Result<(), String> {
    let State { drm, space, display_handle, power, .. } = state;
    let Some(b) = drm.as_mut() else { return Ok(()) };
    let found = plugged(b).into_iter().find(|(_, _, p)| p.head.name == place.name).map(|(n, c, p)| (n, c, p.connector.clone()));
    let Some((node, crtc, connector)) = found else { return Ok(()) };
    let Some(primary_render) = b.devices.get(&b.primary).map(|p| p.render_node) else { return Err("no graphics card".into()) };
    let paused = b.paused;
    let Some(d) = b.devices.get_mut(&node) else { return Ok(()) };
    let name = place.name.clone();
    let Some(&drm_mode) = connector.modes().get(place.mode) else { return Err(format!("{name} has no such mode")) };
    let wl_mode = WlMode::from(drm_mode);
    let scale = crate::settings::output_scale(place.scale);
    let at = place.position.into();

    // a mirror is not placed on the desktop: it shows the picture of the screen it mirrors
    let mirror = place.mirror.is_some();
    if let Some((output, screen)) = d.screens.get_mut(&crtc) {
        if output.current_mode() != Some(wl_mode) {
            if paused {
                return Err(format!("{name} cannot be changed while another console is in front"));
            }
            let mut renderer = renderer_for(&mut b.gpus, primary_render, d.render_node).map_err(|e| format!("no renderer for {name}: {e}"))?;
            screen
                .use_mode::<_, Elements<Rend<'_>>>(drm_mode, &mut renderer, &DrmOutputRenderElements::default())
                .map_err(|e| format!("{name} cannot show {}x{}: {e}", wl_mode.size.w, wl_mode.size.h))?;
            eprintln!("zohara-session: screen {name} {}x{}", wl_mode.size.w, wl_mode.size.h);
        }
        let output = output.clone();
        output.change_current_state(Some(wl_mode), Some(place.turn), Some(scale), Some(at));
        // a mirror is not a screen to programs: a bar or a lock surface put on it would never be seen
        if mirror {
            space.unmap_output(&output);
            if let Some(global) = d.announced.remove(&crtc) {
                for layer in smithay::desktop::layer_map_for_output(&output).layers() {
                    layer.layer_surface().send_close();
                }
                withdraw(&state.handle, display_handle, global);
                power.forget(&output.name());
            }
        } else {
            space.map_output(&output, at);
            d.announced.entry(crtc).or_insert_with(|| output.create_global::<State>(display_handle));
        }
        smithay::desktop::layer_map_for_output(&output).arrange();
        return Ok(());
    }

    let (width_mm, height_mm) = connector.size().unwrap_or((0, 0));
    let output = Output::new(
        name.clone(),
        PhysicalProperties { size: (width_mm as i32, height_mm as i32).into(), subpixel: Subpixel::Unknown, make: "Unknown".into(), model: "Unknown".into(), serial_number: "Unknown".into() },
    );
    let global = (!mirror).then(|| output.create_global::<State>(display_handle));
    output.set_preferred(wl_mode);
    output.change_current_state(Some(wl_mode), Some(place.turn), Some(scale), Some(at));
    if !mirror {
        space.map_output(&output, at);
    }
    smithay::desktop::layer_map_for_output(&output).arrange();

    let screen = renderer_for(&mut b.gpus, primary_render, d.render_node).map_err(|e| format!("no renderer for {name}: {e}")).and_then(|mut renderer| {
        d.manager
            .lock()
            .initialize_output::<_, Elements<Rend<'_>>>(crtc, drm_mode, &[connector.handle()], &output, None, &mut renderer, &DrmOutputRenderElements::default())
            .map_err(|e| format!("could not start screen {name}: {e}"))
    });
    match screen {
        Ok(screen) => {
            eprintln!("zohara-session: screen {name} {}x{}", wl_mode.size.w, wl_mode.size.h);
            d.screens.insert(crtc, (output, screen));
            if let Some(global) = global {
                d.announced.insert(crtc, global);
            }
        }
        Err(e) => {
            space.unmap_output(&output);
            if let Some(global) = global {
                withdraw(&state.handle, display_handle, global);
            }
            return Err(e);
        }
    }
    state.handle.insert_idle(move |s| render_screen(s, node, crtc));
    Ok(())
}

fn screen_removed(state: &mut State, node: DrmNode, crtc: crtc::Handle, was: &Before) {
    let Some(d) = state.drm.as_mut().and_then(|b| b.devices.get_mut(&node)) else { return };
    d.sent_locked.remove(&crtc);
    d.counted.remove(&crtc);
    d.coloured.remove(&crtc);
    d.complained.remove(&crtc);
    if let Some(global) = d.announced.remove(&crtc) {
        withdraw(&state.handle, &state.display_handle, global);
    }
    if let Some((output, _screen)) = d.screens.remove(&crtc) {
        // its windows are kept, each with its place on it
        let kept = was.windows.iter().filter(|(_, screen, _)| *screen == output.name()).map(|(w, _, at)| (w.clone(), *at)).collect();
        screens::record(&mut state.away, screens::names_of(&output.name(), &was.heads), kept);
        // bars and menus of this screen are told to go; the shell puts them on another if it wants
        for layer in smithay::desktop::layer_map_for_output(&output).layers() {
            layer.layer_surface().send_close();
        }
        state.space.unmap_output(&output);
        state.capture.give_up(Some(&output));
        state.power.forget(&output.name());
        // a lock waiting for this screen's picture must not wait for ever
        state.lock_shown_on(&output);
        eprintln!("zohara-session: screen {} removed", output.name());
    }
}

/// Tells programs a screen is gone. It is taken away for good a little later, so that a program already on its way to
/// using it is not disconnected for that.
fn withdraw(handle: &LoopHandle<'static, State>, display: &DisplayHandle, global: GlobalId) {
    display.disable_global::<State>(global.clone());
    let _ = handle.insert_source(Timer::from_duration(Duration::from_secs(10)), move |_, _, state| {
        state.display_handle.remove_global::<State>(global.clone());
        TimeoutAction::Drop
    });
}

/// Draws one picture on one screen and sends it off.
fn render_screen(state: &mut State, node: DrmNode, crtc: crtc::Handle) {
    // the screen data is taken out of the state while drawing, because drawing reads the rest of the state
    let Some(mut b) = state.drm.take() else { return };
    // a screen a program turned off stays dark until a key, a movement or a lock brings it back
    let program_off = b.devices.get(&node).and_then(|d| d.screens.get(&crtc)).is_some_and(|(o, _)| state.power.off.contains(&o.name()));
    if b.paused || state.idle.screens_off || program_off {
        state.drm = Some(b);
        return;
    }
    take_pictures(&mut b, state, node, crtc);
    sample_colour(&mut b, state, node, crtc);
    let outcome = draw(&mut b, &*state, node, crtc);
    state.drm = Some(b);
    match outcome {
        Some(Ok(true)) => {
            if let Some(output) = output_of(state, node, crtc) {
                state.note_drawn_on(&output);
            }
        }
        None => {}
        // nothing changed on this screen: no screen event will come, so programs waiting to be told that they may draw
        // are told now (one may need that before it can change anything), and we look again shortly
        Some(Ok(false)) => {
            if let Some(output) = output_of(state, node, crtc) {
                state.send_frames(&output);
                state.release_unchanged_on(&output);
            }
            retry_later(state, node, crtc);
        }
        Some(Err(e)) => {
            eprintln!("zohara-session: {e}");
            retry_later(state, node, crtc);
        }
    }
}

/// Draws the pictures the shares wait for now, without waiting for a screen to be drawn (`share.rs`, a first picture).
pub(crate) fn share_now(state: &mut State) {
    let Some(mut b) = state.drm.take() else { return };
    if !b.paused && !state.idle.screens_off {
        let screens: Vec<(DrmNode, crtc::Handle)> = b.devices.iter().flat_map(|(node, d)| d.screens.keys().map(|crtc| (*node, *crtc))).collect();
        for (node, crtc) in screens {
            take_pictures(&mut b, state, node, crtc);
        }
    }
    state.drm = Some(b);
}

/// Draws the pictures of the recordings that run (`record.rs`), whenever their timer says.
pub(crate) fn record_now(state: &mut State) {
    let Some(mut b) = state.drm.take() else { return };
    if !b.paused {
        if let Some(primary_render) = b.devices.get(&b.primary).map(|p| p.render_node) {
            let screens: Vec<Output> = b.devices.values().flat_map(|d| d.screens.values().map(|(output, _)| output.clone())).collect();
            for output in screens {
                let shown = picture_of(state, &b.mirrors, &output);
                match b.gpus.single_renderer(&primary_render) {
                    Ok(mut renderer) => state.draw_takes(renderer.as_mut(), &output, &shown),
                    Err(e) => eprintln!("zohara-session: could not draw what is recorded: {e}"),
                }
            }
        }
    }
    state.drm = Some(b);
}

/// Takes the screenshots asked for of this screen.
fn take_pictures(b: &mut DrmBackend, state: &mut State, node: DrmNode, crtc: crtc::Handle) {
    let Some(primary_render) = b.devices.get(&b.primary).map(|p| p.render_node) else { return };
    let Some(d) = b.devices.get_mut(&node) else { return };
    let Some((output, _)) = d.screens.get(&crtc) else { return };
    let output = output.clone();
    let shown = picture_of(state, &b.mirrors, &output);
    let wanted = state.capture.take_for(&output);
    if wanted.is_empty() && !state.share_waits(&output) {
        return;
    }
    // the picture is made in memory, so the main card, which holds the programs' pictures, draws it for any screen
    let mut renderer = match b.gpus.single_renderer(&primary_render) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("zohara-session: could not take a screenshot: {e}");
            wanted.into_iter().for_each(|w| w.frame.fail(CaptureFailureReason::Unknown));
            return;
        }
    };
    // one drawing serves every request that wants the same thing
    let mut drawn: [Option<Result<(Vec<u8>, Size<i32, Physical>), String>>; 2] = [None, None];
    for want in wanted {
        let gles: &mut GlesRenderer = renderer.as_mut();
        // a window is drawn alone; a screen as it is shown
        let (own, transform);
        // the lock may have come since the picture was asked for
        let made = match &want.window {
            _ if state.lock.locked => {
                want.frame.fail(CaptureFailureReason::Unknown);
                continue;
            }
            None => {
                transform = output.current_transform();
                drawn[usize::from(want.with_pointer)].get_or_insert_with(|| picture(gles, state, &output, &shown, want.with_pointer))
            }
            Some(surface) => {
                transform = Transform::Normal;
                own = window_picture(gles, state, surface);
                &own
            }
        };
        match made {
            Ok((pixels, size)) => {
                if write_picture(&want.frame.buffer(), size.w as usize, size.h as usize, pixels) {
                    // the buffer is the panel's own picture: the transform tells a client how the desktop is turned on it
                    want.frame.success(transform, None, state.start_time.elapsed());
                } else {
                    want.frame.fail(CaptureFailureReason::BufferConstraints);
                }
            }
            Err(e) => {
                eprintln!("zohara-session: could not take a screenshot: {e}");
                want.frame.fail(CaptureFailureReason::Unknown);
            }
        }
    }
    state.serve_shares(renderer.as_mut(), &output, &shown);
}

/// Reads the screen round the colour picker's point, when this screen has it (`colour_picker`).
fn sample_colour(b: &mut DrmBackend, state: &mut State, node: DrmNode, crtc: crtc::Handle) {
    let Some(output) = b.devices.get(&node).and_then(|d| d.screens.get(&crtc)).map(|(output, _)| output.clone()) else { return };
    let Some(area) = state.space.output_geometry(&output) else { return };
    let Some(at) = state.colour_due(area) else { return };
    let shown = picture_of(state, &b.mirrors, &output);
    let Some(primary_render) = b.devices.get(&b.primary).map(|p| p.render_node) else { return };
    let made = match b.gpus.single_renderer(&primary_render) {
        Ok(mut renderer) => around(renderer.as_mut(), state, &shown, crate::colour_picker::pixel_at(at, area, output.current_scale().fractional_scale())),
        Err(e) => Err(e.to_string()),
    };
    match made {
        Ok(pixels) => state.colour_sampled(pixels),
        Err(e) => {
            eprintln!("zohara-session: the colour could not be read: {e}");
            state.end_colour_pick();
        }
    }
}

/// The few pixels round `middle` of a screen's picture, drawn as a capture has it: top row first, blue first.
fn around(renderer: &mut GlesRenderer, state: &State, output: &Output, middle: (i32, i32)) -> Result<Vec<u8>, String> {
    let side = crate::colour_picker::SAMPLE as i32;
    let scale = Scale::from(output.current_scale().fractional_scale());
    let by = Point::<i32, Physical>::from((side / 2 - middle.0, side / 2 - middle.1));
    let elements: Vec<_> = render::for_capture(renderer, state, output, false).into_iter().map(|e| RelocateRenderElement::from_element(e, by, Relocate::Relative)).collect();
    let area: Size<i32, BufferCoords> = (side, side).into();
    let mut target: GlesRenderbuffer = renderer.create_buffer(Fourcc::Argb8888, area).map_err(|e| e.to_string())?;
    let mut frame = renderer.bind(&mut target).map_err(|e| e.to_string())?;
    OutputDamageTracker::new((side, side), scale, Transform::Normal)
        .render_output(renderer, &mut frame, 0, &elements, render::background(state))
        .map_err(|e| format!("{e:?}"))?;
    let copy = renderer.copy_framebuffer(&frame, Rectangle::from_size(area), Fourcc::Argb8888).map_err(|e| e.to_string())?;
    Ok(renderer.map_texture(&copy).map_err(|e| e.to_string())?.to_vec())
}

/// A window's content (its surfaces and pop-ups, without the title bar) drawn alone into memory, for a thumbnail. What
/// covers it on the screen is not in it, and it need not be on a screen.
fn window_picture(renderer: &mut GlesRenderer, state: &State, surface: &WlSurface) -> Result<(Vec<u8>, Size<i32, Physical>), String> {
    let (window, scale, size) = state.window_to_picture(surface).ok_or("the window is gone")?;
    // asked again here: a rule may have matched since the picture was wanted
    if crate::windows::hidden_from_capture(&window) {
        return Err("the window is kept out of captures".into());
    }
    let area: Size<i32, BufferCoords> = (size.w, size.h).into();
    let at = Point::<i32, Logical>::from((0, 0)) - window.geometry().loc;
    let elements: Vec<WaylandSurfaceRenderElement<GlesRenderer>> = window.render_elements(renderer, at.to_physical_precise_round(scale), scale, 1.0);
    let mut target: GlesRenderbuffer = renderer.create_buffer(Fourcc::Argb8888, area).map_err(|e| e.to_string())?;
    let mut frame = renderer.bind(&mut target).map_err(|e| e.to_string())?;
    OutputDamageTracker::new(size, scale, Transform::Normal)
        .render_output(renderer, &mut frame, 0, &elements, [0.0, 0.0, 0.0, 1.0])
        .map_err(|e| format!("{e:?}"))?;
    let copy = renderer.copy_framebuffer(&frame, Rectangle::from_size(area), Fourcc::Argb8888).map_err(|e| e.to_string())?;
    let pixels = renderer.map_texture(&copy).map_err(|e| e.to_string())?.to_vec();
    Ok((pixels, size))
}

/// The screen's picture drawn into memory, top row first: its pixels and size.
fn picture(renderer: &mut GlesRenderer, state: &State, output: &Output, shown: &Output, with_pointer: bool) -> Result<(Vec<u8>, Size<i32, Physical>), String> {
    let size = output.current_mode().ok_or("the screen has no mode")?.size;
    let area: Size<i32, BufferCoords> = (size.w, size.h).into();
    let elements = render::for_capture(renderer, state, shown, with_pointer);
    let mut target: GlesRenderbuffer = renderer.create_buffer(Fourcc::Argb8888, area).map_err(|e| e.to_string())?;
    let mut frame = renderer.bind(&mut target).map_err(|e| e.to_string())?;
    // as the screen shows it: turned the way the screen is turned
    OutputDamageTracker::from_mode_source(output)
        .render_output(renderer, &mut frame, 0, &elements, render::background(state))
        .map_err(|e| format!("{e:?}"))?;
    let copy = renderer.copy_framebuffer(&frame, Rectangle::from_size(area), Fourcc::Argb8888).map_err(|e| e.to_string())?;
    // drawn as the screen shows it, the first row in memory is the top of the screen (checked against the real screen)
    let pixels = renderer.map_texture(&copy).map_err(|e| e.to_string())?.to_vec();
    Ok((pixels, size))
}

fn colour(device: &impl ControlDevice, crtc: crtc::Handle, kelvin: Option<u32>) -> Result<(), String> {
    let entries = device.get_crtc(crtc).map_err(|e| e.to_string())?.gamma_length() as usize;
    if entries == 0 {
        return Err("this screen cannot change its colours".into());
    }
    let [red, green, blue] = crate::night::table(kelvin, entries);
    device.set_gamma(crtc, &red, &green, &blue).map_err(|e| e.to_string())
}

/// `Some(Ok(true))`: a picture was sent and the screen will answer. `None`: this screen is gone.
fn draw(b: &mut DrmBackend, state: &State, node: DrmNode, crtc: crtc::Handle) -> Option<Result<bool, String>> {
    let primary_render = b.devices.get(&b.primary)?.render_node;
    let d = b.devices.get_mut(&node)?;
    let mut renderer = match renderer_for(&mut b.gpus, primary_render, d.render_node) {
        Ok(r) => r,
        Err(e) => return Some(Err(format!("no renderer: {e}"))),
    };
    let (output, screen) = d.screens.get_mut(&crtc)?;
    let shown = picture_of(state, &b.mirrors, output);
    let filter = state.colour_filter.get();
    let elements = if filter == crate::colour::Filter::Off {
        render::elements(&mut renderer, state, &shown, true)
    } else {
        render::filter::or_plain(&mut renderer, state, &shown, filter)
    };
    let result = match screen.render_frame(&mut renderer, &elements, render::background(state), FrameFlags::DEFAULT) {
        Ok(r) => r,
        Err(e) => return Some(Err(format!("drawing failed: {e}"))),
    };
    drop(renderer);
    let whole = elements.iter().any(|e| matches!(e, Elements::Filtered(_)));
    // a mirror shows what another screen shows: that one answers the programs
    let timing = if shown == *output { state.take_timing(output, &result.states, whole) } else { Timing::default() };
    if result.is_empty {
        // what the programs asked about is on the screen already, and no screen event will come
        let count = d.counted.get(&crtc).copied().unwrap_or(0);
        timing.answer(output, Shown::now(state.now(), count, screen_refresh(output)));
        // nothing changed since the last picture: if that one was already made while locked, the screen shows it
        return Some(Ok(false));
    }
    // a card that cannot be told to wait for the drawing (software drawing, old drivers) would show a half drawn picture
    if result.needs_sync()
        && let PrimaryPlaneElement::Swapchain(ref drawn) = result.primary_element
    {
        // a signal can cut the wait short; a few tries only, for a card that has failed never answers
        let _ = (0..8).any(|_| drawn.sync.wait().is_ok());
    }
    let queued = screen.queue_frame(Sent { timing, _read: state.being_read(&shown) }).map(|()| true).map_err(|e| format!("could not show the picture: {e}"));
    if queued.is_ok() && state.lock.locked {
        d.sent_locked.insert(crtc);
    }
    Some(queued)
}

/// The screen whose picture `output` shows: its own, or for a mirror the screen it mirrors (when that one is lit).
fn picture_of(state: &State, mirrors: &BTreeMap<String, String>, output: &Output) -> Output {
    mirrors.get(&output.name()).and_then(|source| state.space.outputs().find(|o| o.name() == *source)).cloned().unwrap_or_else(|| output.clone())
}

fn output_of(state: &State, node: DrmNode, crtc: crtc::Handle) -> Option<Output> {
    state.drm.as_ref()?.devices.get(&node)?.screens.get(&crtc).map(|(output, _)| output.clone())
}

/// One retry at a time for a screen: a second drawing loop (a screen turned off and on quickly) ends up in the first.
fn retry_later(state: &mut State, node: DrmNode, crtc: crtc::Handle) {
    if !state.retrying.insert((u64::from(node.dev_id()), u32::from(crtc))) {
        return;
    }
    let _ = state.handle.insert_source(Timer::from_duration(Duration::from_millis(16)), move |_, _, s| {
        s.retrying.remove(&(u64::from(node.dev_id()), u32::from(crtc)));
        render_screen(s, node, crtc);
        TimeoutAction::Drop
    });
}

fn screen_refresh(output: &Output) -> Refresh {
    refresh_of(output.current_mode().map_or(0, |m| m.refresh))
}

/// The screen has shown the last picture: programs may draw the next one, and so may we.
fn frame_shown(state: &mut State, node: DrmNode, crtc: crtc::Handle, event: Option<&DrmEventMetadata>) {
    let event = event.map(|e| {
        let time = match e.time {
            DrmEventTime::Monotonic(time) => Some(time),
            DrmEventTime::Realtime(_) => None,
        };
        (time, e.sequence)
    });
    let now = state.now();
    let (output, locked_picture) = {
        let Some(d) = state.drm.as_mut().and_then(|b| b.devices.get_mut(&node)) else { return };
        let Some((output, screen)) = d.screens.get_mut(&crtc) else { return };
        // must be called once for every picture sent, or the screen runs out of buffers
        match screen.frame_submitted() {
            Ok(Some(sent)) => {
                let shown = Shown::at_flip(event, now, screen_refresh(output));
                d.counted.insert(crtc, shown.count);
                sent.timing.answer(output, shown);
            }
            Ok(None) => {}
            Err(e) => eprintln!("zohara-session: screen error: {e}"),
        }
        (output.clone(), d.sent_locked.remove(&crtc))
    };
    if locked_picture {
        state.lock_shown_on(&output);
    }
    state.send_frames(&output);
    state.release_shown_on(&output);
    state.handle.insert_idle(move |s| render_screen(s, node, crtc));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keyboard_lights_are_the_locks_that_are_on() {
        use smithay::input::keyboard::LedState;
        let on = LedState { num: Some(true), caps: Some(false), scroll: None };
        assert_eq!(led_lights(on), Led::NUMLOCK);
        assert_eq!(led_lights(LedState { num: Some(true), caps: Some(true), scroll: Some(true) }), Led::NUMLOCK | Led::CAPSLOCK | Led::SCROLLLOCK);
        assert_eq!(led_lights(LedState::default()), Led::empty());
    }

    /// A copy of what the kernel shows under /sys/class/drm: one folder per connector with its status.
    fn sys_with(name: &str, connectors: &[(&str, &str)]) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("zohara-drm-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (connector, status) in connectors {
            let dir = root.join(connector);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("status"), format!("{status}\n")).unwrap();
        }
        root
    }

    fn a_touchpad() -> Offer {
        Offer {
            tap_fingers: 3,
            drag: true,
            drag_lock: Some(DragLockState::Disabled),
            tap_buttons: Some(TapButtonMap::LeftRightMiddle),
            scroll_methods: vec![ScrollMethod::TwoFinger, ScrollMethod::Edge],
            scroll: Some(ScrollMethod::TwoFinger),
            dwtp: Some(true),
            middle: Some(false),
            drag3_fingers: 3,
            drag3: Some(ThreeFingerDragState::Disabled),
        }
    }

    fn set(text: &str) -> Config {
        Config::from_text(text).unwrap()
    }

    #[test]
    fn a_choice_left_out_is_the_devices_own_so_a_removed_key_goes_back() {
        let plan = pointer_plan(&set("").touchpad, None, &a_touchpad());
        assert_eq!(plan.drag, Some(true));
        assert_eq!(plan.drag_lock, Some(DragLockState::Disabled));
        assert_eq!(plan.tap_buttons, Some(TapButtonMap::LeftRightMiddle));
        assert_eq!(plan.scroll, Some(ScrollMethod::TwoFinger));
        assert_eq!((plan.dwtp, plan.middle, plan.drag3), (Some(true), Some(false), Some(ThreeFingerDragState::Disabled)));
    }

    #[test]
    fn a_written_choice_is_applied_and_one_the_device_lacks_is_skipped() {
        let config = set("[touchpad]\ntap_drag = false\ndrag_lock = \"sticky\"\ntap_buttons = \"left-middle-right\"\nscroll_method = \"edge\"\ndisable_while_trackpointing = false\nmiddle_emulation = true\nthree_finger_drag = true\n");
        let plan = pointer_plan(&config.touchpad, None, &a_touchpad());
        assert_eq!(plan.drag, Some(false));
        assert_eq!(plan.drag_lock, Some(DragLockState::EnabledSticky));
        assert_eq!(plan.tap_buttons, Some(TapButtonMap::LeftMiddleRight));
        assert_eq!(plan.scroll, Some(ScrollMethod::Edge));
        assert_eq!((plan.dwtp, plan.middle, plan.drag3), (Some(false), Some(true), Some(ThreeFingerDragState::EnabledThreeFinger)));
        let plain = Offer { tap_fingers: 2, scroll_methods: vec![ScrollMethod::TwoFinger], dwtp: None, middle: None, drag3_fingers: 0, drag3: None, ..a_touchpad() };
        let plan = pointer_plan(&config.touchpad, None, &plain);
        assert_eq!((plan.scroll, plan.dwtp, plan.middle, plan.drag3), (None, None, None, None));
        // "none" is always there
        let none = set("[touchpad]\nscroll_method = \"none\"\n");
        assert_eq!(pointer_plan(&none.touchpad, None, &plain).scroll, Some(ScrollMethod::NoScroll));
    }

    #[test]
    fn a_mouse_is_offered_no_tapping_and_keeps_its_way_of_scrolling() {
        let mouse = Offer { scroll_methods: vec![ScrollMethod::OnButtonDown], scroll: Some(ScrollMethod::OnButtonDown), middle: Some(false), ..Offer::default() };
        let plan = pointer_plan(&set("[mouse]\nmiddle_emulation = true\n").mouse, None, &mouse);
        assert_eq!((plan.drag, plan.drag_lock, plan.tap_buttons, plan.scroll, plan.drag3), (None, None, None, None, None));
        assert_eq!(plan.middle, Some(true));
    }

    #[test]
    fn a_stick_takes_its_own_values_and_else_the_mouses() {
        let config = set("[mouse]\nspeed = 0.5\nnatural_scroll = true\nmiddle_emulation = true\n");
        let offer = Offer { middle: Some(false), ..Offer::default() };
        let plan = pointer_plan(&config.mouse, Some(&config.trackpoint), &offer);
        assert_eq!((plan.speed, plan.natural_scroll, plan.middle, plan.acceleration), (0.5, true, Some(true), None));
        let config = set("[mouse]\nspeed = 0.5\nnatural_scroll = true\n[trackpoint]\nspeed = -0.5\nnatural_scroll = false\nacceleration = \"flat\"\nmiddle_emulation = true\n");
        let plan = pointer_plan(&config.mouse, Some(&config.trackpoint), &offer);
        assert_eq!((plan.speed, plan.natural_scroll, plan.middle, plan.acceleration), (-0.5, false, Some(true), Some(Acceleration::Flat)));
        // the mouse beside it is not touched by [trackpoint]
        assert_eq!(pointer_plan(&config.mouse, None, &offer).speed, 0.5);
    }

    #[test]
    fn udev_says_which_device_is_a_pointing_stick() {
        let root = std::env::temp_dir().join(format!("zohara-stick-{}", std::process::id()));
        let (sys, udev) = (root.join("sys"), root.join("udev"));
        std::fs::create_dir_all(sys.join("event3")).unwrap();
        std::fs::create_dir_all(sys.join("event4")).unwrap();
        std::fs::create_dir_all(&udev).unwrap();
        std::fs::write(sys.join("event3/dev"), "13:67\n").unwrap();
        std::fs::write(sys.join("event4/dev"), "13:68\n").unwrap();
        std::fs::write(udev.join("c13:67"), "E:ID_INPUT=1\nE:ID_INPUT_POINTINGSTICK=1\n").unwrap();
        std::fs::write(udev.join("c13:68"), "E:ID_INPUT=1\nE:ID_INPUT_MOUSE=1\n").unwrap();
        assert!(stick_by_udev(&sys, &udev, "event3"));
        assert!(!stick_by_udev(&sys, &udev, "event4"), "a mouse is not a stick");
        assert!(!stick_by_udev(&sys, &udev, "event9"), "nothing to read");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_secondary_click_is_a_method_the_touchpad_has() {
        let both = [ClickMethod::ButtonAreas, ClickMethod::Clickfinger];
        assert_eq!(wanted_click_method(SecondaryClick::TwoFingers, &both), Some(ClickMethod::Clickfinger));
        assert_eq!(wanted_click_method(SecondaryClick::Corner, &both), Some(ClickMethod::ButtonAreas));
        assert_eq!(wanted_click_method(SecondaryClick::TwoFingers, &[ClickMethod::ButtonAreas]), None);
    }

    #[test]
    fn the_chosen_acceleration_is_used_only_when_the_device_has_it() {
        let both = [AccelProfile::Flat, AccelProfile::Adaptive];
        assert_eq!(wanted_accel_profile(None, &both), None);
        assert_eq!(wanted_accel_profile(Some(Acceleration::Flat), &both), Some(AccelProfile::Flat));
        assert_eq!(wanted_accel_profile(Some(Acceleration::Adaptive), &[AccelProfile::Flat]), None);
    }

    #[test]
    fn a_card_is_in_use_only_when_a_screen_is_plugged_into_it() {
        let sys = sys_with(
            "screens",
            &[
                ("card0-HDMI-A-2", "disconnected"),
                ("card1-eDP-1", "connected"),
                ("card1-HDMI-A-1", "disconnected"),
                ("card10-DP-1", "connected"),
            ],
        );
        assert!(!has_connected_screen(&sys, "card0"), "card0 has no screen");
        assert!(has_connected_screen(&sys, "card1"));
        // card10's screen is not card1's
        let only_ten = sys_with("ten", &[("card1-DP-1", "disconnected"), ("card10-DP-1", "connected")]);
        assert!(!has_connected_screen(&only_ten, "card1"));
        assert!(has_connected_screen(&only_ten, "card10"));
        // plugging a monitor into the second card is noticed
        std::fs::write(sys.join("card0-HDMI-A-2/status"), "connected\n").unwrap();
        assert!(has_connected_screen(&sys, "card0"));
        // nothing there at all
        assert!(!has_connected_screen(&sys.join("none"), "card0"));
        let _ = std::fs::remove_dir_all(&sys);
        let _ = std::fs::remove_dir_all(&only_ten);
    }
}
