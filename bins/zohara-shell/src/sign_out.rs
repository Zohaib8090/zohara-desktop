//! Sign out, restart and shut down wait for the programs to close first (Lane D, D3). The rules are in
//! `shell_model::session_end`; this is the GTK side. The windows are asked to close, a timer looks at them again while a
//! request waits, and the card lists the ones still open. Nothing is killed here, and the shell never forces the action.
//! The state is kept on the GTK thread, as the launch feedback keeps its own.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::glib;
use shell_model::session_end::{Action, SessionEnd, Step};
use shell_model::{WindowId, WindowInfo};
use shell_surface::SessionEndCard;

/// How often the windows are looked at while a request waits.
const LOOK_EVERY: Duration = Duration::from_millis(250);

/// Reads the windows as they are now.
pub type WindowList = Rc<dyn Fn() -> Vec<WindowInfo>>;
/// Asks one window to close (it may refuse, and say so with its own question).
pub type Close = Rc<dyn Fn(&WindowId)>;

thread_local! {
    static STATE: RefCell<SessionEnd> = RefCell::new(SessionEnd::default());
    static HOOKS: RefCell<Option<(WindowList, Close, Rc<SessionEndCard>)>> = const { RefCell::new(None) };
    static TIMER: Cell<bool> = const { Cell::new(false) };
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

/// Asks for the action. It runs when no window is left open, after the wait the card is shown and the last window
/// closes, or by "anyway".
pub fn request(action: Action) {
    let Some(windows) = windows_now() else {
        crate::system::run_power(action.word());
        return;
    };
    let step = STATE.with(|state| state.borrow_mut().request(action, now_ms(), &windows));
    apply(step);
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
    if let Some(action) = action {
        crate::system::run_power(action.word());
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
        }
    }
    if let Some(action) = step.run {
        card_hide();
        crate::system::run_power(action.word());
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
    glib::timeout_add_local(LOOK_EVERY, || {
        if !STATE.with(|state| state.borrow().is_pending()) {
            TIMER.with(|timer| timer.set(false));
            return glib::ControlFlow::Break;
        }
        if let Some(windows) = windows_now() {
            let step = STATE.with(|state| state.borrow_mut().tick(now_ms(), &windows));
            apply(step);
        }
        glib::ControlFlow::Continue
    });
}
