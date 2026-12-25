//! Connects polkit's agent (`shell_parts::polkit_bus`) to the administrator dialog (`shell_surface::admin`). Only the shell
//! the compositor started registers (it is started with `--pictures-on-stdin`). While the screen is locked every request
//! is refused. When polkit has not taken our registration after `FALLBACK_AFTER`, polkit's own agent is started, as it
//! was before this agent existed.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use gtk4::{Application, glib};
use shell_parts::polkit_bus::{Agent, Ui};
use shell_surface::admin::{AdminDialog, Answer};

/// How long polkit may take to accept our registration before its own agent is started.
const FALLBACK_AFTER: Duration = Duration::from_secs(10);
/// How often a locked screen is looked at while a request is held.
const LOCK_EVERY: Duration = Duration::from_millis(500);
/// polkit's own agents, the first one installed is started (the same places the session start looked before).
const FALLBACK_AGENTS: [&str; 2] = [
    "/usr/lib/polkit-kde-authentication-agent-1",
    "/usr/lib/polkit-gnome/polkit-gnome-authentication-agent-1",
];

thread_local! {
    static AGENT: RefCell<Option<Agent>> = const { RefCell::new(None) };
}

/// Starts the agent and its dialog. Called once, when the shell has its application.
pub fn start(app: &Application) {
    let answers: Rc<dyn Fn(Answer)> = Rc::new(|answer| {
        with_agent(|agent| match answer {
            Answer::Allow { uid, password } => agent.allow(uid, password),
            Answer::Reply(bytes) => agent.reply(bytes),
            Answer::Cancel => agent.cancel(),
        });
    });
    let dialog = AdminDialog::new(app, answers);
    let shown = dialog.clone();
    let listener: Rc<dyn Fn(Ui)> = Rc::new(move |ui| match ui {
        Ui::Show(asked) => shown.show_request(&asked),
        Ui::Ask { hidden, text } => shown.show_question(hidden, &text),
        Ui::Say(text) => shown.say(&text),
        Ui::Retry(text) => shown.retry(&text),
        Ui::Hide => shown.hide(),
    });
    let agent = Agent::start(listener);
    AGENT.with(|slot| *slot.borrow_mut() = Some(agent.clone()));

    glib::timeout_add_local(LOCK_EVERY, move || {
        if shell_services::control::locked() && agent_busy() {
            with_agent(|agent| agent.cancel_all());
        }
        glib::ControlFlow::Continue
    });
    glib::timeout_add_local_once(FALLBACK_AFTER, || {
        if !with_agent_value(|agent| agent.is_registered()).unwrap_or(false) {
            start_fallback();
        }
    });
}

/// Refuses every request and takes the agent away from polkit. Called when the shell ends.
pub fn shut_down() {
    with_agent(|agent| agent.shut_down());
}

fn with_agent(f: impl FnOnce(&Agent)) {
    if let Some(agent) = with_agent_value(|agent| agent.clone()) {
        f(&agent);
    }
}

fn with_agent_value<T>(f: impl FnOnce(&Agent) -> T) -> Option<T> {
    AGENT.with(|slot| slot.borrow().as_ref().map(f))
}

fn agent_busy() -> bool {
    with_agent_value(|agent| agent.busy()).unwrap_or(false)
}

/// Starts polkit's own agent, the first one installed. Its process is left to run on its own.
fn start_fallback() {
    let Some(path) = FALLBACK_AGENTS.iter().find(|p| Path::new(p).is_file()) else {
        eprintln!("zohara-shell: polkit: no agent to start in place of ours");
        return;
    };
    let mut command = std::process::Command::new(path);
    command.stdin(std::process::Stdio::null());
    // the program gets the person's own environment, not the shell's trimmed one
    shell_services::child_env::restore(&mut command);
    match command.spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
            eprintln!("zohara-shell: polkit: our agent is not registered; started {path}");
        }
        Err(err) => eprintln!("zohara-shell: polkit: cannot start {path}: {err}"),
    }
}
