//! What the person has typed into the reply boxes and which box they are in. A draft belongs to the notification and to
//! the program that asked: it is never shown or sent for another one. Nothing here is written anywhere.

use std::collections::HashMap;

#[derive(Default)]
pub struct Drafts {
    /// By notification: who asked, and the words so far. Only ones with words.
    typed: HashMap<u32, (String, String)>,
    /// The box the keyboard is in, and whose it is.
    inside: Option<(u32, String)>,
}

impl Drafts {
    /// The person is in the box of `id`, which holds `text`. Returns the box they were in before.
    pub fn write(&mut self, id: u32, sender: &str, text: String) -> Option<u32> {
        if text.is_empty() {
            self.typed.remove(&id);
        } else {
            self.typed.insert(id, (sender.to_owned(), text));
        }
        self.inside.replace((id, sender.to_owned())).map(|was| was.0)
    }

    /// What was typed for this program's question.
    pub fn text(&self, id: u32, sender: &str) -> Option<&str> {
        self.typed.get(&id).filter(|t| t.0 == sender).map(|t| t.1.as_str())
    }

    pub fn inside(&self) -> Option<u32> {
        self.inside.as_ref().map(|i| i.0)
    }

    /// The keyboard is elsewhere; the words stay. Returns the box that was left.
    pub fn leave(&mut self) -> Option<u32> {
        self.inside.take().map(|i| i.0)
    }

    /// Sent, or given up.
    pub fn forget(&mut self, id: u32) {
        self.typed.remove(&id);
        if self.inside() == Some(id) {
            self.inside = None;
        }
    }

    /// Whether its pop-up is to stay: the person is in the box, or has words in it.
    pub fn holds(&self, id: u32) -> bool {
        self.inside() == Some(id) || self.typed.contains_key(&id)
    }

    /// Those that are to stay.
    pub fn held(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = self.typed.keys().copied().collect();
        ids.extend(self.inside().filter(|id| !self.typed.contains_key(id)));
        ids.sort_unstable();
        ids
    }

    /// Drops what no longer has its question: `asks` says whether this sender still asks under this id. Returns those
    /// dropped.
    pub fn keep(&mut self, asks: impl Fn(u32, &str) -> bool) -> Vec<u32> {
        let mut gone = Vec::new();
        self.typed.retain(|&id, t| {
            let stays = asks(id, &t.0);
            if !stays {
                gone.push(id);
            }
            stays
        });
        if self.inside.as_ref().is_some_and(|(id, sender)| !asks(*id, sender)) {
            gone.extend(self.leave().filter(|id| !gone.contains(id)));
        }
        gone
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_box_keeps_its_own_words() {
        let mut d = Drafts::default();
        assert_eq!(d.write(1, ":1.1", "to one".into()), None);
        assert_eq!(d.write(2, ":1.2", "to two".into()), Some(1));
        assert_eq!(d.text(1, ":1.1"), Some("to one"));
        assert_eq!(d.text(2, ":1.2"), Some("to two"));
        assert_eq!(d.held(), [1, 2]);
        assert_eq!(d.leave(), Some(2));
        assert!(d.holds(2), "the words stay when the keyboard goes");
        d.forget(2);
        assert!(!d.holds(2) && d.holds(1));
    }

    #[test]
    fn words_for_one_program_are_never_another_ones() {
        let mut d = Drafts::default();
        d.write(7, ":1.1", "secret".into());
        assert_eq!(d.text(7, ":1.9"), None);
        // the card was taken over, is gone, or takes no answer any more
        assert_eq!(d.keep(|_, sender| sender == ":1.9"), [7]);
        assert_eq!((d.inside(), d.text(7, ":1.1")), (None, None));
    }

    #[test]
    fn an_empty_box_holds_only_while_the_person_is_in_it() {
        let mut d = Drafts::default();
        d.write(3, ":1.1", "a".into());
        d.write(3, ":1.1", String::new());
        assert_eq!(d.held(), [3]);
        d.leave();
        assert!(d.held().is_empty() && !d.holds(3));
        d.write(4, ":1.1", String::new());
        assert_eq!(d.keep(|_, _| false), [4]);
        assert_eq!(d.inside(), None);
    }
}
