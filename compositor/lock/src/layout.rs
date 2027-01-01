//! Where everything of the lock screen is, in pixels: drawing and touch both use it, so a press lands where the picture is.
//! Sizes are in units of `s` (the screen's size, as the picture has always used it).

use crate::osk::Page;

use crate::{
    keys::{self, Act},
    media::Control,
    power::{Choice, Menu, Power},
};

/// The most dots the password field shows.
pub const MOST_DOTS: usize = 28;

/// A rectangle in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Where the dots of the password go: the left edge of the first and the width of one. They are centred in the field. With
/// the eye offered they stay where they are, unless the row would reach it: then it is drawn closer, still centred, so
/// that no dot is ever under the eye.
pub fn dot_row(field: Rect, s: f32, count: usize, eye: Option<Rect>) -> (f32, f32) {
    let middle = field.x + field.w / 2.0;
    let mut step = (11.0 * s).min((field.w - 40.0 * s) / MOST_DOTS as f32);
    if let Some(eye) = eye {
        let room = (2.0 * (eye.x - 4.0 * s - middle)).max(0.0);
        step = step.min(room / count.max(1) as f32);
    }
    (middle - step * count as f32 / 2.0, step)
}

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

/// What a press can reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Key(Act),
    /// The password field: a finger here brings the keyboard.
    Field,
    /// The eye beside the typed password: held, it shows the characters (`reveal`).
    Reveal,
    KeyboardButton,
    PowerButton,
    /// The two people beside the power button: the sign-in screen, with this session left locked.
    SwitchUser,
    Choice(Choice),
    Cancel,
    Confirm,
    /// The keyboard layout's name: a press takes the next one.
    NextLayout,
    Media(Control),
}

/// What there is to show besides the fixed things.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extras {
    /// The on-screen keyboard has an AltGr key.
    pub altgr: bool,
    /// More than one keyboard layout.
    pub layouts: bool,
    pub message: bool,
    /// A player whose buttons are offered, and whether it has a title to say.
    pub media: bool,
    pub title: bool,
    /// The eye is offered: the setting is on and something is typed.
    pub reveal: bool,
    /// The computer has more than one person.
    pub switch: bool,
}

/// A line of text: centred on `middle`, its baseline at `baseline`, cut to `width`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub middle: f32,
    pub baseline: f32,
    pub width: f32,
}

/// The keyboard's band keeps this far above the bottom buttons, in units.
const BAR: f32 = 72.0;
const BUTTON_H: f32 = 48.0;
const EDGE: f32 = 16.0;
const KEY_H: f32 = 50.0;
const KEY_GAP: f32 = 6.0;
const BAND_PAD: f32 = 8.0;
/// The block of clock, date, name, field and status lines.
const BLOCK: f32 = 430.0;
/// The notes line's baseline below the top of the block.
pub const NOTES: f32 = 450.0;
const MEDIA_W: f32 = BUTTON_H;
const MEDIA_GAP: f32 = 20.0;
/// The unit is made smaller while the keyboard is open on a screen shorter than this many of them, so that the lines
/// under the field stay above the keys.
const WITH_KEYS: f32 = 800.0;

/// The unit a picture of `width` by `height` pixels at `scale` is drawn in.
pub fn unit(width: f32, height: f32, scale: f32) -> f32 {
    scale.min(height / 480.0).min(width / 420.0).max(0.2)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub s: f32,
    pub middle: f32,
    /// Where the block starts (clock at 100 units below it).
    pub top: f32,
    pub field: Rect,
    /// The keyboard's band, when it is open.
    pub band: Option<Rect>,
    pub keys: Vec<(Act, Rect)>,
    pub keyboard_button: Rect,
    pub power_button: Option<Rect>,
    pub switch_button: Option<Rect>,
    /// The panel of the power menu, when it is open or asks.
    pub panel: Option<Rect>,
    pub buttons: Vec<(Target, Rect)>,
    /// The layout button in the top-right corner, when there is more than one layout.
    pub layout_button: Option<Rect>,
    /// Where the corner's line (network, battery) ends on the right, and its baseline.
    pub corner: (f32, f32),
    pub message: Option<Place>,
    pub media: Vec<(Control, Rect)>,
    pub title: Option<Place>,
    /// The eye beside the password, inside the field at its right, when it is offered.
    pub eye: Option<Rect>,
}

impl Layout {
    pub fn new(width: f32, height: f32, scale: f32, keyboard: Option<Page>, power: &Power, extras: Extras) -> Self {
        let mut s = unit(width, height, scale);
        if keyboard.is_some() {
            s = s.min(height / WITH_KEYS).max(0.2);
        }
        let middle = width / 2.0;
        let band_height = keyboard.map(|page| band_height(s, &keys::grid(page, extras.altgr)));
        // with the keyboard closed the block stays where it always was; open, it moves up above the keys
        let reserved = band_height.map_or(0.0, |h| BAR * s + h + 8.0 * s);
        let top = ((height - reserved - BLOCK * s) / 2.0).max(8.0 * s);
        let field = Rect { x: middle - 170.0 * s, y: top + 290.0 * s, w: 340.0 * s, h: 52.0 * s };
        // at least 44 points square (`scale` is points to pixels), as tall as the field when that is taller
        let eye = extras.reveal.then(|| {
            let side = (44.0 * scale).max(field.h);
            Rect { x: field.x + field.w - side - 4.0 * s, y: field.y + (field.h - side) / 2.0, w: side, h: side }
        });

        let bottom = height - (EDGE + BUTTON_H) * s;
        let keyboard_button = Rect { x: EDGE * s, y: bottom, w: BUTTON_H * s, h: BUTTON_H * s };
        let power_button = power.enabled.then(|| Rect { x: width - (EDGE + BUTTON_H) * s, y: bottom, w: BUTTON_H * s, h: BUTTON_H * s });
        // left of the power button, or in its place
        let switch_button = extras.switch.then(|| {
            let right = power_button.map_or(width - EDGE * s, |p| p.x - 12.0 * s);
            Rect { x: right - BUTTON_H * s, y: bottom, w: BUTTON_H * s, h: BUTTON_H * s }
        });

        let layout_button = extras.layouts.then(|| Rect { x: width - (EDGE + 200.0) * s, y: EDGE * s, w: 200.0 * s, h: 36.0 * s });
        let corner = (layout_button.map_or(width - EDGE * s, |r| r.x - 12.0 * s), (EDGE + 24.0) * s);
        // above the clock; where there is no room for that, in the top-left corner
        let message = extras.message.then(|| match top - 24.0 * s {
            baseline if baseline >= 56.0 * s => Place { middle, baseline, width: width - 32.0 * s },
            _ => Place { middle: width * 0.22, baseline: corner.1, width: width * 0.4 },
        });

        let mut out = Self {
            s,
            middle,
            top,
            field,
            band: None,
            keys: Vec::new(),
            keyboard_button,
            power_button,
            switch_button,
            panel: None,
            buttons: Vec::new(),
            layout_button,
            corner,
            message,
            media: Vec::new(),
            title: None,
            eye,
        };
        if extras.media {
            out.media_row(width, bottom, keyboard.is_some(), extras.title);
        }
        if let Some(page) = keyboard {
            out.keyboard_band(width, height, page, extras.altgr);
        }
        if let (Some(button), Menu::Open | Menu::Asks(_)) = (power_button, power.menu) {
            out.power_panel(button, power.menu);
        }
        out
    }

    fn keyboard_band(&mut self, width: f32, height: f32, page: Page, altgr: bool) {
        let s = self.s;
        let grid = keys::grid(page, altgr);
        let h = band_height(s, &grid);
        let bottom = height - BAR * s;
        let band = Rect { x: 12.0 * s, y: bottom - h - 8.0 * s, w: width - 24.0 * s, h };
        let unit = band.w / grid.columns.max(1) as f32;
        let gap = KEY_GAP * s;
        for key in &grid.keys {
            let rect = Rect {
                x: band.x + key.start as f32 * unit + gap / 2.0,
                y: band.y + BAND_PAD * s + key.row as f32 * (KEY_H * s + gap),
                w: key.len as f32 * unit - gap,
                h: KEY_H * s,
            };
            self.keys.push((key.act, rect));
        }
        self.band = Some(band);
    }

    /// The player's buttons between the two bottom buttons; on a narrow screen just above them (and not at all while the
    /// keyboard is there). The title goes above them where that line is free.
    fn media_row(&mut self, width: f32, bottom: f32, keyboard: bool, title: bool) {
        let s = self.s;
        let total = (3.0 * MEDIA_W + 2.0 * MEDIA_GAP) * s;
        let left = self.middle - total / 2.0;
        let between = left >= self.keyboard_button.x + self.keyboard_button.w + MEDIA_GAP * s
            && self.switch_button.or(self.power_button).is_none_or(|p| left + total + MEDIA_GAP * s <= p.x);
        let raised = bottom - (BUTTON_H + MEDIA_GAP) * s;
        let y = match between {
            true => bottom,
            // only where that does not put them on the field or the lines under it
            false if !keyboard && raised >= self.top + (NOTES + 8.0) * s => raised,
            false => return,
        };
        for (i, control) in [Control::Previous, Control::PlayPause, Control::Next].into_iter().enumerate() {
            let x = left + i as f32 * (MEDIA_W + MEDIA_GAP) * s;
            self.media.push((control, Rect { x, y, w: MEDIA_W * s, h: BUTTON_H * s }));
        }
        let baseline = y - 10.0 * s;
        if title && !keyboard && baseline >= self.top + (NOTES + 24.0) * s {
            self.title = Some(Place { middle: self.middle, baseline, width: (500.0 * s).min(width - 32.0 * s) });
        }
    }

    fn power_panel(&mut self, button: Rect, menu: Menu) {
        let s = self.s;
        let right = button.x + button.w;
        match menu {
            Menu::Open => {
                let (w, h) = (200.0 * s, (3.0 * 48.0 + 2.0 * 8.0 + 16.0) * s);
                let panel = Rect { x: right - w, y: button.y - 8.0 * s - h, w, h };
                for (i, choice) in [Choice::Sleep, Choice::Restart, Choice::Shutdown].into_iter().enumerate() {
                    let y = panel.y + (8.0 + i as f32 * 56.0) * s;
                    self.buttons.push((Target::Choice(choice), Rect { x: panel.x + 8.0 * s, y, w: w - 16.0 * s, h: 48.0 * s }));
                }
                self.panel = Some(panel);
            }
            Menu::Asks(_) => {
                // wide, with the confirming button well to the left of where the choices were: a second tap on "Shut down"
                // lands on nothing that confirms it
                let (w, h) = (400.0 * s, 132.0 * s);
                let panel = Rect { x: right - w, y: button.y - 8.0 * s - h, w, h };
                let y = panel.y + panel.h - 16.0 * s - 48.0 * s;
                self.buttons.push((Target::Cancel, Rect { x: panel.x + w - 16.0 * s - 130.0 * s, y, w: 130.0 * s, h: 48.0 * s }));
                self.buttons.push((Target::Confirm, Rect { x: panel.x + 16.0 * s, y, w: 130.0 * s, h: 48.0 * s }));
                self.panel = Some(panel);
            }
            Menu::Closed => {}
        }
    }

    /// What is under a point in pixels, the panels first.
    pub fn target_at(&self, x: f32, y: f32) -> Option<Target> {
        if let Some((target, _)) = self.buttons.iter().find(|(_, r)| r.contains(x, y)) {
            return Some(*target);
        }
        // nothing that the panel hides is reached through it
        if self.panel.is_some_and(|r| r.contains(x, y)) {
            return None;
        }
        if let Some((act, _)) = self.keys.iter().find(|(_, r)| r.contains(x, y)) {
            return Some(Target::Key(*act));
        }
        if self.eye.is_some_and(|r| r.contains(x, y)) {
            return Some(Target::Reveal);
        }
        if self.field.contains(x, y) {
            return Some(Target::Field);
        }
        if self.keyboard_button.contains(x, y) {
            return Some(Target::KeyboardButton);
        }
        if self.power_button.is_some_and(|r| r.contains(x, y)) {
            return Some(Target::PowerButton);
        }
        if self.switch_button.is_some_and(|r| r.contains(x, y)) {
            return Some(Target::SwitchUser);
        }
        if self.layout_button.is_some_and(|r| r.contains(x, y)) {
            return Some(Target::NextLayout);
        }
        self.media.iter().find(|(_, r)| r.contains(x, y)).map(|(control, _)| Target::Media(*control))
    }
}

fn band_height(s: f32, grid: &keys::Grid) -> f32 {
    let rows = grid.rows.max(1) as f32;
    (2.0 * BAND_PAD + rows * KEY_H + (rows - 1.0) * KEY_GAP) * s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn power(menu: Menu) -> Power {
        Power { enabled: true, menu }
    }

    #[test]
    fn the_keyboard_sits_above_the_buttons_and_moves_the_block_up() {
        let closed = Layout::new(1280.0, 800.0, 1.0, None, &power(Menu::Closed), Extras::default());
        let open = Layout::new(1280.0, 800.0, 1.0, Some(Page::Letters), &power(Menu::Closed), Extras::default());
        assert!(open.top < closed.top, "the block moves up for the keys");
        let band = open.band.expect("a band");
        assert!(band.y + band.h <= closed.keyboard_button.y, "the band is above the bottom buttons");
        assert!(open.keys.iter().all(|(_, r)| r.y >= band.y && r.y + r.h <= band.y + band.h + 0.5));
    }

    #[test]
    fn the_block_stays_where_it_was_with_the_keyboard_closed() {
        // the field is at the place test 21 looks for its dots (1280x800, scale 1)
        let closed = Layout::new(1280.0, 800.0, 1.0, None, &power(Menu::Closed), Extras::default());
        assert_eq!(closed.field.y, 475.0);
        assert_eq!(closed.top, 185.0);
    }

    #[test]
    fn a_touch_on_a_key_is_that_key() {
        let open = Layout::new(1280.0, 800.0, 1.0, Some(Page::Letters), &power(Menu::Closed), Extras::default());
        let (act, rect) = open.keys[0];
        let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        assert_eq!(open.target_at(x, y), Some(Target::Key(act)));
        assert_eq!(open.target_at(open.field.x + 1.0, open.field.y + 1.0), Some(Target::Field));
        let b = open.keyboard_button;
        assert_eq!(open.target_at(b.x + 2.0, b.y + 2.0), Some(Target::KeyboardButton));
        let p = open.power_button.expect("the power button");
        assert_eq!(open.target_at(p.x + 2.0, p.y + 2.0), Some(Target::PowerButton));
        assert_eq!(open.target_at(640.0, 20.0), None);
    }

    #[test]
    fn the_power_menu_is_above_its_button_and_hidden_when_off() {
        let open = Layout::new(1280.0, 800.0, 1.0, None, &power(Menu::Open), Extras::default());
        let p = open.power_button.expect("the button");
        let choice = open.target_at(p.x - 60.0, p.y - 40.0);
        assert!(matches!(choice, Some(Target::Choice(_))), "{choice:?}");
        let asks = Layout::new(1280.0, 800.0, 1.0, None, &power(Menu::Asks(Choice::Restart)), Extras::default());
        assert!(asks.target_at(asks.buttons[1].1.x + 2.0, asks.buttons[1].1.y + 2.0) == Some(Target::Confirm));
        let off = Layout::new(1280.0, 800.0, 1.0, None, &Power { enabled: false, menu: Menu::Closed }, Extras::default());
        assert!(off.power_button.is_none());
    }

    #[test]
    fn test_120_looks_for_the_question_where_the_open_menu_has_nothing() {
        // CONFIRM_BOX of the VM test: 140x56+875+660
        let seen = Rect { x: 875.0, y: 660.0, w: 140.0, h: 56.0 };
        let open = Layout::new(1280.0, 800.0, 1.0, Some(Page::Letters), &power(Menu::Open), Extras::default());
        assert!(open.buttons.iter().all(|(_, r)| !overlap(*r, seen)));
        let asks = Layout::new(1280.0, 800.0, 1.0, Some(Page::Letters), &power(Menu::Asks(Choice::Restart)), Extras::default());
        assert!(asks.buttons.iter().any(|(t, r)| *t == Target::Confirm && overlap(*r, seen)));
    }

    #[test]
    fn small_and_big_screens_keep_everything_on_the_picture() {
        for (w, h) in [(320.0, 200.0), (1280.0, 800.0), (3840.0, 2160.0)] {
            for keyboard in [None, Some(Page::Letters), Some(Page::Symbols)] {
                let l = Layout::new(w, h, 1.0, keyboard, &power(Menu::Open), Extras::default());
                let rects = l.keys.iter().map(|(_, r)| *r).chain(l.buttons.iter().map(|(_, r)| *r)).chain([l.field, l.keyboard_button]);
                for r in rects {
                    assert!(r.x >= -0.5 && r.y >= -0.5 && r.x + r.w <= w + 0.5 && r.y + r.h <= h + 0.5, "{w}x{h}: {r:?}");
                }
            }
        }
    }

    const EVERYTHING: Extras = Extras { altgr: true, layouts: true, message: true, media: true, title: true, reveal: true, switch: true };

    fn overlap(a: Rect, b: Rect) -> bool {
        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
    }

    #[test]
    fn a_second_tap_on_a_choice_never_confirms_it() {
        for (w, h) in [(420.0, 480.0), (1280.0, 800.0), (3840.0, 2160.0)] {
            let open = Layout::new(w, h, 1.0, None, &power(Menu::Open), EVERYTHING);
            for choice in [Choice::Restart, Choice::Shutdown] {
                let asks = Layout::new(w, h, 1.0, None, &power(Menu::Asks(choice)), EVERYTHING);
                let confirm = asks.buttons.iter().find(|(t, _)| *t == Target::Confirm).expect("a button").1;
                for (target, rect) in &open.buttons {
                    assert!(!overlap(*rect, confirm), "{w}x{h}: {target:?} lies under Confirm");
                }
            }
        }
    }

    #[test]
    fn nothing_is_reached_through_the_power_panel() {
        let menu = Layout::new(1280.0, 800.0, 1.0, Some(Page::Letters), &power(Menu::Asks(Choice::Restart)), EVERYTHING);
        let panel = menu.panel.expect("a panel");
        assert!(menu.keys.iter().any(|(_, r)| overlap(*r, panel)), "the panel covers keys");
        // every place of the panel is a button or nothing
        for i in 0..400 {
            for j in 0..132 {
                let target = menu.target_at(panel.x + i as f32, panel.y + j as f32);
                assert!(matches!(target, None | Some(Target::Cancel | Target::Confirm)), "{target:?}");
            }
        }
    }

    #[test]
    fn the_layout_button_and_the_players_buttons() {
        let plain = Layout::new(1280.0, 800.0, 1.0, None, &power(Menu::Closed), Extras::default());
        assert!(plain.layout_button.is_none() && plain.media.is_empty() && plain.message.is_none() && plain.title.is_none());
        let full = Layout::new(1280.0, 800.0, 1.0, None, &power(Menu::Closed), EVERYTHING);
        assert_eq!(full.field, plain.field, "the field does not move for the extras");
        let button = full.layout_button.expect("a button");
        assert_eq!(full.target_at(button.x + 2.0, button.y + 2.0), Some(Target::NextLayout));
        // test 21 looks at this corner pixel
        assert!(!button.contains(1276.0, 3.0));
        assert_eq!(full.media.len(), 3);
        for (control, rect) in &full.media {
            assert_eq!(full.target_at(rect.x + 2.0, rect.y + 2.0), Some(Target::Media(*control)));
        }
        assert!(full.title.is_some() && full.message.is_some_and(|m| m.baseline < full.top + 20.0));
    }

    #[test]
    fn the_players_buttons_cover_no_other_button_at_any_size() {
        for (w, h) in [(420.0, 480.0), (600.0, 900.0), (1024.0, 600.0), (1280.0, 800.0), (3840.0, 2160.0)] {
            for keyboard in [None, Some(Page::Letters)] {
                let l = Layout::new(w, h, 1.0, keyboard, &power(Menu::Closed), EVERYTHING);
                for (_, rect) in &l.media {
                    let others = [Some(l.keyboard_button), l.power_button, l.layout_button, Some(l.field)];
                    assert!(others.into_iter().flatten().all(|o| !overlap(o, *rect)), "{w}x{h}: {rect:?}");
                    assert!(l.keys.iter().all(|(_, k)| !overlap(*k, *rect)), "{w}x{h}: on a key");
                    assert!(rect.x >= 0.0 && rect.x + rect.w <= w && rect.y + rect.h <= h);
                }
            }
        }
    }

    #[test]
    fn the_lines_under_the_field_stay_above_the_keyboard_on_a_short_screen() {
        for (w, h) in [(1280.0, 720.0), (1366.0, 768.0), (1280.0, 800.0), (1920.0, 1080.0)] {
            let l = Layout::new(w, h, 1.0, Some(Page::Letters), &power(Menu::Closed), EVERYTHING);
            assert!(l.top + NOTES * l.s <= l.band.expect("a band").y, "{w}x{h}");
        }
    }

    #[test]
    fn the_eye_is_inside_the_field_at_least_44_points_and_only_when_offered() {
        let extras = Extras { reveal: true, ..Extras::default() };
        for k in [1.0_f32, 2.0] {
            let layout = Layout::new(800.0 * k, 600.0 * k, k, None, &power(Menu::Closed), extras);
            let eye = layout.eye.expect("offered");
            let field = layout.field;
            assert!(eye.w >= 44.0 * k && eye.h >= 44.0 * k, "{k}: {eye:?}");
            assert!(eye.x >= field.x && eye.x + eye.w <= field.x + field.w, "{k}: right of the field's left edge, inside it");
            assert!(eye.y + eye.h >= field.y && eye.y <= field.y + field.h, "{k}: level with the field");
            for other in [Some(layout.keyboard_button), layout.power_button, layout.layout_button].into_iter().flatten() {
                assert!(!overlap(eye, other), "{k}: the eye is over a button: {eye:?} {other:?}");
            }
            assert_eq!(layout.target_at(eye.x + eye.w / 2.0, eye.y + eye.h / 2.0), Some(Target::Reveal));
            assert_eq!(layout.target_at(field.x + 4.0 * k, field.y + field.h / 2.0), Some(Target::Field), "the rest of the field is still the field");
            let off = Layout::new(800.0 * k, 600.0 * k, k, None, &power(Menu::Closed), Extras::default());
            assert!(off.eye.is_none(), "not offered: no eye, and no target");
            assert_eq!(off.target_at(eye.x + eye.w / 2.0, eye.y + eye.h / 2.0), Some(Target::Field));
        }
    }

    #[test]
    fn the_dots_never_sit_under_the_eye_however_many_there_are() {
        for k in [1.0_f32, 2.0] {
            let layout = Layout::new(800.0 * k, 600.0 * k, k, None, &power(Menu::Closed), Extras { reveal: true, ..Extras::default() });
            let eye = layout.eye.expect("offered");
            for count in 0..=MOST_DOTS {
                let (from, step) = dot_row(layout.field, layout.s, count, Some(eye));
                let right = from + step * count as f32;
                assert!(right <= eye.x, "{k} dots {count}: the last dot ends at {right}, the eye starts at {}", eye.x);
                assert!(from >= layout.field.x, "{k} dots {count}: the first dot is in the field");
            }
        }
    }

    #[test]
    fn offering_the_eye_does_not_move_a_usual_password_s_dots() {
        let field = Layout::new(800.0, 600.0, 1.0, None, &power(Menu::Closed), Extras::default()).field;
        let layout = Layout::new(800.0, 600.0, 1.0, None, &power(Menu::Closed), Extras { reveal: true, ..Extras::default() });
        for count in 0..=18 {
            assert_eq!(dot_row(field, layout.s, count, layout.eye), dot_row(field, layout.s, count, None), "{count} dots");
        }
    }

    #[test]
    fn without_the_eye_the_dots_are_where_they_always_were() {
        let layout = Layout::new(800.0, 600.0, 1.0, None, &power(Menu::Closed), Extras::default());
        let field = layout.field;
        let s = layout.s;
        let (from, step) = dot_row(field, s, 3, None);
        assert_eq!(step, (11.0 * s).min((field.w - 40.0 * s) / MOST_DOTS as f32));
        assert_eq!(from, field.x + field.w / 2.0 - step * 1.5);
    }
}
