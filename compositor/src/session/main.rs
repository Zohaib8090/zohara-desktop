//! zohara-session: Zohara's own Wayland compositor with a real screen path.
//!
//!   zohara-session --nested [--run COMMAND]...   in a window on the desktop you are in (to try it)
//!   zohara-session --drm    [--run COMMAND]...   on the screen itself, started from a text console (to use it)
//!
//! Every `--run` command is started inside the compositor once it is ready.

mod animation;
mod capture;
mod config;
mod cursor;
mod desktops;
mod foreign;
mod frame;
mod grabs;
mod idle;
mod input;
mod input_method;
mod lock;
mod moves;
#[cfg(feature = "drm")]
mod output_management;
mod protocols;
mod region;
mod render;
mod screens;
mod settings;
mod sizes;
mod sleep;
mod state;
mod wallpaper;
mod windows;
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
}

fn parse_args() -> Result<Args, String> {
    let mut backend = None;
    let mut run = Vec::new();
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--nested" => backend = Some(Backend::Nested),
            "--drm" => backend = Some(Backend::Drm),
            "--run" => run.push(it.next().ok_or("--run needs a command")?),
            "-h" | "--help" => return Err("use: zohara-session --nested|--drm [--run COMMAND]...".into()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let backend = backend.ok_or("choose --nested or --drm")?;
    Ok(Args { backend, run })
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args = parse_args()?;
    let mut event_loop: EventLoop<'static, State> = EventLoop::try_new()?;
    let display: Display<State> = Display::new()?;
    let mut state = State::new(&mut event_loop, display)?;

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
    // only a session on the real screen may suspend the machine or be locked before it sleeps (or a test's stand-in)
    if state.on_real_screen() || std::env::var_os("ZOHARA_LOGIND_BUS").is_some() {
        state.watch_sleep();
    }
    state.watch_wallpaper();
    eprintln!("zohara-session: ready on {}", state.socket_name.to_string_lossy());
    // started once there is a screen: a program that finds none may give up
    state.pending_run = args.run.clone();
    event_loop.run(None, &mut state, |state| state.tick())?;
    if state.failed {
        return Err("the session could not use the screen".into());
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("zohara-session: {e}");
        std::process::exit(1);
    }
}
