//! What the person chose for the bars, the clock and the cards, as `desktop.toml` says it now. One copy for the shell's one
//! GTK thread: the parts look here when they act, so nothing is built anew for a change.

use std::cell::RefCell;

use shell_model::choices::{ClockConfig, OsdConfig, TaskbarConfig};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    pub taskbar: TaskbarConfig,
    pub clock: ClockConfig,
    pub osd: OsdConfig,
}

thread_local! {
    static NOW: RefCell<Choices> = RefCell::default();
}

pub fn set(choices: Choices) {
    NOW.with(|now| *now.borrow_mut() = choices);
}

pub fn get() -> Choices {
    NOW.with(|now| now.borrow().clone())
}
