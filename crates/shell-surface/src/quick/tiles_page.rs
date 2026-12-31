//! The tiles of quick settings: the buttons of the panel, the tiles that do things of their own (stay awake, battery
//! saver, text size), and the Edit page where the person shows, hides and orders them.

use std::rc::Rc;

use gtk4::{
    Box as GtkBox, Button, CheckButton, DragSource, DropTarget, EventControllerKey, Label,
    Orientation, gdk, glib, prelude::*,
};
use shell_model::quick_tiles::{self, Entry, Tile};
use shell_services::{control, system, tiles};

use super::{Now, Page, QuickSettings, airplane_on, sheet::Sheet};

/// The name a tile has in the Edit page and on its button.
fn tile_name(tile: Tile) -> &'static str {
    match tile {
        Tile::Wifi => "Wi-Fi",
        Tile::Bluetooth => "Bluetooth",
        Tile::Power => "Power mode",
        Tile::Quiet => "Quiet",
        Tile::Airplane => "Airplane",
        Tile::NightLight => "Night light",
        Tile::Hotspot => "Hotspot",
        Tile::StayAwake => "Stay awake",
        Tile::BatterySaver => "Battery saver",
        Tile::TextSize => "Text size",
        Tile::Keyboard => "Keyboard",
        Tile::Access => "Accessibility",
        Tile::Tablet => "Tablet mode",
        Tile::RotationLock => "Rotation lock",
        Tile::Touchscreen => "Touch screen",
        Tile::ColourPicker => "Colour picker",
    }
}

impl QuickSettings {
    /// Adds the button of a tile to its row. False when the tile has nothing to show now, such as Wi-Fi on a computer
    /// with no Wi-Fi device.
    pub(super) fn tile_for(self: &Rc<Self>, row: &GtkBox, tile: Tile, now: &Now) -> bool {
        match tile {
            Tile::Wifi => {
                let Some(on) = now.network.wifi_on else {
                    return false;
                };
                // opens the Wi-Fi page, where its switch and the networks are
                self.page_tile(row, "network-wireless-signal-excellent-symbolic", "Wi-Fi", on, Page::Network);
            }
            Tile::Hotspot => {
                // needs a Wi-Fi device to make one
                if now.network.wifi_on.is_none() {
                    return false;
                }
                let on = now.hotspot.as_ref().is_some_and(|spot| spot.on);
                self.page_tile(row, "network-wireless-hotspot-symbolic", "Hotspot", on, Page::Hotspot);
            }
            Tile::Bluetooth => {
                let Some(on) = now.bluetooth else {
                    return false;
                };
                self.page_tile(row, "bluetooth-active-symbolic", "Bluetooth", on, Page::Bluetooth);
            }
            Tile::Power => {
                let Some(mode) = &now.mode else {
                    return false;
                };
                let name = match mode.as_str() {
                    "performance" => "Performance",
                    "power-saver" => "Saver",
                    _ => "Balanced",
                };
                self.tile(
                    row,
                    "power-profile-balanced-symbolic",
                    name,
                    mode == "performance",
                    system::cycle_power_mode,
                    "Could not change the power mode",
                );
            }
            Tile::Quiet => {
                let quiet = now.quiet;
                self.tile(
                    row,
                    "notifications-disabled-symbolic",
                    "Quiet",
                    quiet,
                    move || system::set_quiet(!quiet),
                    "Could not change do not disturb",
                );
            }
            Tile::Airplane => {
                let Some(on) = airplane_on(system::airplane_began(), now.network.wifi_on, now.bluetooth)
                else {
                    return false;
                };
                self.tile(
                    row,
                    "airplane-mode-symbolic",
                    "Airplane",
                    on,
                    move || system::set_airplane_mode(!on),
                    "Could not change airplane mode",
                );
            }
            Tile::NightLight => {
                let Some(on) = now.night else {
                    return false;
                };
                self.tile(
                    row,
                    "night-light-symbolic",
                    "Night light",
                    on,
                    move || {
                        // the compositor writes the file back; a moment is given for it
                        let sent = shell_services::control::set_night_light(Some(!on));
                        std::thread::sleep(std::time::Duration::from_millis(80));
                        sent
                    },
                    "The compositor did not change the night light",
                );
            }
            Tile::StayAwake => {
                let Some(on) = now.awake else {
                    return false;
                };
                self.tile(
                    row,
                    "video-display-symbolic",
                    "Stay awake",
                    on,
                    move || {
                        // the compositor writes the file back; a moment is given for it
                        let sent = control::set_stay_awake(!on);
                        std::thread::sleep(std::time::Duration::from_millis(80));
                        sent
                    },
                    "The compositor did not keep the screens on",
                );
            }
            Tile::BatterySaver => {
                let Some(mode) = &now.mode else {
                    return false;
                };
                let on = mode == "power-saver";
                self.tile(
                    row,
                    "battery-low-symbolic",
                    "Battery saver",
                    on,
                    move || system::set_power_mode(if on { "balanced" } else { "power-saver" }),
                    "Could not change the power mode",
                );
            }
            Tile::Access => {
                let Some(access) = &now.access else {
                    return false;
                };
                self.page_tile(
                    row,
                    "preferences-desktop-accessibility-symbolic",
                    "Accessibility",
                    access.any_on(),
                    Page::Access,
                );
            }
            Tile::TextSize => {
                let Some(text) = now.text else {
                    return false;
                };
                let percent = (text.factor * 100.0).round();
                let next = quick_tiles::next_text_size(percent);
                self.tile(
                    row,
                    "preferences-desktop-font-symbolic",
                    &format!("Text {percent:.0}%"),
                    false,
                    move || {
                        // the compositor writes the file back; a moment is given for it
                        let sent = control::set_text_size(next / 100.0);
                        std::thread::sleep(std::time::Duration::from_millis(80));
                        sent
                    },
                    "Could not change the text size",
                );
            }
            Tile::Tablet => {
                // hidden until there is a touchscreen; shown while the mode is on, so that it can always be left
                let Some(state) = now.tablet.filter(|t| t.touch || t.on) else {
                    return false;
                };
                self.tile(
                    row,
                    "input-tablet-symbolic",
                    "Tablet",
                    state.on,
                    move || {
                        // the compositor writes the file back; a moment is given for it
                        let sent = control::set_tablet(!state.on);
                        std::thread::sleep(std::time::Duration::from_millis(150));
                        sent
                    },
                    "The compositor did not change tablet mode",
                );
            }
            Tile::RotationLock => {
                // draws nothing until the compositor says a sensor can turn the screen
                let Some(state) = now.rotation.filter(|r| r.sensor) else {
                    return false;
                };
                self.tile(
                    row,
                    "object-rotate-right-symbolic",
                    "Rotation lock",
                    state.locked,
                    move || {
                        // the compositor writes the file back; a moment is given for it
                        let sent = control::set_rotation_lock(!state.locked);
                        std::thread::sleep(std::time::Duration::from_millis(150));
                        sent
                    },
                    "The compositor did not change the rotation lock",
                );
            }
            Tile::Touchscreen => {
                // draws nothing until the compositor says there is a touch screen
                let Some(state) = now.touchscreen.filter(|t| t.present) else {
                    return false;
                };
                self.tile(
                    row,
                    "input-touchscreen-symbolic",
                    "Touch screen",
                    state.on,
                    move || {
                        // the compositor writes the file back; a moment is given for it
                        let sent = control::set_touchscreen(!state.on);
                        std::thread::sleep(std::time::Duration::from_millis(150));
                        sent
                    },
                    "The compositor did not change the touch screen",
                );
            }
            Tile::Keyboard => {
                // the shell's own keyboard, asked the way the keys ask: this program with `--toggle keyboard`
                self.tile(
                    row,
                    "input-keyboard-symbolic",
                    "Keyboard",
                    false,
                    || {
                        std::env::current_exe()
                            .ok()
                            .and_then(|exe| std::process::Command::new(exe).args(["--toggle", "keyboard"]).status().ok())
                            .is_some_and(|status| status.success())
                    },
                    "Could not show the keyboard",
                );
            }
            Tile::ColourPicker => {
                // the panel closes first, so that its colours are not in the way
                let button = super::tile_button("color-select-symbolic", "Colour picker", false);
                let weak = Rc::downgrade(self);
                button.connect_clicked(move |_| {
                    if let Some(this) = weak.upgrade() {
                        this.close();
                        if !control::pick_colour() {
                            eprintln!("shell-surface: could not ask the compositor for the colour picker");
                        }
                    }
                });
                row.append(&button);
            }
        }
        true
    }

    /// The Edit page: each tile with a tick to show it, a row to drag by, and Up and Down buttons. On a focused row,
    /// Alt+Up and Alt+Down move it too.
    pub(super) fn draw_tiles(self: &Rc<Self>, sheet: &mut Sheet, now: &Now) {
        sheet.still("head", "", || Self::head(&self.back(), "Tiles"));
        sheet.still("hint", "", || {
            let hint = Label::new(Some(
                "Tick a tile to show it. Drag a row, or use the arrows, to move it.",
            ));
            hint.set_wrap(true);
            hint.set_xalign(0.0);
            hint
        });
        let count = now.tiles.len();
        for (index, entry) in now.tiles.iter().enumerate() {
            let key = format!("{:?}", (entry.shown, index, count));
            sheet.still(&format!("row-{}", entry.tile.id()), &key, || self.tile_row(entry, index, count));
        }
        self.note_part(sheet);
    }

    /// The tick of the tile moved last takes the keyboard again.
    pub(super) fn focus_moved_tile(&self) {
        let Some(tile) = self.focus_tile.take() else {
            return;
        };
        let wanted = format!("qs-check-{}", tile.id());
        let mut row = self.body.first_child();
        while let Some(widget) = row {
            if let Some(check) = widget.first_child()
                && check.widget_name() == wanted.as_str()
            {
                check.grab_focus();
                return;
            }
            row = widget.next_sibling();
        }
    }

    /// One row of the Edit page: the tick, the drag, the keys, and the arrows.
    fn tile_row(self: &Rc<Self>, entry: &Entry, index: usize, count: usize) -> GtkBox {
        let row = GtkBox::new(Orientation::Horizontal, 6);
        let check = CheckButton::with_label(tile_name(entry.tile));
        check.set_active(entry.shown);
        check.set_hexpand(true);
        let id = entry.tile.id();
        check.set_widget_name(&format!("qs-check-{id}"));
        let weak = Rc::downgrade(self);
        check.connect_toggled(move |_| {
            if let Some(this) = weak.upgrade() {
                this.toggle_tile(id);
            }
        });
        row.append(&check);

        let up = Button::from_icon_name("go-up-symbolic");
        up.set_tooltip_text(Some("Move up"));
        up.set_sensitive(index > 0);
        up.set_widget_name(&format!("qs-up-{id}"));
        let weak = Rc::downgrade(self);
        up.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.move_tile(id, index.saturating_sub(1));
            }
        });
        row.append(&up);
        let down = Button::from_icon_name("go-down-symbolic");
        down.set_tooltip_text(Some("Move down"));
        down.set_sensitive(index + 1 < count);
        down.set_widget_name(&format!("qs-down-{id}"));
        let weak = Rc::downgrade(self);
        down.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.move_tile(id, index + 1);
            }
        });
        row.append(&down);

        // dragging the row onto another row puts it there
        let source = DragSource::new();
        source.set_actions(gdk::DragAction::MOVE);
        // before the tick and the arrows: they would keep a press that starts on them, and there would be no drag
        source.set_propagation_phase(gtk4::PropagationPhase::Capture);
        source.connect_prepare(move |_, _, _| Some(gdk::ContentProvider::for_value(&id.to_value())));
        row.add_controller(source);
        let target = DropTarget::new(glib::Type::STRING, gdk::DragAction::MOVE);
        let weak = Rc::downgrade(self);
        target.connect_drop(move |_, value, _, _| {
            let (Some(this), Ok(dragged)) = (weak.upgrade(), value.get::<String>()) else {
                return false;
            };
            this.move_tile(&dragged, index);
            true
        });
        row.add_controller(target);

        // Alt with an arrow key moves the row, as the arrows do
        let keys = EventControllerKey::new();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, state| {
            if !state.contains(gdk::ModifierType::ALT_MASK) {
                return glib::Propagation::Proceed;
            }
            let to = match key {
                gdk::Key::Up => index.saturating_sub(1),
                gdk::Key::Down => (index + 1).min(count.saturating_sub(1)),
                _ => return glib::Propagation::Proceed,
            };
            let Some(this) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if to == index {
                return glib::Propagation::Proceed;
            }
            this.move_tile(id, to);
            glib::Propagation::Stop
        });
        row.add_controller(keys);
        row
    }

    /// Shows or hides a tile, as the person has it now.
    fn toggle_tile(self: &Rc<Self>, word: &str) {
        let list = tiles::load();
        let (Some(at), Some(tile)) = (quick_tiles::position(&list, word), Tile::from_id(word)) else {
            return;
        };
        self.keep_tiles(&quick_tiles::toggled(&list, at), tile);
    }

    /// Moves a tile to a place in the list, as the person has it now.
    fn move_tile(self: &Rc<Self>, word: &str, to: usize) {
        let list = tiles::load();
        let (Some(from), Some(tile)) = (quick_tiles::position(&list, word), Tile::from_id(word)) else {
            return;
        };
        self.keep_tiles(&quick_tiles::moved(&list, from, to), tile);
    }

    /// Keeps a new list of tiles and draws the Edit page again, with the focus on the tile that changed.
    fn keep_tiles(self: &Rc<Self>, list: &[Entry], focus: Tile) {
        if !tiles::save(list) {
            *self.note.borrow_mut() = Some("Could not keep the tiles.".to_owned());
        } else {
            self.note.borrow_mut().take();
        }
        self.focus_tile.set(Some(focus));
        self.refresh();
    }
}
