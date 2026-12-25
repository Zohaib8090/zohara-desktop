//! The power button of the lock screen: Sleep, Restart and Shut down behind one button. Restart and Shut down ask again
//! before they go. The commands are the shell's own (`systemctl`), fixed here: nothing typed or read from a file runs.
//! `[lock] power = false` hides the button.

use std::process::Command;

/// What the power menu can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Sleep,
    Restart,
    Shutdown,
}

impl Choice {
    /// The command, by name and arguments. Fixed: no other program is started from the lock screen.
    pub fn command(self) -> &'static [&'static str] {
        match self {
            Self::Sleep => &["systemctl", "suspend"],
            Self::Restart => &["systemctl", "reboot"],
            Self::Shutdown => &["systemctl", "poweroff"],
        }
    }

    /// The label on the menu's button.
    pub fn label(self) -> &'static str {
        match self {
            Self::Sleep => "Sleep",
            Self::Restart => "Restart",
            Self::Shutdown => "Shut down",
        }
    }

    /// The question asked before it goes.
    pub fn question(self) -> &'static str {
        match self {
            Self::Sleep => "Sleep the computer?",
            Self::Restart => "Restart the computer?",
            Self::Shutdown => "Shut down the computer?",
        }
    }

    /// Whether it asks again before it goes.
    pub fn asks(self) -> bool {
        !matches!(self, Self::Sleep)
    }
}

/// The menu as it is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    Closed,
    /// The three choices.
    Open,
    /// One choice that asks again.
    Asks(Choice),
}

/// What a press on the menu leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    Run(Choice),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Power {
    pub enabled: bool,
    pub menu: Menu,
}

impl Power {
    /// With the button there or not, and the menu closed.
    pub fn new(enabled: bool) -> Self {
        Self { enabled, menu: Menu::Closed }
    }

    /// The power button: opens the menu, or closes it.
    pub fn toggle(&mut self) {
        self.menu = if self.menu == Menu::Closed { Menu::Open } else { Menu::Closed };
    }

    /// One of the three choices. Sleep goes at once; the others ask first.
    pub fn pick(&mut self, choice: Choice) -> Outcome {
        if self.menu != Menu::Open {
            return Outcome::Nothing;
        }
        if choice.asks() {
            self.menu = Menu::Asks(choice);
            Outcome::Nothing
        } else {
            self.menu = Menu::Closed;
            Outcome::Run(choice)
        }
    }

    /// The answer to the question: Yes goes, No (or Cancel) closes the menu.
    pub fn answer(&mut self, yes: bool) -> Outcome {
        let Menu::Asks(choice) = self.menu else { return Outcome::Nothing };
        self.menu = Menu::Closed;
        if yes { Outcome::Run(choice) } else { Outcome::Nothing }
    }
}

/// Starts the command of a choice and waits for it on a thread of its own. Nothing is shown when it cannot start.
pub fn run(choice: Choice) {
    let (program, args) = match choice.command().split_first() {
        Some((program, args)) => (*program, args),
        None => return,
    };
    match Command::new(program).args(args).spawn() {
        Ok(mut child) => {
            let _ = std::thread::Builder::new().name("power".into()).spawn(move || {
                let _ = child.wait();
            });
        }
        Err(e) => eprintln!("zohara-lock: could not start {program}: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> Power {
        Power { enabled: true, menu: Menu::Open }
    }

    #[test]
    fn sleep_goes_at_once_and_closes_the_menu() {
        let mut p = open();
        assert_eq!(p.pick(Choice::Sleep), Outcome::Run(Choice::Sleep));
        assert_eq!(p.menu, Menu::Closed);
    }

    #[test]
    fn restart_and_shut_down_ask_again() {
        let mut p = open();
        assert_eq!(p.pick(Choice::Restart), Outcome::Nothing);
        assert_eq!(p.menu, Menu::Asks(Choice::Restart));
        assert_eq!(p.answer(false), Outcome::Nothing);
        assert_eq!(p.menu, Menu::Closed);

        p.toggle();
        p.pick(Choice::Shutdown);
        assert_eq!(p.answer(true), Outcome::Run(Choice::Shutdown));
        assert_eq!(p.menu, Menu::Closed);
        // a second answer with nothing asked does nothing
        assert_eq!(p.answer(true), Outcome::Nothing);
    }

    #[test]
    fn a_choice_needs_the_open_menu() {
        let mut p = Power { enabled: true, menu: Menu::Closed };
        assert_eq!(p.pick(Choice::Sleep), Outcome::Nothing);
        p.toggle();
        assert_eq!(p.menu, Menu::Open);
        p.toggle();
        assert_eq!(p.menu, Menu::Closed);
    }

    #[test]
    fn the_commands_are_the_fixed_systemctl_ones() {
        assert_eq!(Choice::Sleep.command(), ["systemctl", "suspend"]);
        assert_eq!(Choice::Restart.command(), ["systemctl", "reboot"]);
        assert_eq!(Choice::Shutdown.command(), ["systemctl", "poweroff"]);
        assert!(Choice::Restart.asks() && Choice::Shutdown.asks() && !Choice::Sleep.asks());
    }
}
