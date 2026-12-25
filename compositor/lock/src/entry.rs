//! What has been typed, and what is shown about it. No drawing and no Wayland here, so it can be tested.

/// Longer than any password; more is ignored.
pub const MOST_BYTES: usize = 512;

/// A password in memory: never moved to a larger buffer (which would leave copies behind) and wiped when dropped.
pub struct Secret(Vec<u8>);

impl Secret {
    pub fn new() -> Self {
        Self(Vec::with_capacity(MOST_BYTES))
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn characters(&self) -> usize {
        // every byte that does not continue a UTF-8 character starts one
        self.0.iter().filter(|b| (**b & 0xC0) != 0x80).count()
    }

    fn push(&mut self, text: &str) {
        if self.0.len() + text.len() <= MOST_BYTES {
            self.0.extend_from_slice(text.as_bytes());
        }
    }

    fn pop(&mut self) {
        let Some(start) = self.0.iter().rposition(|b| (*b & 0xC0) != 0x80) else { return };
        wipe(&mut self.0[start..]);
        self.0.truncate(start);
    }

    fn clear(&mut self) {
        wipe(&mut self.0);
        self.0.clear();
    }
}

fn wipe(bytes: &mut [u8]) {
    bytes.fill(0);
    // keeps the compiler from dropping the write as unused
    std::hint::black_box(bytes);
}

impl Drop for Secret {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Ready,
    Checking,
    /// The last password was refused; the text says why, when there is more to say than "wrong".
    Refused(String),
    Unlocking,
}

pub enum Key<'a> {
    Text(&'a str),
    Backspace,
    Clear,
    Enter,
}

pub struct Entry {
    typed: Secret,
    pub status: Status,
    /// The account has no password: Enter with nothing typed is checked too. Without this it is not sent, because an
    /// empty try counts as a wrong one.
    pub no_password: bool,
}

impl Entry {
    pub fn new() -> Self {
        Self { typed: Secret::new(), status: Status::Ready, no_password: false }
    }

    pub fn characters(&self) -> usize {
        self.typed.characters()
    }

    /// The password's bytes, as they are typed: borrowed, never copied (the eye shows them).
    pub fn password(&self) -> &[u8] {
        self.typed.bytes()
    }

    /// A key. Returns the password when it is to be checked now.
    pub fn key(&mut self, key: Key<'_>) -> Option<Secret> {
        // while a password is being checked, or after the right one, keys do nothing
        if matches!(self.status, Status::Checking | Status::Unlocking) {
            return None;
        }
        match key {
            Key::Text(text) => {
                if !text.is_empty() && !text.chars().any(char::is_control) {
                    self.typed.push(text);
                    self.status = Status::Ready;
                }
            }
            Key::Backspace => {
                self.typed.pop();
                self.status = Status::Ready;
            }
            Key::Clear => {
                self.typed.clear();
                self.status = Status::Ready;
            }
            Key::Enter => {
                if self.typed.characters() > 0 || self.no_password {
                    self.status = Status::Checking;
                    return Some(std::mem::replace(&mut self.typed, Secret::new()));
                }
            }
        }
        None
    }

    /// The answer to the password being checked. True: unlock now.
    pub fn answer(&mut self, result: Result<(), String>) -> bool {
        if self.status != Status::Checking {
            return false;
        }
        match result {
            Ok(()) => {
                self.status = Status::Unlocking;
                true
            }
            Err(why) => {
                // the password may have been set while the screen was locked: no more empty tries until the account
                // has been looked at again
                self.no_password = false;
                self.status = Status::Refused(why);
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(entry: &mut Entry, text: &str) {
        assert!(entry.key(Key::Text(text)).is_none());
    }

    #[test]
    fn typing_erasing_and_sending() {
        let mut e = Entry::new();
        typed(&mut e, "ab");
        typed(&mut e, "é");
        typed(&mut e, "c");
        e.key(Key::Backspace);
        assert_eq!(e.characters(), 3);
        e.key(Key::Backspace);
        assert_eq!(e.characters(), 2);
        let sent = e.key(Key::Enter).unwrap();
        assert_eq!(sent.bytes(), b"ab");
        assert_eq!((e.status.clone(), e.characters()), (Status::Checking, 0));
    }

    #[test]
    fn nothing_typed_is_not_checked() {
        let mut e = Entry::new();
        assert!(e.key(Key::Enter).is_none());
        e.key(Key::Backspace);
        assert_eq!(e.status, Status::Ready);
    }

    #[test]
    fn an_account_without_a_password_sends_enter_alone_and_is_still_checked() {
        let mut e = Entry { no_password: true, ..Entry::new() };
        let sent = e.key(Key::Enter).unwrap();
        assert!(sent.bytes().is_empty());
        assert_eq!(e.status, Status::Checking);
        assert!(!e.answer(Err("no".into())), "the check decides, not the flag");
        assert!(e.key(Key::Enter).is_none(), "a second empty try would count against an account that has a password now");
        // looked at again: still no password
        e.no_password = true;
        assert!(e.key(Key::Enter).is_some());
        assert!(e.answer(Ok(())));
    }

    #[test]
    fn keys_wait_while_checking() {
        let mut e = Entry::new();
        typed(&mut e, "x");
        assert!(e.key(Key::Enter).is_some());
        typed(&mut e, "more");
        assert!(e.key(Key::Enter).is_none());
        assert_eq!(e.characters(), 0);
    }

    #[test]
    fn a_wrong_password_stays_locked_and_a_right_one_unlocks_once() {
        let mut e = Entry::new();
        // an answer nobody asked for does nothing
        assert!(!e.answer(Ok(())));
        typed(&mut e, "x");
        e.key(Key::Enter);
        assert!(!e.answer(Err("no".into())));
        assert_eq!(e.status, Status::Refused("no".into()));
        typed(&mut e, "y");
        assert_eq!(e.status, Status::Ready);
        e.key(Key::Enter);
        assert!(e.answer(Ok(())));
        assert!(!e.answer(Ok(())));
        typed(&mut e, "z");
        assert_eq!(e.characters(), 0);
    }

    #[test]
    fn control_characters_and_too_much_are_ignored() {
        let mut e = Entry::new();
        typed(&mut e, "\t");
        typed(&mut e, "\u{1b}");
        assert_eq!(e.characters(), 0);
        typed(&mut e, &"a".repeat(MOST_BYTES));
        typed(&mut e, "b");
        assert_eq!(e.characters(), MOST_BYTES);
    }

    #[test]
    fn the_buffer_never_moves() {
        let mut s = Secret::new();
        let before = s.0.as_ptr();
        for _ in 0..MOST_BYTES {
            s.push("q");
        }
        assert_eq!(before, s.0.as_ptr());
    }
}
