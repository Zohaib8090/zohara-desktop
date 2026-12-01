//! Zohara Compositor — Smithay skeleton with our own headless backend.

mod headless;
#[cfg(feature = "test-ctl")]
mod test_ctl;

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use headless::{HeadlessBackend, HeadlessTick};
use smithay::{
    reexports::{
        calloop::{EventLoop, Interest, Mode, PostAction, generic::Generic},
        wayland_server::{
            Client, Display, DisplayHandle, ListeningSocket,
            backend::{ClientData, ClientId, DisconnectReason},
            protocol::{wl_buffer, wl_surface::WlSurface},
        },
    },
    wayland::{
        buffer::BufferHandler,
        compositor::{CompositorClientState, CompositorHandler, CompositorState},
        output::{OutputHandler, OutputManagerState},
        shell::xdg::{
            PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
        },
        shm::{ShmHandler, ShmState},
    },
};

struct ClientState {
    compositor_state: CompositorClientState,
}

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}

struct ZoharaState {
    display_handle: DisplayHandle,
    compositor_state: CompositorState,
    xdg_shell_state: XdgShellState,
    shm_state: ShmState,
    _output_manager_state: OutputManagerState,
    _headless: HeadlessBackend,
}

impl HeadlessTick for ZoharaState {
    fn on_headless_tick(&mut self) {
        let _ = self.display_handle.flush_clients();
    }
}

impl BufferHandler for ZoharaState {
    fn buffer_destroyed(&mut self, _buffer: &wl_buffer::WlBuffer) {}
}

impl ShmHandler for ZoharaState {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

impl CompositorHandler for ZoharaState {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client
            .get_data::<ClientState>()
            .expect("ClientState attached")
            .compositor_state
    }

    fn commit(&mut self, _surface: &WlSurface) {}
}

impl XdgShellHandler for ZoharaState {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        surface.send_configure();
    }

    fn new_popup(&mut self, _surface: PopupSurface, _positioner: PositionerState) {}

    fn grab(
        &mut self,
        _surface: PopupSurface,
        _seat: smithay::reexports::wayland_server::protocol::wl_seat::WlSeat,
        _serial: smithay::utils::Serial,
    ) {
    }

    fn reposition_request(
        &mut self,
        _surface: PopupSurface,
        _positioner: PositionerState,
        _token: u32,
    ) {
    }
}

impl OutputHandler for ZoharaState {}

smithay::delegate_dispatch2!(ZoharaState);

struct CliArgs {
    headless: bool,
    socket: String,
    #[cfg(feature = "test-ctl")]
    test_ctl: Option<PathBuf>,
}

fn parse_args() -> Result<CliArgs, String> {
    let mut headless = false;
    let mut socket = String::from("zohara-wayland-0");
    #[cfg(feature = "test-ctl")]
    let mut test_ctl: Option<PathBuf> = None;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--headless" => headless = true,
            "--socket" => {
                socket = args
                    .next()
                    .ok_or_else(|| "--socket requires a value".to_owned())?;
            }
            #[cfg(feature = "test-ctl")]
            "--test-ctl" => {
                let p = args
                    .next()
                    .ok_or_else(|| "--test-ctl requires a path".to_owned())?;
                test_ctl = Some(PathBuf::from(p));
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    Ok(CliArgs {
        headless,
        socket,
        #[cfg(feature = "test-ctl")]
        test_ctl,
    })
}

/// Ensure the requested socket name stays strictly inside `$XDG_RUNTIME_DIR`.
fn validate_socket_name(runtime_dir: &Path, socket_name: &str) -> Result<String, String> {
    if socket_name.is_empty() {
        return Err("socket name must not be empty".to_owned());
    }
    let p = Path::new(socket_name);
    let mut comps = p.components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(_)), None) => {}
        _ => {
            return Err(format!(
                "refusing display socket '{socket_name}': must be a plain name inside XDG_RUNTIME_DIR"
            ));
        }
    }
    let canonical_rt = std::fs::canonicalize(runtime_dir)
        .map_err(|e| format!("invalid XDG_RUNTIME_DIR {}: {e}", runtime_dir.display()))?;
    let joined = canonical_rt.join(socket_name);
    if joined.parent() != Some(canonical_rt.as_path()) {
        return Err(format!(
            "refusing display socket '{}': escapes XDG_RUNTIME_DIR",
            joined.display()
        ));
    }
    Ok(socket_name.to_owned())
}

#[cfg(feature = "test-ctl")]
fn validate_ctl_path(runtime_dir: &Path, ctl_path: &Path) -> Result<PathBuf, String> {
    let canonical_rt = std::fs::canonicalize(runtime_dir)
        .map_err(|e| format!("invalid XDG_RUNTIME_DIR {}: {e}", runtime_dir.display()))?;
    let parent = ctl_path
        .parent()
        .ok_or_else(|| format!("invalid test-ctl path: {}", ctl_path.display()))?;
    let canonical_parent = std::fs::canonicalize(parent)
        .map_err(|e| format!("invalid test-ctl parent {}: {e}", parent.display()))?;
    if !canonical_parent.starts_with(&canonical_rt) {
        return Err(format!(
            "refusing test-ctl path {} outside XDG_RUNTIME_DIR",
            ctl_path.display()
        ));
    }
    let file_name = ctl_path
        .file_name()
        .ok_or_else(|| "test-ctl path missing filename".to_owned())?;
    Ok(canonical_parent.join(file_name))
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    if !args.headless {
        return Err("only --headless backend is implemented in C0".to_owned());
    }

    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| "XDG_RUNTIME_DIR is not set".to_owned())?;
    let socket_name = validate_socket_name(&runtime_dir, &args.socket)?;

    let mut event_loop: EventLoop<'static, ZoharaState> =
        EventLoop::try_new().map_err(|e| format!("event loop: {e}"))?;
    let loop_handle = event_loop.handle();
    let _loop_signal = event_loop.get_signal();

    let mut display: Display<ZoharaState> = Display::new().map_err(|e| format!("display: {e}"))?;
    let display_handle = display.handle();

    let socket = ListeningSocket::bind(&socket_name)
        .map_err(|e| format!("bind wayland socket {socket_name}: {e}"))?;

    loop_handle
        .insert_source(
            Generic::new(socket, Interest::READ, Mode::Level),
            |_, socket, state| {
                while let Ok(Some(stream)) = socket.accept() {
                    let _ = state.display_handle.insert_client(
                        stream,
                        Arc::new(ClientState {
                            compositor_state: CompositorClientState::default(),
                        }),
                    );
                }
                Ok(PostAction::Continue)
            },
        )
        .map_err(|e| format!("insert listening socket: {e}"))?;

    // Dispatch Wayland display on each loop iteration via a calloop Generic source on its poll_fd.
    let owned_display_fd = display
        .backend()
        .poll_fd()
        .try_clone_to_owned()
        .map_err(|e| format!("dup display fd: {e}"))?;
    let mut display_opt = Some(display);
    loop_handle
        .insert_source(
            Generic::new(owned_display_fd, Interest::READ, Mode::Level),
            move |_, _, state| {
                if let Some(d) = display_opt.as_mut() {
                    let _ = d.dispatch_clients(state);
                    let _ = d.flush_clients();
                }
                Ok(PostAction::Continue)
            },
        )
        .map_err(|e| format!("insert display source: {e}"))?;

    #[cfg(feature = "test-ctl")]
    if let Some(ref ctl) = args.test_ctl {
        let valid_ctl = validate_ctl_path(&runtime_dir, ctl)?;
        test_ctl::attach(&valid_ctl, &loop_handle, _loop_signal)?;
    }

    let headless = HeadlessBackend::init(&display_handle, &loop_handle)?;

    let mut state = ZoharaState {
        compositor_state: CompositorState::new::<ZoharaState>(&display_handle),
        xdg_shell_state: XdgShellState::new::<ZoharaState>(&display_handle),
        shm_state: ShmState::new::<ZoharaState>(&display_handle, vec![]),
        _output_manager_state: OutputManagerState::new_with_xdg_output::<ZoharaState>(
            &display_handle,
        ),
        display_handle,
        _headless: headless,
    };

    event_loop
        .run(None, &mut state, |_| {})
        .map_err(|e| format!("event loop run: {e}"))?;

    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("zohara-compositor: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_outside_or_escaping_socket_names() {
        let tmp = std::env::temp_dir();
        assert!(validate_socket_name(&tmp, "/tmp/evil").is_err());
        assert!(validate_socket_name(&tmp, "../escape").is_err());
        assert!(validate_socket_name(&tmp, "sub/sock").is_err());
        assert!(validate_socket_name(&tmp, "").is_err());
        assert!(validate_socket_name(&tmp, "zohara-ok-0").is_ok());
    }
}
