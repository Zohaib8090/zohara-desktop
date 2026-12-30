//! Sounds for key presses, an extension of Zohara Extensions: this is all that leaves the compositor about a key for it.
//! `+or` says that a key went down on a real keyboard, `-ss` that Space came up on the on-screen one. Space, Enter and
//! "another key" are told apart, and nothing more: which key it was, its letter, the modifiers and the window stay here.
//!
//! It goes over a line of its own, a pair of datagram sockets made here, whose one end is the standard output of the
//! program the compositor starts itself (`extensions.rs`). No other program can find or join it. The program says
//! `listen` while an extension has sounds for keys, and `stop` after that; without it nothing is said.
//!
//! Silent, whatever was asked: behind the lock, while a text field that takes a password or a PIN is in focus
//! (`text_field`), and while the password dialog is up. A program that does not say that its field is secret, as in a
//! terminal or through X11, cannot be told from any other; for those too no more than the above is said.

use std::{collections::BTreeSet, os::unix::net::UnixDatagram};

use smithay::{
    backend::input::{KeyState, Keycode},
    reexports::calloop::{Interest, Mode, PostAction, RegistrationToken, generic::Generic},
};

use crate::state::State;

/// The variable that tells the program its standard output is this line.
pub const SAID_BY: (&str, &str) = ("ZOHARA_KEY_LINE", "stdout");

/// How many requests are read in one go.
const MOST_AT_ONCE: usize = 16;

#[derive(Default)]
pub struct KeyLine {
    socket: Option<UnixDatagram>,
    token: Option<RegistrationToken>,
    listening: bool,
    /// The keys whose press was said, so that one that went down in a password box does not come up aloud.
    said: BTreeSet<(u32, bool)>,
}

/// The kind of a key, by its number in Linux's `input-event-codes.h`. None for what is no key of a keyboard, such as the
/// power button.
fn kind(code: u32) -> Option<char> {
    match code {
        57 => Some('s'),
        28 | 96 => Some('e'),
        // power, sleep and wake up
        116 | 142 | 143 => None,
        1..=248 => Some('o'),
        _ => None,
    }
}

impl KeyLine {
    /// The three letters to say for a key, when there is something to say. `silent`: nothing may be heard now.
    fn word(&mut self, code: u32, down: bool, screen: bool, silent: bool) -> Option<[u8; 3]> {
        let kind = kind(code)?;
        let key = (code, screen);
        if down {
            if silent || !self.listening {
                return None;
            }
            self.said.insert(key);
        } else if !self.said.remove(&key) || silent || !self.listening {
            return None;
        }
        Some([if down { b'+' } else { b'-' }, kind as u8, if screen { b's' } else { b'r' }])
    }

    fn asked(&mut self, word: &[u8]) {
        match word {
            b"listen" => self.listening = true,
            b"stop" => {
                self.listening = false;
                self.said.clear();
            }
            _ => {}
        }
    }
}

impl State {
    /// Makes the line anew, for a program that is about to start, and gives its end. None: it starts without one.
    pub fn new_key_line(&mut self) -> Option<UnixDatagram> {
        if let Some(token) = std::mem::take(&mut self.extensions.key_line).token {
            self.handle.remove(token);
        }
        let made = || -> std::io::Result<_> {
            let (ours, theirs) = UnixDatagram::pair()?;
            ours.set_nonblocking(true)?;
            let heard = ours.try_clone()?;
            Ok((ours, theirs, heard))
        };
        let (ours, theirs, heard) = made().inspect_err(|e| eprintln!("zohara-session: no sounds for keys: {e}")).ok()?;
        let added = self.handle.insert_source(Generic::new(heard, Interest::READ, Mode::Level), |_, socket, state| {
            let mut word = [0; 16];
            for _ in 0..MOST_AT_ONCE {
                let Ok(n) = socket.recv(&mut word) else { break };
                state.extensions.key_line.asked(&word[..n]);
            }
            Ok(PostAction::Continue)
        });
        let token = added.inspect_err(|e| eprintln!("zohara-session: no sounds for keys: {e}")).ok()?;
        self.extensions.key_line = KeyLine { socket: Some(ours), token: Some(token), ..Default::default() };
        Some(theirs)
    }

    /// A key went down or up: on the on-screen keyboard (`screen`) or on a real one.
    pub(crate) fn say_key(&mut self, code: Keycode, state: KeyState, screen: bool) {
        if !self.extensions.key_line.listening {
            return;
        }
        let silent = self.lock.locked || self.text_input.secret() || self.guarded_dialog().is_some();
        let line = &mut self.extensions.key_line;
        // xkb counts from 8
        let word = line.word(code.raw().saturating_sub(8), state == KeyState::Pressed, screen, silent);
        // one that is not read is not waited for: a late sound is worse than none
        if let (Some(word), Some(socket)) = (word, &line.socket) {
            let _ = socket.send(&word);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listening() -> KeyLine {
        let mut l = KeyLine::default();
        l.asked(b"listen");
        l
    }

    #[test]
    fn letters_cannot_be_told_apart() {
        let mut l = listening();
        // Esc, the digits, Q to P, A to L, Z to M, Backspace, Tab, the modifiers, the arrows, F1 to F12, the number pad
        let others = (1..=248).filter(|c| ![57, 28, 96, 116, 142, 143].contains(c));
        let words: BTreeSet<_> = others.map(|c| l.word(c, true, false, false)).collect();
        assert_eq!(words, [Some(*b"+or")].into());
        assert_eq!(l.word(57, true, true, false), Some(*b"+ss"));
        assert_eq!((l.word(28, true, false, false), l.word(96, true, false, false)), (Some(*b"+er"), Some(*b"+er")));
        assert_eq!(l.word(28, false, false, false), Some(*b"-er"));
        assert_eq!((l.word(116, true, false, false), l.word(0x110, true, false, false)), (None, None));
    }

    #[test]
    fn a_password_is_silent_to_the_last_key() {
        let mut l = listening();
        assert_eq!(l.word(30, true, false, true), None);
        assert_eq!(l.word(30, false, false, false), None, "it went down in the password box");
        assert_eq!(l.word(28, true, false, false), Some(*b"+er"));
        assert_eq!(l.word(28, false, false, true), None, "it opened one");
        assert_eq!(l.word(28, false, false, false), None);
    }

    #[test]
    fn nothing_is_said_unasked() {
        let mut l = KeyLine::default();
        assert_eq!(l.word(30, true, false, false), None);
        l.asked(b"everything");
        assert_eq!(l.word(30, true, false, false), None);
        l.asked(b"listen");
        assert!(l.word(30, true, false, false).is_some());
        l.asked(b"stop");
        assert_eq!((l.word(30, false, false, false), l.said.len()), (None, 0));
    }
}
