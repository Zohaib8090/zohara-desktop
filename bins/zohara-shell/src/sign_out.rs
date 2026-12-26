//! Sign out, restart and shut down wait for the programs to close first (Lane D, D3), and every action but signing out
//! waits for programs that block it at `logind` (the sleeps too). The rules are in `shell_model::session_end`; this is
//! the GTK side. The windows are asked to close, a timer looks at them again while a
//! request waits, and the card lists the ones still open. Nothing is killed here, and the shell never forces the action.
//! The state is kept on the GTK thread, as the launch feedback keeps its own.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::glib;
use shell_model::session_end::{Action, SessionEnd, Step};
use shell_model::{WindowId, WindowInfo};
use shell_services::logind::{self, Blocker};
use shell_surface::SessionEndCard;

/// How often the windows are looked at while a request waits.
const LOOK_EVERY: Duration = Duration::from_millis(250);
/// Looks between two questions to `logind` about the programs that still block the waiting action.
const ASK_BLOCKERS_EVERY: u8 = 4;

/// Reads the windows as they are now.
pub type WindowList = Rc<dyn Fn() -> Vec<WindowInfo>>;
/// Asks one window to close (it may refuse, and say so with its own question).
pub type Close = Rc<dyn Fn(&WindowId)>;

thread_local! {
    static STATE: RefCell<SessionEnd> = RefCell::new(SessionEnd::default());
    static HOOKS: RefCell<Option<(WindowList, Close, Rc<SessionEndCard>)>> = const { RefCell::new(None) };
    static TIMER: Cell<bool> = const { Cell::new(false) };
    static ASKING: Cell<bool> = const { Cell::new(false) };
    static EPOCH: Instant = Instant::now();
}

/// Gives the sign-out wait the windows, the way to ask one to close, and the card. The shell calls it once, on the GTK
/// thread. Until then a request runs its action at once, as it did before this wait existed.
pub fn install(windows: WindowList, close: Close, card: Rc<SessionEndCard>) {
    HOOKS.with(|hooks| *hooks.borrow_mut() = Some((windows, close, card)));
}

fn now_ms() -> u64 {
    EPOCH.with(|epoch| u64::try_from(epoch.elapsed().as_millis()).unwrap_or(u64::MAX))
}

/// The windows as they are now, or `None` when the shell cannot read them.
fn windows_now() -> Option<Vec<WindowInfo>> {
    HOOKS.with(|hooks| hooks.borrow().as_ref().map(|(windows, _, _)| windows()))
}

/// Asks for the action. `logind` is asked first, on a thread, which programs block it.
pub fn request(action: Action) {
    let Some(what) = action.blocked_by() else {
        begin(action, Vec::new());
        return;
    };
    std::thread::spawn(move || {
        let blockers = logind::blockers(what).unwrap_or_default();
        glib::idle_add_once(move || begin(action, blockers));
    });
}

/// The action runs when no window is left open and nothing blocks it: after the wait the card is shown, and the last
/// window closing, the last block going, or "anyway" ends it.
fn begin(action: Action, blockers: Vec<Blocker>) {
    for blocker in &blockers {
        eprintln!("zohara-shell: {} is blocked by {}", action.word(), blocker.who);
    }
    let Some(windows) = windows_now() else {
        crate::system::run_power(action.word(), false);
        return;
    };
    let (step, up) = STATE.with(|state| {
        let mut state = state.borrow_mut();
        let step = state.request(action, now_ms(), &windows, lines(blockers));
        (step, state.has_card())
    });
    // a new request may leave the old card behind
    if !up {
        card_hide();
    }
    apply(step);
}

fn lines(blockers: Vec<Blocker>) -> Vec<String> {
    blockers.into_iter().map(|b| format!("{}: {}", b.who, b.why)).collect()
}

/// While programs block the waiting action, asks now and then whether they still do.
fn ask_blockers_again() {
    let Some(action) = STATE.with(|state| state.borrow().blocked()) else { return };
    let Some(what) = action.blocked_by() else { return };
    if ASKING.replace(true) {
        return;
    }
    std::thread::spawn(move || {
        let found = logind::blockers(what);
        glib::idle_add_once(move || {
            ASKING.set(false);
            // no answer is not "nothing blocks"
            if let Some(found) = found {
                STATE.with(|state| state.borrow_mut().set_blockers(action, lines(found)));
            }
        });
    });
}

/// The card's Go back, and Escape: the request is dropped, and nothing else happens.
pub fn go_back() {
    STATE.with(|state| state.borrow_mut().go_back());
    card_hide();
}

/// The card's "<action> anyway": the action runs now, and the windows still open are left to the person.
pub fn anyway() {
    let action = STATE.with(|state| state.borrow_mut().anyway());
    card_hide();
    if let Some((action, over)) = action {
        crate::system::run_power(action.word(), over);
    }
}

/// Does what the model asks: windows are told to close, the card is shown or refreshed, and the action runs. The
/// state is not borrowed while the windows and the card are touched.
fn apply(step: Step) {
    let parts = HOOKS.with(|hooks| hooks.borrow().as_ref().map(|(_, close, card)| (Rc::clone(close), Rc::clone(card))));
    if let Some((close, card)) = &parts {
        for id in &step.close {
            close(id);
        }
        if let Some(shown) = &step.card {
            card.show(shown);
            // read back from the card itself; only the heading and the blockers, as window titles stay out of the log
            if !shown.blockers.is_empty() {
                let said = card.lines().into_iter().take(1 + shown.blockers.len()).collect::<Vec<_>>();
                eprintln!("zohara-shell: the card says: {}", said.join(" | "));
            }
        }
    }
    if let Some(action) = step.run {
        card_hide();
        crate::system::run_power(action.word(), false);
    }
    if STATE.with(|state| state.borrow().is_pending()) {
        ensure_timer();
    }
}

fn card_hide() {
    HOOKS.with(|hooks| {
        if let Some((_, _, card)) = hooks.borrow().as_ref() {
            card.hide();
        }
    });
}

/// One timer looks at the windows while a request waits, and stops when none does.
fn ensure_timer() {
    if TIMER.with(Cell::get) {
        return;
    }
    TIMER.with(|timer| timer.set(true));
    let mut looks = 0u8;
    glib::timeout_add_local(LOOK_EVERY, move || {
        if !STATE.with(|state| state.borrow().is_pending()) {
            TIMER.with(|timer| timer.set(false));
            return glib::ControlFlow::Break;
        }
        looks = (looks + 1) % ASK_BLOCKERS_EVERY;
        if looks == 0 {
            ask_blockers_again();
        }
        if let Some(windows) = windows_now() {
            let step = STATE.with(|state| state.borrow_mut().tick(now_ms(), &windows));
            apply(step);
        }
        glib::ControlFlow::Continue
    });
}
