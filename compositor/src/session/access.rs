//! Keyboard and pointer help for people who find the usual keys hard: sticky keys (modifiers one at a time), slow keys
//! (a key counts only when held long enough), bounce keys (a repeat too soon is ignored) and mouse keys (the number pad
//! moves the pointer). The decisions live here, apart from the input code, so they can be tested alone: a key of a real
//! keyboard goes in, and out come the keys the keyboard is to be told of (`Feed`). `keys_help.rs` does what they say.
//! Keys are given as raw key codes and X keysym numbers. Times are milliseconds from any one start.
//!
//! The settings are read from `[accessibility]` in `compositor.toml`; all of them are off by default. Each switch can
//! also be turned over the control socket (`Change`), until the file says something new about it.

use std::collections::{BTreeMap, BTreeSet};

use smithay::input::keyboard::{Keysym, keysyms as xkb};

use crate::colour::Filter;

/// Shortest and longest delay, in milliseconds, that slow keys and bounce keys accept from the file.
pub const DELAY_MIN: u64 = 20;
pub const DELAY_MAX: u64 = 2000;
/// Pointer movement, in pixels, per key press at the start of a hold; grows while the key is held.
pub const MOUSE_SPEED_MIN: f64 = 1.0;
pub const MOUSE_SPEED_MAX: f64 = 64.0;
/// A held number pad key moves once, waits this long, and then moves every `MOUSE_EVERY_MS`.
pub const MOUSE_DELAY_MS: u64 = 150;
pub const MOUSE_EVERY_MS: u64 = 30;
/// Held this long, the mouse key moves faster; each further step adds one more `MOUSE_ACCEL_STEP` of speed.
pub const MOUSE_ACCEL_MS: u64 = 150;
pub const MOUSE_ACCEL_STEP: f64 = 0.5;
/// The speed never goes past this many times the base step.
pub const MOUSE_ACCEL_MAX: f64 = 8.0;

/// The four modifiers sticky keys hold, in the order they are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modifier {
    Shift,
    Ctrl,
    Alt,
    Logo,
}

impl Modifier {
    /// The modifier a key is, from its left or right keysym (the key's own, without Shift or the others).
    pub fn of(keysym: u32) -> Option<Self> {
        match keysym {
            xkb::KEY_Shift_L | xkb::KEY_Shift_R => Some(Self::Shift),
            xkb::KEY_Control_L | xkb::KEY_Control_R => Some(Self::Ctrl),
            xkb::KEY_Alt_L | xkb::KEY_Alt_R => Some(Self::Alt),
            xkb::KEY_Super_L | xkb::KEY_Super_R => Some(Self::Logo),
            _ => None,
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Shift => 0,
            Self::Ctrl => 1,
            Self::Alt => 2,
            Self::Logo => 3,
        }
    }
}

/// The names of the four in a notice, in the order of `Modifier`.
const HELD_NAMES: [&str; 4] = ["shift", "ctrl", "alt", "super"];

/// Which modifiers sticky keys holds: for each, None when it does not, else whether it is locked.
pub type Held = [Option<bool>; 4];

/// What the shell is to be told now, if anything. `told` is what it was told last: nothing is said while the screen is
/// locked, so that stays as it was, and a change made there (also letting a key go) is told after the unlock.
pub fn to_tell(held: Held, told: Held, locked: bool) -> Option<Held> {
    (!locked && held != told).then_some(held)
}

/// What the shell's notice is told: `shift ctrl-locked`, or `none`. Only these words, never what was typed.
pub fn held_words(held: Held) -> String {
    let words: Vec<String> = held
        .iter()
        .zip(HELD_NAMES)
        .filter_map(|(state, name)| state.map(|locked| if locked { format!("{name}-locked") } else { name.to_string() }))
        .collect();
    if words.is_empty() { "none".to_owned() } else { words.join(" ") }
}

/// A key the keyboard is to be told of: pressed (`down`) or let go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Feed {
    pub code: u32,
    pub down: bool,
}

fn up(code: u32) -> Feed {
    Feed { code, down: false }
}

/// Sticky keys. A modifier that is tapped is not let go as far as the keyboard knows: it stays down for the next key
/// (latched), or until it is tapped a third time (locked). So programs, the shortcuts and the lock screen all see a held
/// key, and nothing else needs to know.
#[derive(Debug, Default)]
pub struct StickyKeys {
    /// The codes of each modifier's keys that are physically down.
    down: [Vec<u32>; 4],
    /// The modifier was used with another key while it was down, so letting go does not latch it.
    used: [bool; 4],
    latched: [bool; 4],
    locked: [bool; 4],
    /// The code the keyboard was told is down for each modifier.
    told: [Option<u32>; 4],
    /// Set when a second modifier key went down during this press; the presses stay ordinary until all are up.
    chord: bool,
}

impl StickyKeys {
    pub fn held(&self) -> Held {
        std::array::from_fn(|i| (self.locked[i] || self.latched[i]).then_some(self.locked[i]))
    }

    /// A modifier key went down. `busy`: an ordinary key was down already, so this is no tap.
    fn press(&mut self, m: Modifier, code: u32, busy: bool) -> Option<Feed> {
        let i = m.index();
        if self.down.iter().any(|d| !d.is_empty()) {
            self.chord = true;
        }
        self.down[i].push(code);
        self.used[i] = busy;
        if self.told[i].is_some() {
            return None;
        }
        self.told[i] = Some(code);
        Some(Feed { code, down: true })
    }

    /// A key was let go. One that did not go down here (not a modifier, or down since before sticky keys was on) is let
    /// go as it is.
    fn release(&mut self, code: u32) -> Option<Feed> {
        let Some(i) = (0..4).find(|&i| self.down[i].contains(&code)) else { return Some(up(code)) };
        self.down[i].retain(|c| *c != code);
        // a chord stays a chord until the last of its keys is up, so none of them latches
        let chorded = self.chord;
        if self.down.iter().all(Vec::is_empty) {
            self.chord = false;
        }
        if self.down[i].is_empty() && !chorded && !self.used[i] {
            if self.locked[i] {
                self.locked[i] = false;
            } else if self.latched[i] {
                self.latched[i] = false;
                self.locked[i] = true;
            } else {
                self.latched[i] = true;
            }
        }
        self.settle(i)
    }

    /// Lets a modifier go for the keyboard when nothing holds it any more.
    fn settle(&mut self, i: usize) -> Option<Feed> {
        if self.down[i].is_empty() && !self.latched[i] && !self.locked[i] { self.told[i].take().map(up) } else { None }
    }

    /// The modifiers that are down were used with something (a click, a turn of the wheel): no tap.
    fn used(&mut self) {
        for i in 0..4 {
            self.used[i] |= !self.down[i].is_empty();
        }
    }

    /// A key or a click took the latched modifiers: they are let go now.
    fn spend(&mut self) -> Vec<Feed> {
        self.used();
        self.latched = [false; 4];
        (0..4).filter_map(|i| self.settle(i)).collect()
    }

    /// Forgets everything. Returns the keys to let go: those the keyboard holds that no finger does.
    fn let_go(&mut self) -> Vec<Feed> {
        let all = std::mem::take(self);
        (0..4).filter_map(|i| all.told[i].filter(|c| !all.down[i].contains(c)).map(up)).collect()
    }
}

/// Slow keys: a key counts only if it was held for the delay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlowKeys {
    pub delay: u64,
}

/// Bounce keys: the same key again within the delay of the last time it was let go is ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BounceKeys {
    pub delay: u64,
}

impl BounceKeys {
    /// Whether a press at `now` counts, given when this key was last let go.
    pub fn counts(&self, last: Option<u64>, now: u64) -> bool {
        last.is_none_or(|t| now.saturating_sub(t) >= self.delay)
    }
}

/// What a key is to the filters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Modifier(Modifier),
    /// An ordinary key: it takes the latched modifiers.
    Plain,
    /// A key that leaves the latched modifiers be: a number pad key of mouse keys (they are for the click it moves
    /// towards) and a modifier that sticky keys does not hold, such as AltGr or a lock key.
    Other,
}

impl Kind {
    pub fn of(keysym: u32, mouse_keys: bool) -> Self {
        match Modifier::of(keysym) {
            Some(m) => Self::Modifier(m),
            None if Keysym::new(keysym).is_modifier_key() || (mouse_keys && mouse_key(keysym).is_some()) => Self::Other,
            None => Self::Plain,
        }
    }
}

/// The filters between a real keyboard and the desktop: bounce keys, then slow keys, then sticky keys.
#[derive(Debug, Default)]
pub struct Gate {
    /// Slow keys: held, not counted yet; the time each counts, and what it is.
    pending: BTreeMap<u32, (u64, Kind)>,
    /// Keys whose press was not let through: nor is their release.
    ignored: BTreeSet<u32>,
    /// Bounce keys: when each key was last let go.
    released: BTreeMap<u32, u64>,
    /// Ordinary keys that are down.
    ordinary: BTreeSet<u32>,
    sticky: StickyKeys,
}

impl Gate {
    pub fn held(&self) -> Held {
        self.sticky.held()
    }

    /// A key went down. Returns the keys to tell of now, and with slow keys the time after which to call `due`.
    pub fn press(&mut self, access: &Access, code: u32, kind: Kind, now: u64) -> (Vec<Feed>, Option<u64>) {
        if access.bounce().is_some_and(|b| !b.counts(self.released.get(&code).copied(), now)) {
            self.ignored.insert(code);
            return (Vec::new(), None);
        }
        self.ignored.remove(&code);
        match access.slow() {
            Some(slow) => {
                self.pending.insert(code, (now + slow.delay, kind));
                (Vec::new(), Some(slow.delay))
            }
            None => (self.accept(access, code, kind), None),
        }
    }

    fn accept(&mut self, access: &Access, code: u32, kind: Kind) -> Vec<Feed> {
        if let Kind::Modifier(m) = kind {
            return match access.sticky_keys {
                true => self.sticky.press(m, code, !self.ordinary.is_empty()).into_iter().collect(),
                false => vec![Feed { code, down: true }],
            };
        }
        self.ordinary.insert(code);
        let mut feed = vec![Feed { code, down: true }];
        if access.sticky_keys && kind == Kind::Plain {
            // after the key, so that the key is read with them
            feed.extend(self.sticky.spend());
        }
        feed
    }

    /// The slow keys that have been held long enough by `now`, the first pressed first.
    pub fn due(&mut self, access: &Access, now: u64) -> Vec<Feed> {
        let mut ready: Vec<(u64, u32, Kind)> = self.pending.iter().filter(|(_, (at, _))| *at <= now).map(|(c, (at, k))| (*at, *c, *k)).collect();
        // at the same moment a modifier is before the key it goes with
        ready.sort_by_key(|(at, code, kind)| (*at, !matches!(kind, Kind::Modifier(_)), *code));
        ready
            .into_iter()
            .flat_map(|(_, code, kind)| {
                self.pending.remove(&code);
                self.accept(access, code, kind)
            })
            .collect()
    }

    /// A key was let go.
    pub fn release(&mut self, access: &Access, code: u32, now: u64) -> Vec<Feed> {
        if self.ignored.remove(&code) {
            return Vec::new();
        }
        // held long enough, though the timer has not said so yet
        let mut feed = self.due(access, now);
        if self.pending.remove(&code).is_some() {
            return feed;
        }
        if access.bounce_keys {
            self.released.insert(code, now);
        }
        self.ordinary.remove(&code);
        match access.sticky_keys {
            true => feed.extend(self.sticky.release(code)),
            false => feed.push(up(code)),
        }
        feed
    }

    /// A button or the wheel was used while modifiers were down.
    pub fn used(&mut self) {
        self.sticky.used();
    }

    /// A click or a tap is done: it took the latched modifiers.
    pub fn clicked(&mut self) -> Vec<Feed> {
        self.sticky.spend()
    }

    /// The settings changed: what a filter that is off now was holding is let go.
    pub fn switched(&mut self, access: &Access) -> Vec<Feed> {
        if !access.slow_keys {
            self.ignored.extend(std::mem::take(&mut self.pending).into_keys());
        }
        if !access.bounce_keys {
            self.released.clear();
        }
        if access.sticky_keys { Vec::new() } else { self.sticky.let_go() }
    }

    /// The screen locks, or another console takes the keyboard: nothing begun carries on.
    pub fn reset(&mut self) -> Vec<Feed> {
        self.ignored.extend(std::mem::take(&mut self.pending).into_keys());
        self.ordinary.clear();
        self.sticky.let_go()
    }
}

/// What a number pad key asks for with mouse keys.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mouse {
    Move(f64, f64),
    Click,
    /// Chooses the button the next click or press uses.
    Choose(Button),
    Press,
    Release,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Button {
    #[default]
    Left,
    Middle,
    Right,
}

/// What a number pad key does with mouse keys, or nothing. Both the digits (Num Lock on) and the arrows (off) count.
pub fn mouse_key(keysym: u32) -> Option<Mouse> {
    let (dx, dy) = match keysym {
        xkb::KEY_KP_4 | xkb::KEY_KP_Left => (-1.0, 0.0),
        xkb::KEY_KP_6 | xkb::KEY_KP_Right => (1.0, 0.0),
        xkb::KEY_KP_8 | xkb::KEY_KP_Up => (0.0, -1.0),
        xkb::KEY_KP_2 | xkb::KEY_KP_Down => (0.0, 1.0),
        xkb::KEY_KP_7 | xkb::KEY_KP_Home => (-1.0, -1.0),
        xkb::KEY_KP_9 | xkb::KEY_KP_Page_Up => (1.0, -1.0),
        xkb::KEY_KP_1 | xkb::KEY_KP_End => (-1.0, 1.0),
        xkb::KEY_KP_3 | xkb::KEY_KP_Page_Down => (1.0, 1.0),
        xkb::KEY_KP_5 | xkb::KEY_KP_Begin => return Some(Mouse::Click),
        xkb::KEY_KP_Divide => return Some(Mouse::Choose(Button::Left)),
        xkb::KEY_KP_Multiply => return Some(Mouse::Choose(Button::Middle)),
        xkb::KEY_KP_Subtract => return Some(Mouse::Choose(Button::Right)),
        xkb::KEY_KP_0 | xkb::KEY_KP_Insert => return Some(Mouse::Press),
        xkb::KEY_KP_Decimal | xkb::KEY_KP_Separator | xkb::KEY_KP_Delete => return Some(Mouse::Release),
        _ => return None,
    };
    Some(Mouse::Move(dx, dy))
}

/// The pixels a mouse key moves for a key held `held_ms`: the base step, faster the longer the key is held.
pub fn mouse_step(base: f64, held_ms: u64) -> f64 {
    let steps = (held_ms / MOUSE_ACCEL_MS) as f64;
    let factor = (1.0 + steps * MOUSE_ACCEL_STEP).min(MOUSE_ACCEL_MAX);
    base * factor
}

/// What the pointer is to do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pointer {
    Move(f64, f64),
    Down(Button),
    Up(Button),
}

/// Mouse keys: the button chosen, one held down, and the direction keys held.
#[derive(Debug, Default)]
pub struct MouseKeys {
    chosen: Button,
    held: Option<Button>,
    moving: BTreeMap<u32, (f64, f64)>,
    since: u64,
}

impl MouseKeys {
    /// A number pad key counted.
    pub fn press(&mut self, code: u32, key: Mouse, speed: f64, now: u64) -> Vec<Pointer> {
        match key {
            Mouse::Move(x, y) => {
                if self.moving.is_empty() {
                    self.since = now;
                }
                self.moving.insert(code, (x, y));
                vec![Pointer::Move(x * speed, y * speed)]
            }
            // a click while a button is held ends the drag
            Mouse::Click => match self.held.take() {
                Some(b) => vec![Pointer::Up(b)],
                None => vec![Pointer::Down(self.chosen), Pointer::Up(self.chosen)],
            },
            Mouse::Choose(b) => {
                self.chosen = b;
                Vec::new()
            }
            Mouse::Press if self.held.is_none() => {
                self.held = Some(self.chosen);
                vec![Pointer::Down(self.chosen)]
            }
            Mouse::Press => Vec::new(),
            Mouse::Release => self.held.take().map(Pointer::Up).into_iter().collect(),
        }
    }

    pub fn release(&mut self, code: u32) {
        self.moving.remove(&code);
    }

    /// Drops the direction keys that the keyboard no longer has down.
    pub fn keep(&mut self, down: impl Fn(u32) -> bool) {
        self.moving.retain(|code, _| down(*code));
    }

    pub fn is_moving(&self) -> bool {
        !self.moving.is_empty()
    }

    /// The next movement of the held keys, once they have been held past the first step's delay.
    pub fn tick(&self, speed: f64, now: u64) -> Option<(f64, f64)> {
        let held = now.saturating_sub(self.since);
        if held < MOUSE_DELAY_MS {
            return None;
        }
        let (x, y) = self.moving.values().fold((0.0, 0.0), |(a, b), (x, y)| (a + x, b + y));
        let step = mouse_step(speed, held - MOUSE_DELAY_MS);
        (x != 0.0 || y != 0.0).then_some((f64::clamp(x, -1.0, 1.0) * step, f64::clamp(y, -1.0, 1.0) * step))
    }

    /// Stops moving and lets the held button go.
    pub fn let_go(&mut self) -> Vec<Pointer> {
        self.moving.clear();
        self.held.take().map(Pointer::Up).into_iter().collect()
    }
}

/// A setting that is on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    StickyKeys,
    SlowKeys,
    BounceKeys,
    MouseKeys,
    LocatePointer,
    ShakePointer,
}

/// The switches by the words the control socket takes, which the state file uses too.
const SWITCHES: [(&str, Switch); 6] = [
    ("sticky-keys", Switch::StickyKeys),
    ("slow-keys", Switch::SlowKeys),
    ("bounce-keys", Switch::BounceKeys),
    ("mouse-keys", Switch::MouseKeys),
    ("locate-pointer", Switch::LocatePointer),
    ("shake-pointer", Switch::ShakePointer),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zoom {
    In,
    Out,
    Off,
}

/// What a request over the control socket changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// None toggles.
    Switch(Switch, Option<bool>),
    /// None: the next filter.
    Colour(Option<Filter>),
    Magnifier(Zoom),
}

impl Change {
    /// `sticky-keys on|off|toggle` (and the other switches), `magnifier in|out|off`, `colour-filter NAME|next`.
    pub fn parse(line: &str) -> Option<Self> {
        let mut words = line.split_whitespace();
        let (what, how) = (words.next()?, words.next()?);
        if words.next().is_some() {
            return None;
        }
        match what {
            "magnifier" => Some(Self::Magnifier(match how {
                "in" => Zoom::In,
                "out" => Zoom::Out,
                "off" => Zoom::Off,
                _ => return None,
            })),
            "colour-filter" if how == "next" => Some(Self::Colour(None)),
            "colour-filter" => Filter::named(how).map(|f| Self::Colour(Some(f))),
            _ => {
                let switch = SWITCHES.iter().find(|(name, _)| *name == what)?.1;
                let on = match how {
                    "on" => Some(true),
                    "off" => Some(false),
                    "toggle" => None,
                    _ => return None,
                };
                Some(Self::Switch(switch, on))
            }
        }
    }
}

/// The settings under `[accessibility]`. All off unless the file turns them on.
#[derive(Debug, Clone, PartialEq)]
pub struct Access {
    pub sticky_keys: bool,
    pub slow_keys: bool,
    pub slow_delay: u64,
    pub bounce_keys: bool,
    pub bounce_delay: u64,
    pub mouse_keys: bool,
    pub mouse_speed: f64,
    /// The magnifier's steps and jumps glide; off, they happen at once.
    pub magnifier_smooth: bool,
    /// Ctrl pressed and let go alone rings the pointer.
    pub locate_pointer: bool,
    /// A shaken pointer grows.
    pub shake_pointer: bool,
    /// The colour filter of the whole screen at the start (Super+Alt+c goes through them).
    pub colour_filter: Filter,
}

impl Default for Access {
    fn default() -> Self {
        Self {
            sticky_keys: false,
            slow_keys: false,
            slow_delay: 300,
            bounce_keys: false,
            bounce_delay: 500,
            mouse_keys: false,
            mouse_speed: 6.0,
            magnifier_smooth: true,
            locate_pointer: false,
            shake_pointer: false,
            colour_filter: Filter::Off,
        }
    }
}

impl Access {
    /// Reads the table; values of the wrong kind are left out and named in the list returned.
    pub fn read(table: &BTreeMap<String, toml::Value>) -> (Self, Vec<String>) {
        let mut out = Self::default();
        let mut wrong = Vec::new();
        let short = |key: &str| key.chars().filter(|c| !c.is_control()).take(40).collect::<String>();
        for (key, value) in table {
            let good = match key.as_str() {
                "sticky_keys" => value.as_bool().map(|v| out.sticky_keys = v),
                "slow_keys" => value.as_bool().map(|v| out.slow_keys = v),
                "bounce_keys" => value.as_bool().map(|v| out.bounce_keys = v),
                "mouse_keys" => value.as_bool().map(|v| out.mouse_keys = v),
                "slow_delay_ms" => value.as_integer().map(|v| out.slow_delay = v.clamp(DELAY_MIN as i64, DELAY_MAX as i64) as u64),
                "bounce_delay_ms" => value.as_integer().map(|v| out.bounce_delay = v.clamp(DELAY_MIN as i64, DELAY_MAX as i64) as u64),
                "magnifier_smooth" => value.as_bool().map(|v| out.magnifier_smooth = v),
                "locate_pointer" => value.as_bool().map(|v| out.locate_pointer = v),
                "shake_pointer" => value.as_bool().map(|v| out.shake_pointer = v),
                "colour_filter" => value.as_str().and_then(Filter::named).map(|f| out.colour_filter = f),
                "mouse_speed" => value
                    .as_float()
                    .or_else(|| value.as_integer().map(|v| v as f64))
                    .filter(|v| v.is_finite())
                    .map(|v| out.mouse_speed = v.clamp(MOUSE_SPEED_MIN, MOUSE_SPEED_MAX)),
                _ => None,
            };
            if good.is_none() {
                wrong.push(format!("[accessibility] {}: not a valid value", short(key)));
            }
        }
        (out, wrong)
    }

    /// The file was read again: what it says something new about follows it, the rest keeps what was chosen since. The
    /// colour filter is followed apart (`settings.rs`), as its choice is kept elsewhere.
    pub fn follow(&mut self, before: &Self, now: &Self) {
        macro_rules! follow {
            ($($field:ident),*) => {$(
                if before.$field != now.$field {
                    self.$field = now.$field;
                }
            )*};
        }
        follow!(sticky_keys, slow_keys, slow_delay, bounce_keys, bounce_delay, mouse_keys, mouse_speed, magnifier_smooth, locate_pointer, shake_pointer);
    }

    fn switch(&mut self, which: Switch) -> &mut bool {
        match which {
            Switch::StickyKeys => &mut self.sticky_keys,
            Switch::SlowKeys => &mut self.slow_keys,
            Switch::BounceKeys => &mut self.bounce_keys,
            Switch::MouseKeys => &mut self.mouse_keys,
            Switch::LocatePointer => &mut self.locate_pointer,
            Switch::ShakePointer => &mut self.shake_pointer,
        }
    }

    /// Turns a switch on or off; None turns it over.
    pub fn turn(&mut self, which: Switch, on: Option<bool>) {
        let value = self.switch(which);
        *value = on.unwrap_or(!*value);
    }

    /// The state file that quick settings can read: a line for each switch, the magnifier's step and the filter.
    pub fn state_text(&self, magnifier: u8, filter: Filter, animations: bool) -> String {
        let mut copy = self.clone();
        let mut text: String = SWITCHES.iter().map(|(name, which)| format!("{name} {}\n", if *copy.switch(*which) { "on" } else { "off" })).collect();
        text.push_str(&format!("magnifier {magnifier}\ncolour-filter {}\nanimations {}\n", filter.name(), if animations { "on" } else { "off" }));
        text
    }

    /// The slow keys filter, when it is on.
    pub fn slow(&self) -> Option<SlowKeys> {
        self.slow_keys.then_some(SlowKeys { delay: self.slow_delay })
    }

    /// The bounce keys filter, when it is on.
    pub fn bounce(&self) -> Option<BounceKeys> {
        self.bounce_keys.then_some(BounceKeys { delay: self.bounce_delay })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIFT: u32 = 50;
    const SHIFT_R: u32 = 62;
    const CTRL: u32 = 37;
    const A: u32 = 38;
    const B: u32 = 56;

    fn read(text: &str) -> (Access, Vec<String>) {
        Access::read(&toml::from_str(text).unwrap())
    }

    fn sticky() -> Access {
        Access { sticky_keys: true, ..Default::default() }
    }

    fn down(code: u32) -> Feed {
        Feed { code, down: true }
    }

    fn kind(code: u32) -> Kind {
        match code {
            SHIFT | SHIFT_R => Kind::Modifier(Modifier::Shift),
            CTRL => Kind::Modifier(Modifier::Ctrl),
            _ => Kind::Plain,
        }
    }

    fn press(g: &mut Gate, a: &Access, code: u32, now: u64) -> Vec<Feed> {
        g.press(a, code, kind(code), now).0
    }

    fn tap(g: &mut Gate, a: &Access, code: u32, now: u64) -> Vec<Feed> {
        let mut feed = press(g, a, code, now);
        feed.extend(g.release(a, code, now + 10));
        feed
    }

    #[test]
    fn everything_is_off_by_default() {
        let a = Access::default();
        assert!(!a.sticky_keys && !a.slow_keys && !a.bounce_keys && !a.mouse_keys && !a.locate_pointer && !a.shake_pointer);
        assert!(a.slow().is_none() && a.bounce().is_none());
    }

    #[test]
    fn with_everything_off_keys_pass_as_they_are() {
        let (a, mut g) = (Access::default(), Gate::default());
        assert_eq!(tap(&mut g, &a, SHIFT, 0), vec![down(SHIFT), up(SHIFT)]);
        assert_eq!(tap(&mut g, &a, A, 20), vec![down(A), up(A)]);
        assert_eq!(g.held(), [None; 4]);
    }

    #[test]
    fn a_tapped_modifier_stays_down_for_the_next_key() {
        let (a, mut g) = (sticky(), Gate::default());
        assert_eq!(tap(&mut g, &a, SHIFT, 0), vec![down(SHIFT)], "not let go");
        assert_eq!(g.held(), [Some(false), None, None, None]);
        assert_eq!(press(&mut g, &a, A, 100), vec![down(A), up(SHIFT)], "let go after the key, which was read with it");
        assert_eq!(g.release(&a, A, 120), vec![up(A)]);
        assert_eq!(g.held(), [None; 4]);
    }

    #[test]
    fn a_modifier_held_with_a_key_works_as_ever() {
        let (a, mut g) = (sticky(), Gate::default());
        assert_eq!(press(&mut g, &a, CTRL, 0), vec![down(CTRL)]);
        assert_eq!(press(&mut g, &a, A, 10), vec![down(A)]);
        assert_eq!(g.release(&a, A, 20), vec![up(A)]);
        assert_eq!(g.release(&a, CTRL, 30), vec![up(CTRL)]);
        assert_eq!(g.held(), [None; 4]);
    }

    #[test]
    fn a_second_tap_locks_however_late_and_a_third_lets_go() {
        let (a, mut g) = (sticky(), Gate::default());
        tap(&mut g, &a, SHIFT, 0);
        assert_eq!(tap(&mut g, &a, SHIFT, 60_000), vec![], "already down");
        assert_eq!(g.held()[0], Some(true));
        assert_eq!(press(&mut g, &a, A, 60_100), vec![down(A)]);
        assert_eq!(g.release(&a, A, 60_110), vec![up(A)]);
        assert_eq!(press(&mut g, &a, B, 60_200), vec![down(B)]);
        g.release(&a, B, 60_210);
        assert_eq!(g.held()[0], Some(true), "locked keys stay");
        assert_eq!(tap(&mut g, &a, SHIFT, 70_000), vec![up(SHIFT)]);
        assert_eq!(g.held(), [None; 4]);
    }

    #[test]
    fn the_other_side_of_a_modifier_counts_as_the_same_one() {
        let (a, mut g) = (sticky(), Gate::default());
        tap(&mut g, &a, SHIFT, 0);
        assert_eq!(tap(&mut g, &a, SHIFT_R, 100), vec![], "locks");
        assert_eq!(tap(&mut g, &a, SHIFT_R, 200), vec![up(SHIFT)], "the key that was told of is let go");
    }

    #[test]
    fn two_modifiers_together_switch_sticky_off_for_that_press() {
        let (a, mut g) = (sticky(), Gate::default());
        assert_eq!(press(&mut g, &a, SHIFT, 0), vec![down(SHIFT)]);
        assert_eq!(press(&mut g, &a, CTRL, 10), vec![down(CTRL)]);
        assert_eq!(g.release(&a, CTRL, 20), vec![up(CTRL)]);
        assert_eq!(g.release(&a, SHIFT, 30), vec![up(SHIFT)]);
        assert_eq!(g.held(), [None; 4], "no latch from the chord");
        // the next single press works again
        tap(&mut g, &a, SHIFT, 100);
        assert_eq!(g.held()[0], Some(false));
    }

    #[test]
    fn a_modifier_pressed_while_a_key_is_down_is_no_tap() {
        let (a, mut g) = (sticky(), Gate::default());
        press(&mut g, &a, A, 0);
        press(&mut g, &a, SHIFT, 5);
        g.release(&a, A, 10);
        assert_eq!(g.release(&a, SHIFT, 20), vec![up(SHIFT)]);
        assert_eq!(g.held(), [None; 4]);
    }

    #[test]
    fn a_click_takes_the_latched_modifiers_and_marks_held_ones_used() {
        let (a, mut g) = (sticky(), Gate::default());
        tap(&mut g, &a, CTRL, 0);
        assert_eq!(g.clicked(), vec![up(CTRL)]);
        press(&mut g, &a, SHIFT, 50);
        g.used();
        assert_eq!(g.release(&a, SHIFT, 60), vec![up(SHIFT)], "Shift+click latches nothing");
    }

    #[test]
    fn number_pad_movement_leaves_the_modifiers_for_the_click() {
        let (a, mut g) = (sticky(), Gate::default());
        tap(&mut g, &a, CTRL, 0);
        assert_eq!(g.press(&a, 85, Kind::Other, 20).0, vec![down(85)]);
        assert_eq!(g.held()[1], Some(false));
    }

    #[test]
    fn a_reset_or_the_switch_off_lets_go_what_no_finger_holds() {
        let (mut a, mut g) = (sticky(), Gate::default());
        tap(&mut g, &a, CTRL, 0);
        press(&mut g, &a, SHIFT, 20);
        assert_eq!(g.reset(), vec![up(CTRL)], "Shift is under a finger");
        assert_eq!(g.release(&a, SHIFT, 30), vec![up(SHIFT)]);
        tap(&mut g, &a, CTRL, 40);
        a.sticky_keys = false;
        assert_eq!(g.switched(&a), vec![up(CTRL)]);
        assert_eq!(g.held(), [None; 4]);
    }

    #[test]
    fn a_key_down_from_before_sticky_keys_was_on_is_let_go() {
        let (a, mut g) = (sticky(), Gate::default());
        assert_eq!(g.release(&a, SHIFT, 10), vec![up(SHIFT)]);
    }

    #[test]
    fn slow_keys_count_only_after_the_delay() {
        let a = Access { slow_keys: true, slow_delay: 300, ..Default::default() };
        let mut g = Gate::default();
        assert_eq!(g.press(&a, A, Kind::Plain, 0), (vec![], Some(300)));
        assert_eq!(g.due(&a, 299), vec![]);
        assert_eq!(g.release(&a, A, 299), vec![], "let go too soon: neither press nor release");
        assert_eq!(g.due(&a, 500), vec![]);
        g.press(&a, A, Kind::Plain, 1000);
        assert_eq!(g.due(&a, 1300), vec![down(A)]);
        assert_eq!(g.release(&a, A, 1400), vec![up(A)]);
        // the timer is late: the key still counts
        g.press(&a, B, Kind::Plain, 2000);
        assert_eq!(g.release(&a, B, 2350), vec![down(B), up(B)]);
    }

    #[test]
    fn slow_keys_keep_the_order_of_a_modifier_and_its_key() {
        let a = Access { slow_keys: true, slow_delay: 100, ..Default::default() };
        let mut g = Gate::default();
        g.press(&a, A, Kind::Plain, 0);
        g.press(&a, CTRL, kind(CTRL), 0);
        assert_eq!(g.due(&a, 100), vec![down(CTRL), down(A)]);
    }

    #[test]
    fn a_lock_drops_the_keys_still_waiting_and_their_releases() {
        let a = Access { slow_keys: true, ..Default::default() };
        let mut g = Gate::default();
        g.press(&a, A, Kind::Plain, 0);
        assert_eq!(g.reset(), vec![]);
        assert_eq!(g.due(&a, 5000), vec![]);
        assert_eq!(g.release(&a, A, 5000), vec![]);
    }

    #[test]
    fn bounce_keys_ignore_a_quick_repeat_and_its_release() {
        let a = Access { bounce_keys: true, bounce_delay: 500, ..Default::default() };
        let mut g = Gate::default();
        assert_eq!(tap(&mut g, &a, A, 0), vec![down(A), up(A)]);
        assert_eq!(tap(&mut g, &a, A, 200), vec![]);
        assert_eq!(tap(&mut g, &a, B, 210), vec![down(B), up(B)], "another key is not held back");
        assert_eq!(tap(&mut g, &a, A, 600), vec![down(A), up(A)]);
    }

    #[test]
    fn modifier_keysyms_map_left_and_right() {
        assert_eq!(Modifier::of(xkb::KEY_Shift_R), Some(Modifier::Shift));
        assert_eq!(Modifier::of(xkb::KEY_Super_L), Some(Modifier::Logo));
        assert_eq!(Modifier::of(xkb::KEY_a), None);
        assert_eq!(Kind::of(xkb::KEY_KP_Left, true), Kind::Other);
        assert_eq!(Kind::of(xkb::KEY_KP_Left, false), Kind::Plain);
        assert_eq!(Kind::of(xkb::KEY_Control_L, true), Kind::Modifier(Modifier::Ctrl));
        assert_eq!(Kind::of(xkb::KEY_ISO_Level3_Shift, false), Kind::Other, "AltGr takes no latched Shift");
        assert_eq!(Kind::of(xkb::KEY_Caps_Lock, false), Kind::Other);
    }

    #[test]
    fn the_notice_names_modifiers_and_nothing_else() {
        assert_eq!(held_words([None; 4]), "none");
        assert_eq!(held_words([Some(false), None, Some(true), Some(false)]), "shift alt-locked super");
    }

    #[test]
    fn number_pad_moves_and_clicks() {
        assert_eq!(mouse_key(xkb::KEY_KP_6), Some(Mouse::Move(1.0, 0.0)));
        assert_eq!(mouse_key(xkb::KEY_KP_7), Some(Mouse::Move(-1.0, -1.0)));
        assert_eq!(mouse_key(xkb::KEY_KP_5), Some(Mouse::Click));
        assert_eq!(mouse_key(xkb::KEY_KP_Subtract), Some(Mouse::Choose(Button::Right)));
        assert_eq!(mouse_key(xkb::KEY_KP_0), Some(Mouse::Press), "with Num Lock on");
        assert_eq!(mouse_key(xkb::KEY_KP_Insert), Some(Mouse::Press));
        assert_eq!(mouse_key(xkb::KEY_KP_Decimal), Some(Mouse::Release));
        assert_eq!(mouse_key(xkb::KEY_a), None);
    }

    #[test]
    fn mouse_keys_use_the_chosen_button_and_hold_one_for_a_drag() {
        let mut m = MouseKeys::default();
        assert_eq!(m.press(1, Mouse::Click, 6.0, 0), vec![Pointer::Down(Button::Left), Pointer::Up(Button::Left)]);
        assert_eq!(m.press(2, Mouse::Choose(Button::Right), 6.0, 0), vec![]);
        assert_eq!(m.press(3, Mouse::Press, 6.0, 0), vec![Pointer::Down(Button::Right)]);
        assert_eq!(m.press(3, Mouse::Press, 6.0, 0), vec![], "held already");
        assert_eq!(m.press(1, Mouse::Click, 6.0, 0), vec![Pointer::Up(Button::Right)], "a click ends the drag");
        assert_eq!(m.press(4, Mouse::Release, 6.0, 0), vec![], "nothing held");
        m.press(3, Mouse::Press, 6.0, 0);
        assert_eq!(m.let_go(), vec![Pointer::Up(Button::Right)]);
        assert_eq!(m.let_go(), vec![]);
    }

    #[test]
    fn a_held_direction_key_waits_then_moves_faster() {
        let mut m = MouseKeys::default();
        assert_eq!(m.press(1, Mouse::Move(1.0, 0.0), 6.0, 1000), vec![Pointer::Move(6.0, 0.0)]);
        assert_eq!(m.tick(6.0, 1100), None, "the delay before it repeats");
        assert_eq!(m.tick(6.0, 1150), Some((6.0, 0.0)));
        assert!(m.tick(6.0, 1600).unwrap().0 > 6.0);
        m.press(2, Mouse::Move(0.0, 1.0), 6.0, 1600);
        let (x, y) = m.tick(6.0, 1600).unwrap();
        assert!(x > 0.0 && y > 0.0, "two keys: both ways");
        m.keep(|code| code == 2);
        assert_eq!(m.tick(6.0, 1600).unwrap().0, 0.0);
        m.release(2);
        assert!(!m.is_moving());
        assert_eq!(m.tick(6.0, 2000), None);
    }

    #[test]
    fn mouse_keys_speed_up_while_held_and_stop_at_the_cap() {
        assert_eq!(mouse_step(4.0, 0), 4.0);
        assert!(mouse_step(4.0, 300) > mouse_step(4.0, 0));
        assert_eq!(mouse_step(4.0, 100_000), 4.0 * MOUSE_ACCEL_MAX);
    }

    #[test]
    fn the_socket_words_are_read() {
        assert_eq!(Change::parse("sticky-keys on\n"), Some(Change::Switch(Switch::StickyKeys, Some(true))));
        assert_eq!(Change::parse("mouse-keys toggle"), Some(Change::Switch(Switch::MouseKeys, None)));
        assert_eq!(Change::parse("shake-pointer off"), Some(Change::Switch(Switch::ShakePointer, Some(false))));
        assert_eq!(Change::parse("magnifier in"), Some(Change::Magnifier(Zoom::In)));
        assert_eq!(Change::parse("colour-filter next"), Some(Change::Colour(None)));
        assert_eq!(Change::parse("colour-filter grey"), Some(Change::Colour(Some(Filter::Grey))));
        for wrong in ["sticky-keys", "sticky-keys yes", "sticky-keys on now", "magnifier 3", "colour-filter sepia", "night-light on"] {
            assert_eq!(Change::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_switch_chosen_by_hand_stays_until_the_file_says_something_new() {
        let file = Access::default();
        let mut now = file.clone();
        now.turn(Switch::StickyKeys, None);
        now.follow(&file, &file);
        assert!(now.sticky_keys, "the file said nothing new");
        let (new, _) = read("slow_keys = true");
        now.follow(&file, &new);
        assert!(now.sticky_keys && now.slow_keys);
        let (off, _) = read("sticky_keys = false");
        now.follow(&Access { sticky_keys: true, ..new.clone() }, &off);
        assert!(!now.sticky_keys && !now.slow_keys);
    }

    #[test]
    fn a_key_let_go_at_the_lock_screen_is_told_after_the_unlock() {
        let (none, ctrl): (Held, Held) = ([None; 4], [None, Some(true), None, None]);
        assert_eq!(to_tell(ctrl, none, false), Some(ctrl));
        assert_eq!(to_tell(ctrl, ctrl, false), None, "no change");
        assert_eq!(to_tell(none, ctrl, true), None, "nothing is said while locked");
        assert_eq!(to_tell(none, ctrl, false), Some(none), "after the unlock the card is taken away");
    }

    #[test]
    fn the_state_file_lists_every_switch() {
        let mut a = Access::default();
        a.turn(Switch::BounceKeys, Some(true));
        let text = a.state_text(3, Filter::Invert, false);
        assert!(text.contains("sticky-keys off\n") && text.contains("bounce-keys on\n"));
        assert!(text.ends_with("magnifier 3\ncolour-filter invert\nanimations off\n"));
    }

    #[test]
    fn file_values_are_read_clamped_and_bad_ones_named() {
        let (a, wrong) = read("sticky_keys = true\nslow_delay_ms = 5\nbounce_delay_ms = 900000\nmouse_speed = 3\nslow_keys = \"yes\"\nnonsense = 1");
        assert!(wrong.len() == 2, "{wrong:?}");
        assert!(a.sticky_keys);
        assert_eq!(a.slow_delay, DELAY_MIN);
        assert_eq!(a.bounce_delay, DELAY_MAX);
        assert_eq!(a.mouse_speed, 3.0);
        assert!(!a.slow_keys);
        assert_eq!(read("mouse_speed = nan").1.len(), 1);
    }
}
