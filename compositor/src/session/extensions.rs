//! Zohara Extensions (the package `zohara-extensions`): the program that runs the extensions the person switched on in
//! Settings, each in a sandbox, and draws their controls. Such a control may press keys, so that a touch on it works a
//! program that only knows a keyboard, or move the pointer and click (`virtual_pointer.rs`). Both are given to no program that asks for them, only to one the compositor started
//! itself; so it is started here, on a connection of its own.
//!
//! It asks for that itself: started by the autostart folder or by Settings, on an ordinary connection, it sends
//! `extensions start` to the control socket (`control.rs`) and ends once the one started here runs. Any program of the
//! person can send that line, and gets nothing by it: the program run is the packaged one from the system's folders, with
//! no argument from outside, it ends at once while extensions are off, and it presses a key only for an extension that may,
//! while a finger is on one of its controls. Behind the lock its keys are dropped, as all of them are (`input_method.rs`).

use std::{
    collections::VecDeque,
    os::fd::OwnedFd,
    process::{Child, Command, Stdio},
    time::Instant,
};

use crate::{
    shell_proc::{held, may_start},
    state::{ClientState, State},
};

const PROGRAM: &str = "zohara-extensions";

#[derive(Default)]
pub struct Extensions {
    child: Option<Child>,
    starts: VecDeque<Instant>,
    /// Where it is told that a key was pressed, for the sounds of keys.
    pub key_line: crate::key_line::KeyLine,
}

impl Extensions {
    /// Whether it still runs. One that ended is taken note of, so that it does not stay behind as a dead entry.
    pub fn is_running(&mut self) -> bool {
        if self.child.as_mut().is_some_and(|c| !matches!(c.try_wait(), Ok(None))) {
            self.child = None;
        }
        self.child.is_some()
    }
}

impl State {
    /// Starts it, unless it runs or was started too often in the last minute.
    pub fn start_extensions(&mut self) {
        if self.extensions.is_running() {
            return;
        }
        let Some(program) = crate::programs::find(PROGRAM) else {
            eprintln!("zohara-session: no extensions: {PROGRAM} is not in the system's folders");
            return;
        };
        if !may_start(&mut self.extensions.starts, Instant::now()) {
            eprintln!("zohara-session: extensions were started too often, not again for now");
            return;
        }
        let mut command = Command::new(program);
        command.arg("run");
        // what can load other code into it (`LD_PRELOAD`, say) stays away, as from the shell
        for (name, _) in std::env::vars_os() {
            if name.to_str().is_some_and(held) {
                command.env_remove(name);
            }
        }
        // its standard output; what it prints goes to standard error
        if let Some(line) = self.new_key_line() {
            let (name, value) = crate::key_line::SAID_BY;
            command.stdout(Stdio::from(OwnedFd::from(line))).env(name, value);
        }
        let data = ClientState { extensions: true, ..Default::default() };
        self.extensions.child = self.start_on_own_connection(command, data, false, "start the extensions");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_that_ended_is_forgotten() {
        let mut e = Extensions::default();
        assert!(!e.is_running());
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        let _ = child.try_wait();
        e.child = Some(child);
        assert!(e.is_running());
        e.child.as_mut().unwrap().kill().unwrap();
        e.child.as_mut().unwrap().wait().unwrap();
        assert!(!e.is_running() && e.child.is_none());
    }
}
