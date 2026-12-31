// Parts adapted from Smithay's smallvil and anvil examples (https://github.com/Smithay/smithay, rev 840be4e6).
// MIT licence, (c) 2017 Victor Berger and Victoria Brekenfeld. See THIRD-PARTY-LICENSES.md.
//! The state of the compositor and the Wayland protocols it speaks. It does not know whether it draws into a window or
//! onto a real screen: the backends (`nested`, `drm`) feed it input and ask it for what to draw.

use std::{cell::RefCell, collections::HashMap, ffi::OsString, rc::Rc, sync::Arc, time::{Duration, Instant}};

use smithay::{
    delegate_dispatch2,
    desktop::{
        PopupGrab, PopupKeyboardGrab, PopupKind, PopupManager, PopupPointerGrab, PopupUngrabStrategy, Space, Window, WindowSurfaceType,
        find_popup_root_surface, get_popup_toplevel_coords, layer_map_for_output,
    },
    input::{
        Seat, SeatHandler, SeatState,
        pointer::{CursorImageStatus, Focus, GrabStartData as PointerGrabStartData},
    },
    output::Output,
    reexports::{
        calloop::{EventLoop, Interest, LoopHandle, LoopSignal, Mode, PostAction, generic::Generic},
        wayland_protocols::xdg::{
            shell::server::{xdg_toplevel, xdg_wm_base},
        },
        wayland_server::{
            Client, Display, DisplayHandle, Resource,
            backend::{ClientData, ClientId, DisconnectReason},
            protocol::{wl_buffer, wl_output, wl_seat, wl_surface::WlSurface},
        },
    },
    backend::input::InputTime,
    utils::{IsAlive, Logical, Point, Rectangle, SERIAL_COUNTER, Serial},
    wayland::{
        text_input::TextInputSeat,
        buffer::BufferHandler,
        compositor::{
            CompositorClientState, CompositorHandler, CompositorState, get_parent, get_role, is_sync_subsurface, with_states,
        },
        output::{OutputHandler, OutputManagerState},
        shell::{
            wlr_layer::{Layer, LayerSurface as WlrLayerSurface, WlrLayerShellHandler, WlrLayerShellState},
            xdg::{
                Configure, PopupSurface, PositionerState, ShellClient, ToplevelSurface, XdgShellHandler, XdgShellState,
                XDG_POPUP_ROLE, XdgPopupSurfaceData, XdgToplevelSurfaceData,
                decoration::XdgDecorationState,
            },
        },
        shm::{ShmHandler, ShmState},
        socket::ListeningSocketSource,
    },
};

use crate::{
    capture::Capture,
    occlusion,
    config::{self, Config},
    cursor::Cursors,
    foreign::Foreign,
    workspaces::Workspaces,
    lock::Lock,
    wallpaper::Wallpaper,
    idle::Idle,
    input_method::Typing,
    sleep::Sleep,
    protocols::{self, DragIcon, Protocols},
    grabs::{MoveSurfaceGrab, Resize, ResizeSurfaceGrab, TouchMoveSurfaceGrab, TouchResizeSurfaceGrab, resize_grab},
    windows,
    x11::{self, X11},
};

/// What the compositor knows about each connected program.
#[derive(Default)]
pub struct ClientState {
    pub compositor_state: CompositorClientState,
    /// Started by the compositor itself for a job other programs may not do (reading the screen).
    pub privileged: bool,
    /// The screen sharing program the compositor started: it may read what the person chose, and nothing else (`share`).
    pub sharer: bool,
    /// Started by the compositor to arrange the screens (`ZOHARA_SCREEN_PROGRAM`): it may, and nothing more.
    pub screen_program: bool,
    /// The lock program the compositor started itself: only such a one may take over a lock whose program died.
    pub locker: bool,
    /// Started by the compositor as the input method (`ZOHARA_INPUT_METHOD`): it may read and write what is typed.
    pub input_method: bool,
    /// Came through the X11 satellite's socket: it is offered less (`x11::may_use`).
    pub x11: bool,
    /// The shell the compositor started itself (`shell_proc`): only its connection may ask for the pictures of windows
    /// (thumbnails). Set when that connection is made, never by a program's file or name.
    pub shell: std::sync::atomic::AtomicBool,
    /// The shell's keyboard connection (its standard output, `shell_proc`): the only one that may send keys (virtual
    /// keyboard, for the on-screen keyboard). Set when that connection is made, never by a program's file or name.
    pub keys: std::sync::atomic::AtomicBool,
    /// Zohara Extensions, started by the compositor itself (`extensions`): it may send keys and
    /// move the pointer, and nothing more.
    pub extensions: bool,
    /// When the program that connected was started (see `unresponsive`).
    pub born: std::sync::OnceLock<u64>,
}

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}

pub struct State {
    pub start_time: Instant,
    pub socket_name: OsString,
    pub display_handle: DisplayHandle,
    pub handle: LoopHandle<'static, State>,
    pub loop_signal: LoopSignal,
    /// Set when the session cannot work: the program then ends with an error.
    pub failed: bool,

    pub space: Space<Window>,
    /// Windows taken off the screen with "minimise", oldest first.
    pub minimized: Vec<Window>,
    /// The windows a shaken title bar sent down; shaking again brings them back.
    pub shaken: Vec<Window>,
    /// Where a dragged title bar has been; see `shake.rs`.
    pub shake: crate::shake::Shake,
    /// A dragged window held at a side edge (`[windows] drag_to_desktop`).
    pub edge_watch: crate::desktops::EdgeWatch,
    /// The virtual desktop on the screens, counted from 0.
    pub desktop: usize,
    /// How many desktops there are, their names, and whether they come and go by themselves.
    pub layout: crate::desktops::Layout,
    /// The desktop shown before the one now: Super+BackSpace goes there.
    pub last_desktop: Option<usize>,
    /// The outer corner the pointer is in, for `[corners]`.
    pub corner_watch: crate::corners::Watch,
    /// Pointer buttons held down: a corner does nothing while one is.
    pub buttons_down: u32,
    /// The windows of the other desktops that are not minimised, the lowest first.
    pub parked: Vec<Window>,
    /// The windows Super+D put away, to bring back.
    pub shown_desktop: Vec<Window>,
    /// Minimised windows still being drawn on their way out.
    pub leaving: Vec<crate::animation::Leaving>,
    /// Closed windows that are still fading out.
    pub closed: Vec<crate::animation::Closed>,
    /// Windows coming back from their taskbar buttons (see `animation::Flight`).
    pub flights: Vec<crate::animation::Flight>,
    /// Windows of the desktop shown that are still sliding in from the side.
    pub sliding: Vec<(Window, crate::animation::Sideways)>,
    /// The turn of the desktop cube under way.
    pub cube: Option<crate::cube::Turn>,
    /// The swipe or edge touch in hand, and the desktops following the fingers.
    pub gesture: crate::gesture_hands::Hands,
    /// Night light switched by its shortcut, over what the settings file says.
    pub night_switched: Option<bool>,
    /// What the night light file last said (see `control`).
    pub night_written: Option<bool>,
    /// The keyboard layout file as last written, so that it is written only when it changes.
    pub layout_written: Option<String>,
    /// The size of all text chosen by the slider, with the settings' size it was chosen with (`text_size`).
    pub text_hand: Option<(f64, Option<f64>)>,
    pub text_written: Option<String>,
    pub double_click_written: Option<String>,
    /// The attention list last written for the taskbar, so that the file is written only when it changes.
    pub attention_written: Option<String>,
    pub elsewhere_written: Option<String>,
    /// What the lock file last said.
    pub locked_written: Option<bool>,
    /// The lock screen's notification setting as last written (`count`, `programs` or `off`).
    pub lock_mode_written: Option<String>,
    /// The lock screen's settings as last written for the lock program.
    pub lock_settings_written: Option<String>,
    /// What the stay-awake file last said.
    pub awake_written: Option<bool>,
    /// The names of the programs reading the screen, as last written for the shell's privacy sign.
    pub readers_written: Option<String>,
    /// What the schedule said when it was last looked at: `None` with no schedule (see `night`).
    pub night_sched: Option<bool>,
    /// When the schedule was last looked at.
    pub night_checked: Option<std::time::Instant>,
    /// The same by the wall clock, which goes on while the computer sleeps.
    pub night_checked_at: Option<i64>,
    /// Whether the night light was wanted at the last round; a change starts a fade.
    pub night_wanted: Option<bool>,
    /// A change of colour in progress.
    pub night_fade: Option<crate::night::Fade>,
    /// The graphics context that drew last: a window's picture is found under it.
    pub drawn_with: std::cell::RefCell<Option<crate::render::rounded::DrawnWith>>,
    pub snap_hint: crate::windows::SnapHint,
    /// The snap layouts bar at the top of the screen, while a window is dragged there.
    pub layout_bar: Option<crate::frame::Strip>,
    /// The snap layouts panel, while it is open.
    pub layouts: Option<crate::frame::Picker>,
    /// Set while a part of the screen is being chosen for a picture.
    pub pick: Option<crate::region::Pick>,
    /// The colour picker, while it is open (`colour_picker`).
    pub colour_picker: Option<crate::colour_picker::ColourPicker>,
    /// Where a small window being dragged was lately, for a flick (`pip`).
    pub pip_drag: Vec<(Instant, Point<f64, Logical>)>,
    /// A screenshot asked for with a delay, waiting.
    pub delayed_shot: Option<smithay::reexports::calloop::RegistrationToken>,
    pub popups: PopupManager,
    /// The open program menu that holds the input, if one does, and the window or bar it hangs from.
    pub popup_grab: Option<(WlSurface, PopupGrab<State>)>,
    /// Keys used as shortcuts, whose release programs must not see either.
    pub suppressed_keys: std::collections::HashSet<smithay::backend::input::Keycode>,
    /// Which held key is repeating its action: a newer press counts on, and the older repeat stops.
    pub key_repeat: u64,
    /// Super held: whether it is still pressed alone, so that its release opens the start menu.
    pub super_alone: crate::key_hints::Alone,
    /// A key with a release or hold shortcut that is down.
    pub timed_keys: crate::timed_keys::TimedKeys,
    /// Tablet mode: the lid switch, what was asked for, and whether it is on.
    pub tablet: crate::tablet::Tablet,
    /// The screen turns with the laptop, when a sensor is there ().
    pub rotation: crate::rotate::Rotation,
    /// The touch screen: what was chosen for the session, and whether its touches are dropped now.
    pub touch: crate::touch_switch::Touch,
    /// The touchpad key switched the touchpad off (for this session).
    pub touchpad_off: bool,
    /// The lock keys after the last key event, to name them when one of them changes.
    pub key_seen: Option<crate::key_hints::Seen>,
    /// The fingers on the screen and where they are, so that they can all be taken back.
    pub fingers: Vec<(smithay::backend::input::TouchSlot, Point<f64, Logical>)>,
    pub touch_hold: crate::touch_hold::TouchHold,
    pub touch_marks: crate::render::touch_marks::TouchMarks,
    pub wallpaper: Wallpaper,
    pub lock: Lock,
    pub idle: Idle,
    /// The system bell of programs: rings let through and the title bar flashed.
    pub bell: crate::bell::BellState,
    /// The rings that find the pointer (Ctrl let go alone, a shake of the pointer), and the shake's own movement.
    pub locate: crate::locate::Locate,
    pub pointer_shake: crate::shake::Shake,
    /// The colour filter of the whole screen (`colour.rs`), read when each picture is drawn.
    pub colour_filter: std::cell::Cell<crate::colour::Filter>,
    /// The magnifier (Super+equal and Super+minus): its zoom and where the view is.
    pub magnifier: crate::magnify::Magnifier,
    /// What `[accessibility]` says now, with what the control socket switched since (`access.rs`).
    pub access: crate::access::Access,
    /// Animations as the page chose them (`access_memory.rs`); None: the settings file's `animations` says.
    pub animations_hand: Option<bool>,
    /// The filters on the keys of real keyboards, and mouse keys.
    pub keys: crate::access::Gate,
    pub mouse_keys: crate::access::MouseKeys,
    pub mouse_timer: bool,
    /// The held modifiers the shell was last told of, and the accessibility state file as last written.
    pub held_said: crate::access::Held,
    pub access_written: Option<String>,
    /// Frame pacing barriers (wp-fifo and commit timing) and the sweep that lets them go.
    pub barriers: crate::barriers::Barriers,
    /// Programs that say when their pictures are drawn (NVIDIA), and the commits that wait for it.
    #[cfg(feature = "drm")]
    pub explicit_sync: crate::explicit_sync::ExplicitSync,
    /// Screens a program turned off with the power protocol (`wlopm`), and the programs that hold them.
    pub power: crate::output_power::Power,
    pub virtual_pointer: crate::virtual_pointer::VirtualPointer,
    /// The screens (card and controller) that wait to be drawn again (`drm.rs`).
    #[cfg(feature = "drm")]
    pub retrying: std::collections::HashSet<(u64, u32)>,
    /// The push built up against a shared screen edge (`[windows] edge_resistance`), in pixels.
    pub edge_push: f64,
    /// The window the pointer rests on for `[windows] focus = "follows-mouse"`, and the wait for it.
    pub hover: crate::hover::Hover,
    /// The size of the window being resized with the pointer, drawn at its middle (`[windows] show_size`).
    pub size_label: Option<crate::frame::size_label::SizeLabel>,
    /// A window is being picked for force close (the pointer is a cross), and the buttons taken on their presses.
    pub close_pick: bool,
    pub close_held: Vec<u32>,
    /// Shift as the last key left it, for the grabs: they must not ask the keyboard.
    pub shift_held: bool,
    pub typing: Typing,
    pub x11: X11,
    pub sleep: Sleep,
    /// The person's settings, and the file they come from.
    pub config: Config,
    pub config_source: config::Source,
    /// Screenshots being asked for.
    pub capture: Capture,
    /// Screen sharing: the program that does it, the picker and the running shares.
    pub share: crate::share::Share,
    /// Screen recording and instant replay (`record.rs`).
    pub record: crate::record::Record,
    /// The window list for taskbars.
    pub foreign: Foreign,
    pub workspaces: Workspaces,
    /// Shell surfaces that have a picture on the screen.
    pub shown_layers: std::collections::HashSet<WlSurface>,
    /// The screens and free areas last time, to notice changes.
    pub last_layout: Vec<(Rectangle<i32, Logical>, Rectangle<i32, Logical>)>,

    pub compositor_state: CompositorState,
    pub shm_state: ShmState,
    pub xdg_shell_state: XdgShellState,
    _xdg_decoration: XdgDecorationState,
    pub layer_shell_state: WlrLayerShellState,
    _output_manager: OutputManagerState,
    pub seat_state: SeatState<State>,
    pub protocols: Protocols,
    /// Where pointer pictures come from.
    pub cursors: RefCell<Cursors>,
    pub sizes_source: crate::sizes::Source,
    pub frames: crate::frame::Frames,
    /// What is shown under the pointer or finger during a drag, and where.
    pub drag_icon: Option<DragIcon>,

    pub seat: Seat<State>,
    pub cursor_status: CursorImageStatus,
    pub pointer_location: Point<f64, Logical>,
    /// Set by the backend that owns the session: switches to another virtual console.
    pub change_vt: Option<Box<dyn FnMut(i32)>>,
    /// Programs we started, kept until they end so that the system can forget them.
    pub children: Vec<std::process::Child>,
    /// Zohara Extensions, while it runs.
    pub extensions: crate::extensions::Extensions,
    /// Programs to start as soon as there is a screen to show them on.
    pub pending_run: Vec<String>,
    /// The shell the compositor starts itself (`--shell`), and its child while it runs (see `shell_proc`).
    pub shell: crate::shell_proc::ShellRun,
    /// The window the on-screen keyboard moved up (`keyboard_room`).
    pub room: crate::keyboard_room::Room,
    /// The text field in focus and the last input, for the on-screen keyboard to come by itself (`text_field`).
    pub text_input: crate::text_field::Tracker,
    /// The window the taskbar's thumbnail is peeked at: the others are seen through (see `thumbs`).
    pub peek: Option<smithay::reexports::wayland_server::protocol::wl_surface::WlSurface>,
    /// When each hidden window was last told to draw (see `occlusion`).
    pub frames_sent: RefCell<HashMap<Window, Duration>>,
    /// The menu of a window's title bar, when it is open.
    pub window_menu: Option<crate::frame::WindowMenu>,
    /// The menu of the empty desktop, when it is open (and the presses and holds that may open it).
    pub desktop_menu: crate::frame::DesktopMenus,
    /// Programs asked to stop by Force quit (see `unresponsive`).
    pub ending: crate::unresponsive::Ending,
    /// The window switcher (Alt+Tab, Super+Tab) while its key is held.
    pub switcher: Option<crate::frame::Switcher>,
    /// A pointer button the switcher took the press of: its release is the switcher's too.
    pub swallowed_button: Option<u32>,
    /// The overview (Super+W or a corner) while it is open.
    pub overview: Option<crate::frame::Overview>,
    /// The displays panel (Super+P) while it is open.
    pub displays: Option<crate::frame::DisplayPanel>,
    pub key_move: Option<crate::keymove::KeyMove>,
    /// What screen programs are told.
    #[cfg(feature = "drm")]
    pub management: crate::output_management::Management,
    /// What is wanted of the screens: from the settings file, or from a screen program since.
    pub screen_rules: crate::screens::Rules,
    /// The `[screens]` of the settings last seen.
    pub file_screens: crate::screens::Rules,
    /// Windows of screens that went away, with their place on them, for when those screens come back.
    pub away: Vec<crate::screens::Away<Window>>,
    /// The real screen and input devices, when running on them.
    #[cfg(feature = "drm")]
    pub drm: Option<crate::drm::DrmBackend>,
}

impl State {
    /// Sets up the protocols and registers the Wayland socket and the client dispatching in the event loop.
    pub fn new(event_loop: &mut EventLoop<'static, State>, mut display: Display<State>) -> Result<State, Box<dyn std::error::Error>> {
        let dh = display.handle();
        let handle = event_loop.handle();

        // clients connect through this socket
        let socket = ListeningSocketSource::new_auto()?;
        let socket_name = socket.socket_name().to_os_string();
        handle.insert_source(socket, |stream, _, state| {
            let Ok(client) = state.display_handle.insert_client(stream, Arc::new(ClientState::default())) else { return };
            // for Force quit: the pid the socket names could be another program's by then
            let credentials = client.get_credentials(&state.display_handle).ok();
            let born = credentials.and_then(|c| crate::unresponsive::start_time_of(c.pid));
            if let (Some(data), Some(born)) = (client.get_data::<ClientState>(), born) {
                let _ = data.born.set(born);
            }
        })?;

        // requests from clients are handled when the display's file descriptor is readable (without unsafe code)
        let fd = display.backend().poll_fd().try_clone_to_owned()?;
        let display = Rc::new(RefCell::new(display));
        handle.insert_source(Generic::new(fd, Interest::READ, Mode::Level), move |_, _, state| {
            // A panic while handling one program's request must not end everybody's session. The pinned Smithay has
            // such a panic: `wl_shm_pool.resize(0)` posts the error to the program and then unwraps the zero anyway.
            let handled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| display.borrow_mut().dispatch_clients(state)));
            match handled {
                Ok(result) => result.map_err(std::io::Error::other)?,
                Err(_) => {
                    eprintln!("zohara-session: a program's request caused a fault; carrying on");
                    0
                }
            };
            Ok(PostAction::Continue)
        })?;

        let mut seat_state = SeatState::new();
        let mut seat = seat_state.new_wl_seat(&dh, "seat0");
        // Smithay drops what a program says about its text fields unless an input method runs or the compositor stands
        // in for one: the on-screen keyboard needs to hear of the fields (`text_field`)
        seat.text_input().set_compositor_input_method(true);
        seat.add_keyboard(Default::default(), 200, 25)?;
        seat.add_pointer();
        seat.add_touch();

        Ok(State {
            start_time: Instant::now(),
            socket_name,
            display_handle: dh.clone(),
            handle: handle.clone(),
            loop_signal: event_loop.get_signal(),
            failed: false,
            space: Space::default(),
            minimized: Vec::new(),
            shaken: Vec::new(),
            shake: Default::default(),
            edge_watch: Default::default(),
            desktop: 0,
            layout: crate::desktops::Layout::unset(),
            last_desktop: None,
            corner_watch: crate::corners::Watch::default(),
            buttons_down: 0,
            parked: Vec::new(),
            shown_desktop: Vec::new(),
            leaving: Vec::new(),
            closed: Vec::new(),
            flights: Vec::new(),
            sliding: Vec::new(),
            cube: None,
            gesture: Default::default(),
            night_switched: None,
            night_written: None,
            layout_written: None,
            text_hand: None,
            text_written: None,
            double_click_written: None,
            text_input: Default::default(),
            attention_written: None,
            elsewhere_written: None,
            locked_written: None,
            lock_mode_written: None,
            lock_settings_written: None,
            awake_written: None,
            readers_written: None,
            night_sched: None,
            night_checked: None,
            night_checked_at: None,
            night_wanted: None,
            night_fade: None,
            drawn_with: Default::default(),
            snap_hint: Default::default(),
            layout_bar: None,
            layouts: None,
            pick: None,
            colour_picker: None,
            pip_drag: Vec::new(),
            delayed_shot: None,
            popups: PopupManager::default(),
            popup_grab: None,
            suppressed_keys: Default::default(),
            key_repeat: 0,
            super_alone: Default::default(),
            timed_keys: Default::default(),
            tablet: Default::default(),
            rotation: Default::default(),
            touch: Default::default(),
            touchpad_off: false,
            key_seen: None,
            fingers: Vec::new(),
            touch_hold: Default::default(),
            touch_marks: Default::default(),
            wallpaper: Wallpaper::default(),
            lock: Lock::new(&dh),
            idle: Idle::new(&dh, handle),
            bell: Default::default(),
            magnifier: Default::default(),
            colour_filter: Default::default(),
            locate: Default::default(),
            pointer_shake: Default::default(),
            access: Default::default(),
            animations_hand: None,
            keys: Default::default(),
            mouse_keys: Default::default(),
            mouse_timer: false,
            held_said: Default::default(),
            access_written: None,
            barriers: Default::default(),
            #[cfg(feature = "drm")]
            explicit_sync: Default::default(),
            power: crate::output_power::Power::new(&dh),
            virtual_pointer: crate::virtual_pointer::VirtualPointer::new(&dh),
            #[cfg(feature = "drm")]
            retrying: Default::default(),
            edge_push: 0.0,
            hover: Default::default(),
            size_label: None,
            close_pick: false,
            close_held: Vec::new(),
            shift_held: false,
            typing: Typing::new(&dh),
            x11: X11::default(),
            sleep: Sleep::default(),
            config: Config::default(),
            config_source: config::Source::new(),
            capture: Capture::new(&dh),
            share: Default::default(),
            record: Default::default(),
            foreign: Foreign::new(&dh),
            workspaces: Workspaces::new(&dh),
            shown_layers: Default::default(),
            last_layout: Vec::new(),
            compositor_state: CompositorState::new::<State>(&dh),
            shm_state: ShmState::new::<State>(&dh, vec![]),
            xdg_shell_state: XdgShellState::new::<State>(&dh),
            _xdg_decoration: XdgDecorationState::new::<State>(&dh),
            layer_shell_state: WlrLayerShellState::new_with_filter::<State, _>(&dh, x11::may_use),
            _output_manager: OutputManagerState::new_with_xdg_output::<State>(&dh),
            seat_state,
            protocols: Protocols::new(&dh),
            cursors: RefCell::new(Cursors::new()),
            sizes_source: crate::sizes::Source::new(),
            frames: crate::frame::Frames::new(),
            drag_icon: None,
            seat,
            cursor_status: CursorImageStatus::default_named(),
            pointer_location: (0.0, 0.0).into(),
            change_vt: None,
            children: Vec::new(),
            extensions: Default::default(),
            pending_run: Vec::new(),
            shell: Default::default(),
            room: Default::default(),
            peek: None,
            frames_sent: Default::default(),
            window_menu: None,
            desktop_menu: Default::default(),
            ending: Default::default(),
            switcher: None,
            overview: None,
            swallowed_button: None,
            displays: None,
            key_move: None,
            #[cfg(feature = "drm")]
            management: crate::output_management::Management::new(&dh),
            screen_rules: Default::default(),
            file_screens: Default::default(),
            away: Vec::new(),
            #[cfg(feature = "drm")]
            drm: None,
        })
    }

    /// The surface under a point and where that surface starts, for pointer and touch focus.
    pub fn surface_under(&self, pos: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        // while a window menu, the window switcher or a chooser is open no program has the pointer
        if self.choosing() || self.window_menu.is_some() || self.desktop_menu.open.is_some() || self.switcher.is_some() || self.overview.is_some() || self.displays.is_some() || self.layouts.is_some() {
            return None;
        }
        if self.lock.locked {
            return self.lock_surface_under(pos);
        }
        // over a frame no program has the pointer
        self.hit(pos).filter(|h| !matches!(h.target, windows::Target::Frame(..))).map(|h| (h.surface, h.origin))
    }

    /// All screens together: where the pointer starts and stays.
    pub fn bounds(&self) -> Rectangle<i32, Logical> {
        self.space.outputs().filter_map(|o| self.space.output_geometry(o)).fold(Rectangle::default(), |acc, g| acc.merge(g))
    }

    /// Called once per round of the event loop.
    pub fn tick(&mut self) {
        if self.x11.to_start() && self.space.outputs().next().is_some() {
            self.start_x11();
        }
        if !self.pending_run.is_empty() && self.space.outputs().next().is_some() && !self.x11.holds_programs() {
            for command in std::mem::take(&mut self.pending_run) {
                self.spawn(&command);
            }
            #[cfg(feature = "drm")]
            self.start_screen_program();
        }
        if self.typing.to_start && self.space.outputs().next().is_some() {
            self.start_input_method();
        }
        self.tend_share_portal(std::time::Instant::now());
        self.tend_shell(std::time::Instant::now());
        self.space.refresh();
        self.popups.cleanup();
        self.sync_pips();
        self.forget_dead_pictures();
        // not from `focus_changed`: that can run while the pointer is locked, and reading it there would hang
        self.end_stale_pointer_hold();
        self.minimized.retain(|w| w.alive());
        self.parked.retain(|w| w.alive());
        // dynamic desktops: a window that opened on the empty one, or closed, is seen at once
        self.settle_desktops();
        self.shown_layers.retain(|s| s.is_alive());
        if self.popup_grab.as_ref().is_some_and(|(_, g)| g.has_ended()) {
            self.release_menu();
        }
        for output in self.space.outputs() {
            layer_map_for_output(output).cleanup();
        }
        let layout = self.layout();
        if layout != self.last_layout {
            self.last_layout = layout;
            // the half it stands in may not be there any more, and an unseen panel must not take keys
            self.close_snap_assist();
            self.close_layouts();
            self.refit();
        }
        if self.lock.locked {
            self.sync_lock();
            self.sync_sleep();
        } else {
            self.sync_keyboard();
        }
        self.check_window_menu();
        self.check_desktop_menu();
        self.check_pings();
        self.ending.round(std::time::Instant::now());
        self.sync_night(std::time::Instant::now());
        self.sync_night_file();
        self.sync_lock_file();
        self.sync_lock_mode_file();
        self.sync_lock_settings_file();
        self.sync_awake_file();
        self.sync_readers_file();
        self.sync_layout_file();
        self.sync_keyboard_room();
        self.sync_tablet();
        self.sync_rotation();
        self.sync_touchscreen();
        self.sync_text_file();
        self.sync_double_click_file();
        self.sync_text_input_file();
        self.sync_access_file();
        self.sync_dim_file();
        self.sync_sleep_mode_file();
        self.sync_attention_file();
        self.sync_elsewhere_file();
        // `focus_changed` is not told when the keyboard goes to nobody
        self.refresh_shortcut_inhibitors_now();
        self.check_switcher();
        self.check_gesture();
        self.check_overview();
        self.check_displays();
        self.check_layouts();
        self.check_key_move();
        self.sync_scales();
        self.sync_window_list();
        self.sync_shares(std::time::Instant::now());
        self.record_round();
        self.sync_shell_link();
        self.sync_workspaces();
        self.sync_idle();
        self.sync_wallpaper();
        let _ = self.display_handle.flush_clients();
    }

    /// Tells every program on `output` that its frame has been shown, so it draws the next one.
    pub fn send_frames(&self, output: &Output) {
        self.send_picture_frames(output);
        let time = self.start_time.elapsed();
        if self.lock.locked {
            // what is hidden is not asked to draw
            if let Some(surface) = self.lock_surface_on(output) {
                smithay::desktop::utils::send_frames_surface_tree(&surface, output, time, Some(std::time::Duration::ZERO), |_, _| Some(output.clone()));
            }
            return;
        }
        self.send_window_frames(output, time);
        for layer in layer_map_for_output(output).layers() {
            layer.send_frame(output, time, Some(std::time::Duration::ZERO), |_, _| Some(output.clone()));
        }
    }

    /// Frame callbacks for the windows. A window that lies wholly under a solid full-screen or maximised window is told
    /// to draw at most once a second (see `occlusion`). Nothing is slowed while the overview, the switcher, a peek, a
    /// capture or a window animation is on, and a picture-in-picture window never is: it is drawn over a full-screen one.
    fn send_window_frames(&self, output: &Output, time: Duration) {
        let elements: Vec<Window> = self.space.elements().cloned().collect();
        let mut sent = self.frames_sent.borrow_mut();
        let slow = self.peek.is_none() && self.switcher.is_none() && self.overview.is_none() && !self.capture.busy() && self.share.live.is_empty() && !self.windows_moving();
        sent.retain(|w, _| slow && elements.contains(w));
        let covers: Vec<occlusion::Cover> = if slow { elements.iter().map(|w| self.cover_of(w)).collect() } else { Vec::new() };
        for (i, w) in elements.iter().enumerate() {
            let hidden = slow && !crate::windows::is_pip(w) && self.window_area(w).is_some_and(|area| occlusion::hidden(area, occlusion::above(&covers, i)));
            if !occlusion::due(sent.get(w).copied(), time, hidden) {
                continue;
            }
            if hidden {
                sent.insert(w.clone(), time);
            } else {
                sent.remove(w);
            }
            w.send_frame(output, time, Some(Duration::ZERO), |_, _| Some(output.clone()));
        }
    }

    /// The whole of a window on the desktop: its surfaces and popups and, when the compositor draws its frame, the frame.
    fn window_area(&self, window: &Window) -> Option<Rectangle<i32, Logical>> {
        // the surfaces are placed from the corner of the surface, which a program's shadow puts before the window's own
        let at = self.space.element_location(window)? - window.geometry().loc;
        let bbox = window.bbox_with_popups();
        let ins = self.insets(window, crate::windows::mode(window));
        Some(Rectangle::new(
            (at.x + bbox.loc.x - ins.left, at.y + bbox.loc.y - ins.top).into(),
            (bbox.size.w + ins.left + ins.right, bbox.size.h + ins.top + ins.bottom).into(),
        ))
    }

    /// What a window hides when it lies above others: only a full-screen or maximised one, and only the rectangles its
    /// own surface declares opaque. A window that is not a Wayland toplevel hides nothing, and neither does one still
    /// fading in. Which screen's picture is being answered does not matter: a window under it is hidden for all.
    fn cover_of(&self, window: &Window) -> occlusion::Cover {
        // a dimmed window is not counted as a cover either
        let fills = matches!(crate::windows::mode(window), crate::windows::Mode::Fullscreen | crate::windows::Mode::Maximized) && !self.dims(window);
        let opaque = match (fills, window.toplevel(), self.space.element_location(window)) {
            (true, Some(toplevel), Some(at)) => {
                let at = at - window.geometry().loc;
                smithay::backend::renderer::utils::with_renderer_surface_state(toplevel.wl_surface(), |s| {
                    s.opaque_regions().map(|rects| rects.iter().map(|r| Rectangle::new((at.x + r.loc.x, at.y + r.loc.y).into(), r.size)).collect::<Vec<_>>())
                })
                .flatten()
                .unwrap_or_default()
            }
            _ => Vec::new(),
        };
        let shown = self.screen_of(window).and_then(|area| self.window_look(window, area)).map_or(0.0, |look| look.alpha);
        occlusion::Cover { fills, opacity: crate::windows::opacity_of(window) * shown, opaque }
    }

    pub fn on_real_screen(&self) -> bool {
        #[cfg(feature = "drm")]
        return self.drm.is_some();
        #[cfg(not(feature = "drm"))]
        false
    }

    /// Starts a program inside this compositor.
    pub fn spawn(&mut self, command: &str) {
        // DISPLAY is ours or none, so a program cannot reach another desktop's X server by mistake
        let mut shell = std::process::Command::new("sh");
        match self.x11.display() {
            Some(display) => shell.env("DISPLAY", display),
            None => shell.env_remove("DISPLAY"),
        };
        let started = shell
            .arg("-c")
            .arg(command)
            .env("WAYLAND_DISPLAY", &self.socket_name)
            .env("XDG_SESSION_TYPE", "wayland")
            .envs(self.cursors.borrow().env())
            .spawn();
        match started {
            Ok(child) => self.children.push(child),
            Err(e) => eprintln!("zohara-session: could not start '{command}': {e}"),
        }
    }

    /// Takes note of the programs that have ended; without this each one stays behind as a dead entry.
    pub fn reap_children(&mut self) {
        self.children.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
        self.extensions.is_running();
    }

    /// Keeps a menu or tooltip on the screen, whether it hangs from a window or from a shell surface.
    fn unconstrain_popup(&self, popup: &PopupSurface) {
        if !parents_end(popup.wl_surface()) {
            return;
        }
        let kind = PopupKind::Xdg(popup.clone());
        let Ok(root) = find_popup_root_surface(&kind) else { return };
        let (output_geo, root_at) = if let Some(window) = self.window_of(&root) {
            let Some(output) = self.output_for(&window) else { return };
            let (Some(output_geo), Some(window_geo)) = (self.space.output_geometry(&output), self.space.element_geometry(&window)) else { return };
            (output_geo, window_geo.loc)
        } else {
            let found = self.space.outputs().find_map(|o| {
                let map = layer_map_for_output(o);
                let layer = map.layer_for_surface(&root, WindowSurfaceType::TOPLEVEL)?;
                let at = map.layer_geometry(layer)?.loc;
                let geo = self.space.output_geometry(o)?;
                Some((geo, geo.loc + at))
            });
            let Some(found) = found else { return };
            found
        };
        let mut target = output_geo;
        target.loc -= get_popup_toplevel_coords(&kind);
        target.loc -= root_at;
        popup.with_pending_state(|s| s.geometry = s.positioner.get_unconstrained_geometry(target));
    }

    /// Whether a surface is part of an open menu (its own surface or one inside it).
    pub fn in_popup(&self, surface: &WlSurface) -> bool {
        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }
        self.popups.find_popup(&root).is_some()
    }

    /// Closes open program menus. Used when a finger lands outside them: a menu's own grab only sees the pointer.
    pub fn dismiss_popups(&mut self) {
        if let Some((_, grab)) = self.popup_grab.as_mut() {
            let _ = grab.ungrab(PopupUngrabStrategy::All);
            self.release_menu();
        }
    }

    /// The menu is gone: it lets go of the keyboard and the pointer at once. Left to itself the pointer's hold stays
    /// until the next movement, which is then lost, and a click made without moving goes nowhere.
    fn release_menu(&mut self) {
        let Some((root, grab)) = self.popup_grab.take() else { return };
        let keyboard = self.seat.get_keyboard().unwrap();
        if keyboard.has_grab(grab.serial()) {
            keyboard.unset_grab(self);
            // back to the window or the bar the menu hung from, if it can still take it
            let window = self.window_of(&root).is_some_and(|w| self.space.element_location(&w).is_some());
            let layer = self.space.outputs().any(|o| {
                layer_map_for_output(o)
                    .layer_for_surface(&root, WindowSurfaceType::TOPLEVEL)
                    .is_some_and(|l| l.can_receive_keyboard_focus())
            });
            if window || layer {
                self.give_keyboard(Some(root));
            }
        }
        let pointer = self.seat.get_pointer().unwrap();
        if pointer.has_grab(grab.serial()) {
            pointer.unset_grab(self, SERIAL_COUNTER.next_serial(), InputTime::now());
        }
        // whatever is under the pointer now gets it
        self.pointer_to(self.pointer_location, InputTime::now());
    }
}

impl CompositorHandler for State {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client.get_data::<ClientState>().unwrap().compositor_state
    }

    fn new_surface(&mut self, surface: &WlSurface) {
        smithay::wayland::compositor::add_pre_commit_hook::<Self, _>(surface, |state, _, surface| {
            state.note_barrier_request(surface);
            #[cfg(feature = "drm")]
            state.hold_until_drawn(surface);
        });
    }

    fn destroyed(&mut self, surface: &WlSurface) {
        self.barrier_surface_destroyed(surface);
        #[cfg(feature = "drm")]
        self.drawing_surface_destroyed(surface);
    }

    fn commit(&mut self, surface: &WlSurface) {
        // many programs take their picture away just before they close: it is kept while it is still there
        let taking_away = with_states(surface, |s| {
            matches!(s.cached_state.get::<smithay::wayland::compositor::SurfaceAttributes>().current().buffer, Some(smithay::wayland::compositor::BufferAssignment::Removed))
        });
        if taking_away {
            if let Some(window) = self.window_of(surface) {
                // without its picture a window has no size
                self.remember_window(&window);
                self.close_away(&window, surface);
            }
        }
        smithay::backend::renderer::utils::on_commit_buffer_handler::<Self>(surface);
        self.note_barrier_commit(surface);
        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            if let Some(window) = self.window_of(&root) {
                window.on_commit();
                self.repeat_ignored_size(&window);
                self.settle(&window);
                self.arrive_if_ready(&window);
            }
        }

        // the first configure of a window
        if let Some(window) = self.window_of(surface) {
            let sent = with_states(surface, |s| s.data_map.get::<XdgToplevelSurfaceData>().unwrap().lock().unwrap().initial_configure_sent);
            if !sent {
                crate::frame::restate(&window);
                windows::note_program(&window);
                self.mark_hidden_from_capture();
                // a window rule wins over a remembered size, and that over the preset's size
                if !self.apply_window_rule(&window) && !self.apply_remembered(&window) {
                    self.ask_new_size(&window);
                }
                self.maximise_for_tablet(&window);
                window.toplevel().unwrap().send_configure();
            }
        }

        // popups
        if parents_end(surface) {
            self.popups.commit(surface);
        }
        if let Some(PopupKind::Xdg(xdg)) = self.popups.find_popup(surface) {
            if !xdg.is_initial_configure_sent() {
                let _ = xdg.send_configure();
            }
        }

        // layer surfaces (the shell's bars and menus) need their size worked out before the first configure
        let outputs: Vec<Output> = self.space.outputs().cloned().collect();
        for output in outputs {
            let mut map = layer_map_for_output(&output);
            if map.layer_for_surface(surface, WindowSurfaceType::TOPLEVEL).is_some() {
                map.arrange();
                if let Some(layer) = map.layer_for_surface(surface, WindowSurfaceType::TOPLEVEL) {
                    layer.layer_surface().send_pending_configure();
                }
            }
        }

        self.commit_pointer_pictures(surface);
        resize_grab::handle_commit(&mut self.space, surface);
        self.layer_committed(surface);
    }
}

impl BufferHandler for State {
    fn buffer_destroyed(&mut self, _buffer: &wl_buffer::WlBuffer) {}
}

impl ShmHandler for State {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

impl OutputHandler for State {
    fn output_bound(&mut self, output: Output, bound: wl_output::WlOutput) {
        self.window_list_output_bound(&output, &bound);
        self.workspaces_output_bound(&bound);
    }
}

impl SeatHandler for State {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<State> {
        &mut self.seat_state
    }

    fn cursor_image(&mut self, _seat: &Seat<Self>, image: CursorImageStatus) {
        // the cross of force close stays, whatever the program under it asks for
        if !self.close_pick {
            self.cursor_status = image;
        }
    }

    fn led_state_changed(&mut self, _seat: &Seat<Self>, leds: smithay::input::keyboard::LedState) {
        #[cfg(feature = "drm")]
        self.show_leds(leds);
        #[cfg(not(feature = "drm"))]
        let _ = leds;
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&WlSurface>) {
        protocols::selection_follows_focus(&self.display_handle, seat, focused);
        self.note_told_text_inputs();
        // the keyboard is locked here: it must not be asked where it is
        self.refresh_shortcut_inhibitors(focused);
        if self.config.keyboard.per_window {
            self.handle.insert_idle(|state| state.follow_window_layout());
        }
        // the magnifier looks at the middle of a window that got the keyboard, or back at the pointer when it is on that
        // window. Not when the person gave it the keyboard by hand (a click, a finger): the view would leave the place
        // they are working at
        if let Some(window) = focused.and_then(|s| self.window_of(s)).filter(|_| self.buttons_down == 0 && self.fingers.is_empty()) {
            if let Some(g) = self.space.element_geometry(&window) {
                self.magnifier.aim(crate::magnify::look_at(g.to_f64(), self.pointer_location));
            }
        }
    }
}

impl XdgShellHandler for State {
    fn ack_configure(&mut self, surface: WlSurface, configure: Configure) {
        let Configure::Toplevel(told) = configure else { return };
        if !told.state.states.contains(xdg_toplevel::State::Maximized) {
            if let Some(window) = self.window_of(&surface) {
                crate::windows::accepted_smaller(&window);
            }
        }
    }

    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn client_pong(&mut self, client: ShellClient) {
        // minimised windows and those of other desktops too: one left waiting would count as not responding when it
        // comes back, and would never be pinged again
        let all = self.space.elements().chain(self.minimized.iter()).chain(self.parked.iter());
        all.filter(|w| w.toplevel().is_some_and(|t| t.client() == client)).for_each(windows::pong);
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        // a new window takes snap assist away
        self.close_snap_assist();
        self.place_new(Window::new_wayland_window(surface));
    }

    fn app_id_changed(&mut self, surface: ToplevelSurface) {
        if let Some(window) = self.window_of(surface.wl_surface()) {
            windows::note_program(&window);
            self.mark_hidden_from_capture();
        }
    }

    fn title_changed(&mut self, _surface: ToplevelSurface) {
        // some programs change their title all the time: nothing to do unless a rule hides windows
        if self.config.window_rules.iter().any(|r| r.hide_from_capture) {
            self.mark_hidden_from_capture();
        }
    }

    fn parent_changed(&mut self, surface: ToplevelSurface) {
        if let Some(window) = self.window_of(surface.wl_surface()) {
            windows::note_program(&window);
            // a dialog of a window on every desktop is on every desktop too
            if self.parent_window(&window).is_some_and(|p| windows::is_sticky(&p)) {
                windows::set_sticky(&window, true);
            }
            self.mark_hidden_from_capture();
        }
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        let Some(window) = self.window_of(surface.wl_surface()) else { return };
        let had_keyboard = self.focused_window().as_ref() == Some(&window);
        self.remember_window(&window);
        self.minimized.retain(|w| w != &window);
        self.parked.retain(|w| w != &window);
        self.close_away(&window, surface.wl_surface());
        self.space.unmap_elem(&window);
        if had_keyboard {
            self.focus_top();
        }
    }

    fn maximize_request(&mut self, surface: ToplevelSurface) {
        if let Some(window) = self.window_of(surface.wl_surface()) {
            self.maximize(&window);
        }
    }

    fn unmaximize_request(&mut self, surface: ToplevelSurface) {
        if let Some(window) = self.window_of(surface.wl_surface()) {
            self.unmaximize(&window);
        }
    }

    fn fullscreen_request(&mut self, surface: ToplevelSurface, output: Option<wl_output::WlOutput>) {
        if let Some(window) = self.window_of(surface.wl_surface()) {
            self.fullscreen(&window, output.as_ref().and_then(Output::from_resource));
        }
    }

    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        if let Some(window) = self.window_of(surface.wl_surface()) {
            self.unfullscreen(&window);
        }
    }

    fn minimize_request(&mut self, surface: ToplevelSurface) {
        if let Some(window) = self.window_of(surface.wl_surface()) {
            self.minimize(&window);
        }
    }

    fn new_popup(&mut self, surface: PopupSurface, _positioner: PositionerState) {
        // a menu that is its own parent would make every walk up to the window go round for ever
        if !parents_end(surface.wl_surface()) {
            surface.xdg_popup().post_error(xdg_wm_base::Error::InvalidPopupParent, "a popup cannot be its own parent");
            return;
        }
        self.unconstrain_popup(&surface);
        let _ = self.popups.track_popup(PopupKind::Xdg(surface));
    }

    fn reposition_request(&mut self, surface: PopupSurface, positioner: PositionerState, token: u32) {
        surface.with_pending_state(|state| {
            state.geometry = positioner.get_geometry();
            state.positioner = positioner;
        });
        self.unconstrain_popup(&surface);
        surface.send_repositioned(token);
    }

    fn move_request(&mut self, surface: ToplevelSurface, seat: wl_seat::WlSeat, serial: Serial) {
        if self.lock.locked {
            return;
        }
        let Some(seat) = Seat::from_resource(&seat) else { return };
        let wl_surface = surface.wl_surface();
        // a finger on the title bar
        if let Some(touch) = seat.get_touch() {
            if touch.has_grab(serial) {
                let Some(start_data) = touch.grab_start_data() else { return };
                // a request for a different program's window is ignored
                if !start_data.focus.as_ref().is_some_and(|(f, _): &(WlSurface, Point<f64, Logical>)| f.id().same_client_as(&wl_surface.id())) {
                    return;
                }
                let Some(window) = self.window_of(wl_surface) else { return };
                let Some(initial_window_location) = self.pull_out_of_maximized(&window, start_data.location) else { return };
                let last = start_data.location;
                touch.set_grab(self, TouchMoveSurfaceGrab { start_data, window, initial_window_location, last }, serial);
                return;
            }
        }
        if let Some(start_data) = check_grab(&seat, wl_surface, serial) {
            let pointer = seat.get_pointer().unwrap();
            let Some(window) = self.window_of(wl_surface) else { return };
            let Some(initial_window_location) = self.pull_out_of_maximized(&window, start_data.location) else { return };
            let grab = MoveSurfaceGrab { start_data, window, initial_window_location };
            pointer.set_grab(self, grab, serial, Focus::Clear);
        }
    }

    fn resize_request(&mut self, surface: ToplevelSurface, seat: wl_seat::WlSeat, serial: Serial, edges: xdg_toplevel::ResizeEdge) {
        if self.lock.locked {
            return;
        }
        let Some(seat) = Seat::from_resource(&seat) else { return };
        let wl_surface = surface.wl_surface();
        let Some(window) = self.window_of(wl_surface) else { return };
        // a maximised or full-screen window has the screen's size
        if windows::mode(&window) != windows::Mode::Normal {
            return;
        }
        let Some(location) = self.space.element_location(&window) else { return };
        let rect = Rectangle::new(location, window.geometry().size);
        // a finger on an edge
        if let Some(touch) = seat.get_touch() {
            if touch.has_grab(serial) {
                let Some(start_data) = touch.grab_start_data() else { return };
                if !start_data.focus.as_ref().is_some_and(|(f, _): &(WlSurface, Point<f64, Logical>)| f.id().same_client_as(&wl_surface.id())) {
                    return;
                }
                let grab = TouchResizeSurfaceGrab { start_data, resize: Resize::begin(window, edges, rect) };
                touch.set_grab(self, grab, serial);
                return;
            }
        }
        if let Some(start_data) = check_grab(&seat, wl_surface, serial) {
            let pointer = seat.get_pointer().unwrap();
            let centred = self.resize_from_middle();
            let grab = ResizeSurfaceGrab { start_data, resize: Resize::begin(window, edges, rect).centred(centred) };
            pointer.set_grab(self, grab, serial, Focus::Clear);
        }
    }

    fn grab(&mut self, surface: PopupSurface, seat: wl_seat::WlSeat, serial: Serial) {
        let Some(seat) = Seat::<State>::from_resource(&seat) else { return };
        if self.lock.locked || !parents_end(surface.wl_surface()) {
            return;
        }
        let kind = PopupKind::Xdg(surface);
        let Ok(root) = find_popup_root_surface(&kind) else { return };
        // a menu that opens behind the password dialog gets no keyboard: it is closed
        let barred = !crate::windows::keyboard_may_go_to(self.admin_dialog().as_ref(), &root);
        let Ok(mut grab) = self.popups.grab_popup(root.clone(), kind, &seat, serial) else { return };
        // both are checked before either is changed
        let previous = grab.previous_serial().unwrap_or_else(|| grab.serial());
        let keyboard = seat.get_keyboard();
        let pointer = seat.get_pointer();
        let keyboard_taken = keyboard.as_ref().is_some_and(|k| k.is_grabbed() && !(k.has_grab(serial) || k.has_grab(previous)));
        let pointer_taken = pointer.as_ref().is_some_and(|p| p.is_grabbed() && !(p.has_grab(serial) || p.has_grab(previous)));
        if barred || keyboard_taken || pointer_taken {
            grab.ungrab(PopupUngrabStrategy::All);
            return;
        }
        // the pointer first: replacing a menu's pointer hold also drops the keyboard hold with the same serial, which
        // must be the old one and not the one about to be set
        if let Some(pointer) = pointer {
            pointer.set_grab(self, PopupPointerGrab::new(&grab), serial, Focus::Keep);
        }
        if let Some(keyboard) = keyboard {
            keyboard.set_focus(self, grab.current_grab(), serial);
            keyboard.set_grab(self, PopupKeyboardGrab::new(&grab), serial);
        }
        self.popup_grab = Some((root, grab));
    }
}

/// Whether walking from a menu up through its parents arrives somewhere.
fn parents_end(surface: &WlSurface) -> bool {
    let mut at = surface.clone();
    // no real menu is this deep
    for _ in 0..64 {
        if get_role(&at) != Some(XDG_POPUP_ROLE) {
            return true;
        }
        let parent = with_states(&at, |s| s.data_map.get::<XdgPopupSurfaceData>().and_then(|d| d.lock().unwrap().parent.clone()));
        match parent {
            Some(parent) => at = parent,
            None => return true,
        }
    }
    false
}

fn check_grab(seat: &Seat<State>, surface: &WlSurface, serial: Serial) -> Option<PointerGrabStartData<State>> {
    let pointer = seat.get_pointer()?;
    if !pointer.has_grab(serial) {
        return None;
    }
    let start_data = pointer.grab_start_data()?;
    let (focus, _) = start_data.focus.as_ref()?;
    // a request for a different program's window is ignored
    if !focus.id().same_client_as(&surface.id()) {
        return None;
    }
    Some(start_data)
}

impl WlrLayerShellHandler for State {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.layer_shell_state
    }

    fn new_layer_surface(&mut self, surface: WlrLayerSurface, output: Option<wl_output::WlOutput>, _layer: Layer, namespace: String) {
        // a notice that names no screen is shown on the one in use
        let in_use = (namespace == "zohara-osd").then(|| self.screen_in_use()).flatten();
        let output = output.as_ref().and_then(Output::from_resource).or(in_use).or_else(|| self.space.outputs().next().cloned());
        if let Some(output) = output {
            let mut map = layer_map_for_output(&output);
            let _ = map.map_layer(&smithay::desktop::LayerSurface::new(surface, namespace));
        }
    }

    fn new_popup(&mut self, _parent: WlrLayerSurface, popup: PopupSurface) {
        // the popup learns its parent only now, so it is fitted to the screen again
        self.unconstrain_popup(&popup);
    }

    fn layer_destroyed(&mut self, surface: WlrLayerSurface) {
        for output in self.space.outputs() {
            let mut map = layer_map_for_output(output);
            let found = map.layers().find(|l| l.layer_surface() == &surface).cloned();
            if let Some(layer) = found {
                map.unmap_layer(&layer);
            }
        }
    }
}

delegate_dispatch2!(State);
