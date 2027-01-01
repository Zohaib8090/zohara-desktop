//! zohara-session: Zohara's own Wayland compositor with a real screen path.
//!
//!   zohara-session --nested [--run COMMAND]...   in a window on the desktop you are in (to try it)
//!   zohara-session --drm    [--run COMMAND]...   on the screen itself, started from a text console (to use it)
//!
//! `--sharing` (with `--drm`) lets programs ask to show the screen (`share.rs`).
//!
//! Every `--run` command is started inside the compositor once it is ready.

mod access;
mod access_memory;
mod kbd_light;
mod autostart;
mod keys_help;
mod locate;
mod magnify;
mod animation;
mod barriers;
mod bell;
mod colour;
mod colour_picker;
mod close_pick;
mod gesture_hands;
mod gestures;
mod night;
mod capture;
mod config;
mod critical;
mod corners;
mod control;
mod cursor;
mod desktop_memory;
mod desktops;
#[cfg(feature = "drm")]
mod explicit_sync;
mod virtual_pointer;
mod extensions;
mod foreign;
mod frame;
mod frame_timing;
mod grabs;
mod hover;
mod dim;
mod power_events;
mod power_keys;
mod idle;
mod input;
mod key_hints;
mod keyboard_room;
mod text_field;
mod edid;
mod input_method;
mod keymove;
mod lock;
mod lock_settings;
mod moves;
mod occlusion;
#[cfg(feature = "drm")]
mod output_management;
mod output_power;
mod picture;
mod pip;
mod portal_relay;
mod cube;
mod cube_browse;
mod programs;
mod protocols;
mod record;
mod region;
mod render;
#[cfg(feature = "drm")]
mod screen_memory;
mod screens;
mod settings;
mod settings_notice;
mod shake;
mod share;
mod sharer_capture;
#[cfg(feature = "drm")]
mod share_draw;
mod shell_proc;
mod shortcut_sheet;
mod shots;
mod sizes;
mod tablet;
mod text_size;
mod thumbs;
mod timed_keys;
mod touch_hold;
mod toplevel_icon;
mod rotate;
mod touch_switch;
mod sleep;
mod state;
mod unresponsive;
mod slideshow;
mod wallpaper;
mod video_wallpaper;
mod wallpaper_choice;
mod wallpaper_fit;
mod window_memory;
mod window_rule;
mod windows;
mod workspaces;
mod x11;

#[cfg(feature = "drm")]
mod drm;
#[cfg(all(test, feature = "drm"))]
mod gpu_tests;
#[cfg(feature = "nested")]
mod nested;

use smithay::reexports::{calloop::EventLoop, wayland_server::Display};

use state::State;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Backend {
    Nested,
    Drm,
}

struct Args {
    backend: Backend,
    run: Vec<String>,
    /// Set by `--shell`: the compositor starts zohara-shell itself, with these arguments (`--shell-arg`).
    shell: Option<Vec<String>>,
    /// Set by `--autostart`: the programs of the usual autostart folders are started too (see `autostart`).
    autostart: bool,
    /// Set by `--sharing`: programs may ask to show the screen.
    sharing: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut backend = None;
    let mut run = Vec::new();
    let mut shell: Option<Vec<String>> = None;
    let mut autostart = false;
    let mut sharing = false;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--nested" => backend = Some(Backend::Nested),
            "--drm" => backend = Some(Backend::Drm),
            "--run" => run.push(it.next().ok_or("--run needs a command")?),
            "--shell" => shell = Some(Vec::new()),
            "--sharing" => sharing = true,
            "--shell-arg" => shell.get_or_insert_with(Vec::new).push(it.next().ok_or("--shell-arg needs an argument")?),
            "--autostart" => autostart = true,
            "-h" | "--help" => return Err("use: zohara-session --nested|--drm [--shell] [--autostart] [--sharing] [--run COMMAND]...".into()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let backend = backend.ok_or("choose --nested or --drm")?;
    Ok(Args { backend, run, shell, autostart, sharing })
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args = parse_args()?;
    let mut event_loop: EventLoop<'static, State> = EventLoop::try_new()?;
    let display: Display<State> = Display::new()?;
    let mut state = State::new(&mut event_loop, display)?;
    // the shell's program is looked for once, here (see `shell_proc`)
    if let Some(shell_args) = args.shell.clone() {
        // on a real screen it comes from the system's folders; inside a window (a developer's run) the PATH may name it
        let path = match args.backend {
            Backend::Drm => Some(programs::path_list()),
            Backend::Nested => std::env::var_os("PATH"),
        };
        let program = shell_proc::find_program(path.as_deref(), |p| p.is_file());
        state.shell = shell_proc::ShellRun::new(program, shell_args);
    }

    // the picker is the shell's, and only a real screen is copied
    let sharing = args.sharing && args.shell.is_some() && args.backend == Backend::Drm;
    state.share = share::Share::new(sharing, share::installed());

    match args.backend {
        #[cfg(feature = "nested")]
        Backend::Nested => nested::init(&mut event_loop, &mut state)?,
        #[cfg(feature = "drm")]
        Backend::Drm => drm::init(&mut event_loop, &mut state)?,
        #[allow(unreachable_patterns)]
        _ => return Err("this build does not include that backend".into()),
    }

    state.watch_settings();
    state.watch_sizes();
    state.watch_idle();
    state.listen_control();
    // only a session on the real screen may suspend the machine or be locked before it sleeps (or a test's stand-in)
    if state.on_real_screen() || std::env::var_os("ZOHARA_LOGIND_BUS").is_some() {
        state.watch_sleep();
    }
    if state.on_real_screen() || std::env::var_os("ZOHARA_SENSOR_BUS").is_some() {
        state.watch_rotation();
    }
    state.watch_wallpaper();
    state.watch_shell();
    eprintln!("zohara-session: ready on {}", state.socket_name.to_string_lossy());
    // started once there is a screen: a program that finds none may give up
    state.pending_run = args.run.clone();
    if args.autostart {
        state.watch_autostart();
    }
    event_loop.run(None, &mut state, |state| state.tick())?;
    // files being recorded are closed properly before the session is gone
    state.record_shutdown();
    #[cfg(feature = "drm")]
    state.colours_back();
    if state.failed {
        return Err("the session could not use the screen".into());
    }
    Ok(())
}

/// A sign-in on this computer's own screen gives the session CAP_WAKE_ALARM (pam_systemd), and every program started from
/// here would inherit it. A program with a capability the portal service does not have cannot be looked at by it, so
/// the portals (file choosers, light or dark, screen sharing) refuse it: "Unable to open /proc/PID/root". Nothing here
/// needs it. Called before any thread or program is started: the set belongs to the thread and is copied from it.
fn drop_inherited_capabilities() {
    if let Err(e) = rustix::thread::clear_ambient_capability_set() {
        eprintln!("zohara-session: programs may be refused by the portals, a capability is passed on: {e}");
    }
}

fn main() {
    // the screen sharing program asks what to share: this one only asks the session that runs
    if std::env::args().nth(1).as_deref() == Some("--choose-share") {
        share::choose();
        return;
    }
    // for the Settings app and for people: whether this settings file would be used, and if not, why
    if std::env::args().nth(1).as_deref() == Some("--check-settings") {
        let file = std::env::args_os().nth(2).unwrap_or_default();
        let checked = std::fs::read_to_string(&file)
            .map_err(|e| format!("{}: {e}", std::path::Path::new(&file).display()))
            .and_then(|text| config::Config::from_text(&text).map(|_| ()));
        if let Err(why) = &checked {
            eprintln!("{why}");
        }
        std::process::exit(i32::from(checked.is_err()));
    }
    drop_inherited_capabilities();
    if let Err(e) = run() {
        eprintln!("zohara-session: {e}");
        std::process::exit(1);
    }
}
