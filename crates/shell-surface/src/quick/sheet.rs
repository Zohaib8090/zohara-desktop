//! Draws a page of the panel in place. A page is a list of parts, each with a name and a key that says what its widgets
//! are built from. A part whose key is the same keeps its widgets and only has its values set again, so a redraw (a
//! program starting, a network action, a timer) cuts no slider drag, closes no drop-down, keeps the keyboard where it
//! is and wipes no typed text.

use gtk4::{Box as GtkBox, Popover, Widget, prelude::*};

use super::Now;

/// The class a slider carries while the pointer or a finger holds it.
pub(super) const HELD: &str = "qs-held";

/// Sets the values of a part's widgets from what is known now.
pub(super) type Update = Box<dyn Fn(&Now)>;

/// One part of a page as it is drawn.
pub(super) struct Part {
    name: String,
    key: String,
    widget: Widget,
    update: Option<Update>,
}

/// What happens to a part when the page is drawn again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fate {
    /// Its widgets stay.
    Keep,
    /// Its key changed while the person is busy with it: the old widgets stay until a later drawing.
    Later,
    /// It is new, or built from something else now.
    Build,
}

/// `old` is the key the part of this name was built with, if there is one.
pub(super) fn fate(old: Option<&str>, key: &str, busy: impl FnOnce() -> bool) -> Fate {
    match old {
        Some(old) if old == key => Fate::Keep,
        Some(_) if busy() => Fate::Later,
        _ => Fate::Build,
    }
}

/// Whether the person is busy with something inside: a slider held, or a drop-down open.
pub(super) fn busy(widget: &Widget) -> bool {
    if widget.has_css_class(HELD) || (widget.is::<Popover>() && widget.is_visible()) {
        return true;
    }
    let mut child = widget.first_child();
    while let Some(inner) = child {
        if busy(&inner) {
            return true;
        }
        child = inner.next_sibling();
    }
    false
}

/// Where the widget with the keyboard is under `top`, as the number of each child on the way down.
fn focus_in(top: &Widget) -> Option<Vec<usize>> {
    let mut at = top.root()?.focus()?;
    let mut path = Vec::new();
    while at != *top {
        let mut before = 0;
        let mut sibling = at.prev_sibling();
        while let Some(s) = sibling {
            before += 1;
            sibling = s.prev_sibling();
        }
        path.push(before);
        at = at.parent()?;
    }
    path.reverse();
    Some(path)
}

/// The widget at such a place under `top`.
fn follow(top: &Widget, path: &[usize]) -> Option<Widget> {
    path.iter().try_fold(top.clone(), |at, &n| {
        let mut child = at.first_child();
        for _ in 0..n {
            child = child?.next_sibling();
        }
        child
    })
}

/// A drawing of a page in the box `into`, which holds nothing but the parts of the last drawing.
pub(super) struct Sheet<'a> {
    into: GtkBox,
    now: Option<&'a Now>,
    old: Vec<Part>,
    new: Vec<Part>,
    /// A part that had the keyboard and is built anew: the new widgets and the place the keyboard had.
    focus: Option<(Widget, Vec<usize>)>,
    later: bool,
}

impl<'a> Sheet<'a> {
    pub(super) fn new(into: GtkBox, old: Vec<Part>, now: Option<&'a Now>) -> Self {
        Self { into, now, old, new: Vec::new(), focus: None, later: false }
    }

    fn part(&mut self, name: &str, key: &str, build: impl FnOnce() -> (Widget, Option<Update>)) {
        let found = self.old.iter().position(|p| p.name == name);
        let old = found.map(|i| (self.old[i].key.as_str(), self.old[i].widget.clone()));
        let fate = fate(old.as_ref().map(|o| o.0), key, || old.as_ref().is_some_and(|o| busy(&o.1)));
        let part = match (fate, found) {
            (Fate::Keep | Fate::Later, Some(i)) => {
                self.later |= fate == Fate::Later;
                self.old.remove(i)
            }
            _ => {
                let path = old.as_ref().and_then(|o| focus_in(&o.1));
                let (widget, update) = build();
                if let Some(path) = path {
                    self.focus = Some((widget.clone(), path));
                }
                Part { name: name.to_owned(), key: key.to_owned(), widget, update }
            }
        };
        if let (Some(update), Some(now)) = (&part.update, self.now) {
            update(now);
        }
        self.new.push(part);
    }

    /// A part whose values are set at each drawing.
    pub(super) fn live(&mut self, name: &str, key: &str, build: impl FnOnce() -> (Widget, Update)) {
        self.part(name, key, || {
            let (widget, update) = build();
            (widget, Some(update))
        });
    }

    /// A part that is all said by its key.
    pub(super) fn still<W: IsA<Widget>>(&mut self, name: &str, key: &str, build: impl FnOnce() -> W) {
        self.part(name, key, || (build().upcast(), None));
    }

    /// Takes away the parts that are gone and puts the others in their order. Returns the parts, and whether one of
    /// them waits to be built anew.
    pub(super) fn finish(self) -> (Vec<Part>, bool) {
        for gone in &self.old {
            self.into.remove(&gone.widget);
        }
        let mut before: Option<Widget> = None;
        for part in &self.new {
            if part.widget.parent().as_ref() != Some(self.into.upcast_ref()) {
                self.into.insert_child_after(&part.widget, before.as_ref());
            } else if part.widget.prev_sibling() != before {
                // moved inside the box, not taken out: the keyboard stays in it
                self.into.reorder_child_after(&part.widget, before.as_ref());
            }
            before = Some(part.widget.clone());
        }
        if let Some((widget, path)) = self.focus
            && let Some(target) = follow(&widget, &path)
        {
            target.grab_focus();
        }
        (self.new, self.later)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_built_anew_only_when_its_key_changes_and_nobody_is_busy_with_it() {
        assert_eq!(fate(None, "a", || false), Fate::Build, "a new part");
        assert_eq!(fate(Some("a"), "a", || false), Fate::Keep);
        assert_eq!(fate(Some("a"), "a", || true), Fate::Keep, "the same key: nothing to wait for");
        assert_eq!(fate(Some("a"), "b", || false), Fate::Build);
        assert_eq!(fate(Some("a"), "b", || true), Fate::Later, "a held slider or an open drop-down is not cut");
    }
}
