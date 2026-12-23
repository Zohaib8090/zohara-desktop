// Parts adapted from Smithay's smallvil and anvil examples (https://github.com/Smithay/smithay, rev 840be4e6).
// MIT licence, (c) 2017 Victor Berger and Victoria Brekenfeld. See THIRD-PARTY-LICENSES.md.
//! Keyboard, mouse and touch input from any backend.

use smithay::input::pointer::{CursorIcon, CursorImageStatus};
use smithay::{
    desktop::Window,
    wayland::shell::wlr_layer::Layer,
    backend::input::{
        AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, InputBackend, InputEvent, KeyState,
        KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent, Switch, SwitchState, SwitchToggleEvent, TouchEvent,
    },
    input::{
        keyboard::{FilterResult, Keysym, keysyms as xkb},
        pointer::{AxisFrame, ButtonEvent, MotionEvent, RelativeMotionEvent},
        touch::{DownEvent, MotionEvent as TouchMotionEvent, UpEvent},
    },
    utils::{Logical, Point, SERIAL_COUNTER},
};

use crate::desktops;
use crate::{
    config::Action,
    protocols::Hold,
    state::State,
    windows::{self, Hit, Mode, Side, Target},
};

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;

enum Shortcut {
    Quit,
    SwitchVt(i32),
    /// One of the actions the settings give keys to.
    Do(Action),
    /// The release of a key that was a shortcut.
    Nothing,
    /// A key for the open window menu.
    Menu(crate::frame::MenuKey),
}

impl State {
    /// Moves the pointer, keeping it on the screen, and tells the program under it.
    pub fn pointer_to(&mut self, mut location: Point<f64, Logical>, time: smithay::backend::input::InputTime) {
        let bounds = self.bounds().to_f64();
        if bounds.size.w > 0.0 && bounds.size.h > 0.0 {
            location.x = location.x.clamp(bounds.loc.x, bounds.loc.x + bounds.size.w - 1.0);
            location.y = location.y.clamp(bounds.loc.y, bounds.loc.y + bounds.size.h - 1.0);
        }
        // the screens may not fill their bounding box
        #[cfg(feature = "drm")]
        if self.drm.is_some() {
            let screens: Vec<_> = self
                .space
                .outputs()
                .filter_map(|o| self.space.output_geometry(o))
                .map(|g| (g.loc.x, g.loc.y, g.size.w, g.size.h))
                .collect();
            (location.x, location.y) = crate::screens::onto_a_screen((location.x, location.y), &screens);
        }
        // a game or drawing program may be holding the pointer
        if matches!(self.pointer_hold(location), Hold::Stays) {
            let pointer = self.seat.get_pointer().unwrap();
            pointer.frame(self);
            return;
        }
        self.pointer_location = location;
        if let Some(icon) = self.drag_icon.as_mut().filter(|i| i.finger.is_none()) {
            icon.at = location;
        }
        let under = self.surface_under(location);
        let pointer = self.seat.get_pointer().unwrap();
        pointer.motion(self, under, &MotionEvent { location, serial: SERIAL_COUNTER.next_serial(), time });
        pointer.frame(self);
        self.start_pointer_hold();
        self.frame_motion(None, location);
        self.frame_cursor();
        self.window_menu_motion(location);
    }

    pub fn process_input_event<I: InputBackend>(&mut self, event: InputEvent<I>) {
        if !matches!(event, InputEvent::DeviceAdded { .. } | InputEvent::DeviceRemoved { .. } | InputEvent::SwitchToggle { .. }) {
            self.someone_is_here();
        }
        match event {
            InputEvent::Keyboard { event } => {
                let serial = SERIAL_COUNTER.next_serial();
                let key_state = event.state();
                let keyboard = self.seat.get_keyboard().unwrap();
                let code = event.key_code();
                self.restore_keymap();
                // an input method may have taken hold of the keyboard again since the screen locked
                if self.lock.locked && keyboard.is_grabbed() {
                    keyboard.unset_grab(self);
                }
                let shortcut = keyboard.input::<Shortcut, _>(self, code, key_state, serial, Event::time(&event), |state, mods, handle| {
                    if key_state != KeyState::Pressed {
                        return if state.suppressed_keys.remove(&code) { FilterResult::Intercept(Shortcut::Nothing) } else { FilterResult::Forward };
                    }
                    let sym = handle.modified_sym();
                    // the letter on the key without Shift or Caps Lock
                    let plain = handle.raw_latin_sym_or_raw_current_sym().unwrap_or(sym);
                    // these two are always there, whatever the settings say
                    // while locked only the consoles stay: everything else is for the lock program
                    // (ending the session shows nothing, and is the way out when no lock program is left)
                    let locked = state.lock.locked;
                    // while a part of the screen is being chosen nothing is typed; Escape gives up
                    if state.pick.is_some() && !sym.is_modifier_key() {
                        if sym == Keysym::Escape {
                            state.end_pick();
                        }
                        state.suppressed_keys.insert(code);
                        return FilterResult::Intercept(Shortcut::Nothing);
                    }
                    // an open window menu takes the keys meant for programs
                    if let Some(key) = state.window_menu.is_some().then(|| crate::frame::MenuKey::of(sym)).flatten() {
                        if !mods.ctrl && !mods.alt && !mods.logo {
                            state.suppressed_keys.insert(code);
                            return FilterResult::Intercept(Shortcut::Menu(key));
                        }
                    }
                    let action = if mods.ctrl && mods.alt && sym == Keysym::BackSpace && (!locked || state.lock_is_orphaned()) {
                        Some(Shortcut::Quit)
                    } else if (xkb::KEY_XF86Switch_VT_1..=xkb::KEY_XF86Switch_VT_12).contains(&sym.raw()) {
                        Some(Shortcut::SwitchVt((sym.raw() - xkb::KEY_XF86Switch_VT_1 + 1) as i32))
                    } else {
                        let action = state.config.action_for(mods, plain).or_else(|| state.config.action_for(mods, sym));
                        action.filter(|a| !locked || a.works_locked()).map(Shortcut::Do)
                    };
                    match action {
                        Some(action) => {
                            state.suppressed_keys.insert(code);
                            FilterResult::Intercept(action)
                        }
                        // other keys are not typed into the window behind a menu (modifiers are no harm)
                        None if state.window_menu.is_some() && !sym.is_modifier_key() => {
                            state.suppressed_keys.insert(code);
                            FilterResult::Intercept(Shortcut::Nothing)
                        }
                        None => FilterResult::Forward,
                    }
                });
                match shortcut {
                    Some(Shortcut::Quit) => self.loop_signal.stop(),
                    Some(Shortcut::SwitchVt(n)) => {
                        if let Some(change) = self.change_vt.as_mut() {
                            change(n);
                        }
                    }
                    Some(Shortcut::Do(action)) => {
                        // any other shortcut closes the menu first; its own shortcut closes it and stops there
                        let had_menu = self.close_window_menu();
                        if !(had_menu && action == Action::WindowMenu) {
                            self.act(action);
                        }
                    }
                    Some(Shortcut::Menu(key)) => self.window_menu_key(key),
                    Some(Shortcut::Nothing) | None => {}
                }
            }
            InputEvent::PointerMotion { event } => {
                // how far the mouse moved, also for a program that holds the pointer still
                let under = self.surface_under(self.pointer_location);
                let pointer = self.seat.get_pointer().unwrap();
                pointer.relative_motion(self, under, &RelativeMotionEvent { delta: event.delta(), delta_unaccel: event.delta_unaccel(), time: event.time() });
                let to = self.pointer_location + event.delta();
                self.pointer_to(to, event.time());
                if self.pick.is_some() {
                    self.pick_move(self.pointer_location, None);
                    self.cursor_status = CursorImageStatus::Named(CursorIcon::Crosshair);
                }
            }
            InputEvent::PointerMotionAbsolute { event } => {
                let bounds = self.bounds();
                let to = event.position_transformed(bounds.size) + bounds.loc.to_f64();
                self.pointer_to(to, event.time());
                if self.pick.is_some() {
                    self.pick_move(self.pointer_location, None);
                    self.cursor_status = CursorImageStatus::Named(CursorIcon::Crosshair);
                }
            }
            InputEvent::PointerButton { event } => {
                let pointer = self.seat.get_pointer().unwrap();
                let serial = SERIAL_COUNTER.next_serial();
                let button_state = event.state();
                let code = event.button_code();
                // choosing a part of the screen: the buttons are for that and reach no program
                if self.pick.is_some() {
                    match (button_state, code) {
                        (ButtonState::Pressed, BTN_LEFT) => self.pick_begin(self.pointer_location, None),
                        (ButtonState::Pressed, _) => self.end_pick(),
                        (ButtonState::Released, BTN_LEFT) => self.pick_done(None),
                        _ => {}
                    }
                    return;
                }
                let mut in_menu = false;
                if button_state == ButtonState::Pressed {
                    // what is under the pointer may have appeared or moved since the mouse last did, or the mouse may
                    // not have moved at all yet
                    if !pointer.is_grabbed() {
                        self.pointer_to(self.pointer_location, event.time());
                    }
                    let at = self.pointer_location;
                    // a press on the window menu is for it; one anywhere else closes it and counts as usual
                    if self.window_menu.is_some() {
                        in_menu = self.window_menu_press(at, None);
                        if !in_menu {
                            self.close_window_menu();
                        }
                    }
                    // a press on anything but the menu or the window it hangs from closes the menu and counts as a
                    // normal click there
                    if !in_menu && self.menu_is_left(at) {
                        self.dismiss_popups();
                    }
                    if !in_menu && !pointer.is_grabbed() {
                        self.focus_at(at);
                        let logo = self.seat.get_keyboard().is_some_and(|k| k.modifier_state().logo);
                        if code == BTN_LEFT && !logo {
                            if let Some((window, part)) = self.frame_at(at) {
                                self.frame_press(window, part, at, None);
                            }
                        }
                    }
                }
                // with Super held the press takes hold of the window, and its release is the hold's
                let held = button_state == ButtonState::Pressed && !in_menu && !pointer.is_grabbed() && self.super_drag(code);
                // the right button on a title bar opens its menu
                let open = (button_state == ButtonState::Pressed && code == BTN_RIGHT && !held && !in_menu && !pointer.is_grabbed())
                    .then(|| self.title_at(self.pointer_location))
                    .flatten();
                pointer.button(self, &ButtonEvent { button: code, state: button_state, serial, time: event.time() });
                pointer.frame(self);
                if let Some(window) = open {
                    self.open_window_menu(window, self.pointer_location);
                }
                if button_state == ButtonState::Released {
                    self.window_menu_release(self.pointer_location, None);
                    if code == BTN_LEFT {
                        self.frame_release(None, self.pointer_location);
                        self.frame_cursor();
                    }
                }
            }
            InputEvent::PointerAxis { event } => {
                let source = event.source();
                let amount = |axis| event.amount(axis).unwrap_or_else(|| event.amount_v120(axis).unwrap_or(0.0) * 15.0 / 120.0);
                let mut frame = AxisFrame::new(event.time()).source(source);
                for axis in [Axis::Horizontal, Axis::Vertical] {
                    let value = amount(axis);
                    if value != 0.0 {
                        frame = frame.value(axis, value);
                        if let Some(discrete) = event.amount_v120(axis) {
                            frame = frame.v120(axis, discrete as i32);
                        }
                    }
                    if source == AxisSource::Finger && event.amount(axis) == Some(0.0) {
                        frame = frame.stop(axis);
                    }
                }
                let pointer = self.seat.get_pointer().unwrap();
                pointer.axis(self, frame);
                pointer.frame(self);
            }
            InputEvent::TouchDown { event } => {
                let bounds = self.bounds();
                let location = event.position_transformed(bounds.size) + bounds.loc.to_f64();
                if std::env::var_os("ZOHARA_DEBUG").is_some() {
                    eprintln!("zohara-session: touch down at {location:?} (screen {bounds:?})");
                }
                if self.pick.is_some() {
                    self.pick_begin(location, Some(event.slot()));
                    return;
                }
                // what is under the finger now: a window that this very tap brings back must not receive it
                let first = !self.seat.get_touch().unwrap().is_grabbed();
                // the window menu takes the first finger on it; a finger elsewhere closes it and counts as usual
                let mut in_menu = false;
                if first && self.window_menu.is_some() {
                    in_menu = self.window_menu_press(location, Some(event.slot()));
                    if !in_menu {
                        self.close_window_menu();
                    }
                }
                // a finger outside an open menu closes it
                if first && self.popup_grab.is_some() && !self.surface_under(location).is_some_and(|(s, _)| self.in_popup(&s)) {
                    self.dismiss_popups();
                }
                let under = self.surface_under(location);
                // only the first finger moves the focus: later ones belong to the same gesture
                if first && !in_menu && !self.seat.get_keyboard().unwrap().is_grabbed() {
                    self.focus_at(location);
                }
                self.fingers.retain(|(slot, _)| *slot != event.slot());
                self.fingers.push((event.slot(), location));
                let touch = self.seat.get_touch().unwrap();
                touch.down(self, under, &DownEvent { slot: event.slot(), location, serial: SERIAL_COUNTER.next_serial(), time: Event::time(&event) });
                touch.frame(self);
                if first && !in_menu {
                    if let Some((window, part)) = self.frame_at(location) {
                        self.frame_press(window, part, location, Some(event.slot()));
                    }
                }
            }
            InputEvent::TouchMotion { event } => {
                let bounds = self.bounds();
                let location = event.position_transformed(bounds.size) + bounds.loc.to_f64();
                if self.pick.is_some() {
                    self.pick_move(location, Some(event.slot()));
                    return;
                }
                let under = self.surface_under(location);
                let touch = self.seat.get_touch().unwrap();
                if let Some(icon) = self.drag_icon.as_mut().filter(|i| i.finger == Some(event.slot())) {
                    icon.at = location;
                }
                if let Some(finger) = self.fingers.iter_mut().find(|(slot, _)| *slot == event.slot()) {
                    finger.1 = location;
                }
                touch.motion(self, under, &TouchMotionEvent { slot: event.slot(), location, time: Event::time(&event) });
                touch.frame(self);
                self.frame_motion(Some(event.slot()), location);
                self.window_menu_motion(location);
            }
            InputEvent::TouchUp { event } => {
                if self.pick.is_some() {
                    self.pick_done(Some(event.slot()));
                    return;
                }
                if let Some(at) = self.fingers.iter().find(|(slot, _)| *slot == event.slot()).map(|f| f.1) {
                    self.frame_release(Some(event.slot()), at);
                    self.window_menu_release(at, Some(event.slot()));
                }
                self.fingers.retain(|(slot, _)| *slot != event.slot());
                let touch = self.seat.get_touch().unwrap();
                touch.up(self, &UpEvent { slot: event.slot(), serial: SERIAL_COUNTER.next_serial(), time: Event::time(&event) });
                touch.frame(self);
            }
            InputEvent::TouchCancel { .. } => self.cancel_touches(),
            InputEvent::TouchFrame { .. } => {
                let touch = self.seat.get_touch().unwrap();
                touch.frame(self);
            }
            InputEvent::SwitchToggle { event } => {
                if event.switch() == Some(Switch::Lid) {
                    match event.state() {
                        SwitchState::On => self.lid_closed(),
                        SwitchState::Off => self.someone_is_here(),
                    }
                }
            }
            _ => {}
        }
    }

    /// Whether a press at `location` falls outside an open menu and outside the window or bar it hangs from.
    fn menu_is_left(&self, location: Point<f64, Logical>) -> bool {
        let Some((root, _)) = &self.popup_grab else { return false };
        let Some(hit) = self.hit(location) else { return true };
        if self.in_popup(&hit.surface) {
            return false;
        }
        match hit.target {
            Target::Window(w) => w.toplevel().is_none_or(|t| t.wl_surface() != root),
            Target::Layer(l) => l.wl_surface() != root,
            Target::Frame(..) => true,
        }
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::Lock => self.start_locker(),
            Action::VolumeUp | Action::VolumeDown | Action::VolumeMute | Action::MicMute | Action::BrightnessUp | Action::BrightnessDown => {
                if let Some(what) = action.media() {
                    self.spawn(&format!("exec zohara-shell --media {what}"));
                }
            }
            Action::WindowMenu => self.window_menu_by_key(),
            Action::Terminal => {
                let terminal = self.terminal();
                self.spawn(&terminal);
            }
            Action::NextWindow => self.next_window(),
            Action::ShowDesktop => self.show_desktop(),
            Action::DesktopLeft => self.switch_desktop(desktops::beside(self.desktop, true)),
            Action::DesktopRight => self.switch_desktop(desktops::beside(self.desktop, false)),
            Action::Desktop(n) => self.switch_desktop(usize::from(n)),
            Action::ScreenshotArea => self.start_pick(),
            Action::Screenshot => {
                let (command, names_socket) = self.screenshot_command(None);
                self.spawn_with_capture(command, names_socket);
            }
            Action::Close
            | Action::Maximise
            | Action::Lower
            | Action::Minimise
            | Action::Fullscreen
            | Action::SnapLeft
            | Action::SnapRight
            | Action::ScreenLeft
            | Action::ScreenRight
            | Action::ToDesktop(_)
            | Action::CarryLeft
            | Action::CarryRight => {
                if let Some(window) = self.focused_window() {
                    self.window_action(&window, action);
                }
            }
        }
    }

    /// Takes every finger back: programs are told their touches did not count.
    pub fn cancel_touches(&mut self) {
        self.frames.let_go_of_fingers();
        let fingers = std::mem::take(&mut self.fingers);
        let touch = self.seat.get_touch().unwrap();
        // Smithay cancels only fingers with something not yet sent, so each is given a movement to where it is
        for (slot, location) in fingers {
            let under = self.surface_under(location);
            touch.motion(self, under, &TouchMotionEvent { slot, location, time: smithay::backend::input::InputTime::now() });
        }
        touch.cancel(self);
    }

    fn window_action(&mut self, window: &Window, action: Action) {
        match (action, windows::mode(window)) {
            (Action::ScreenLeft, _) => self.move_to_screen(window, true),
            (Action::ScreenRight, _) => self.move_to_screen(window, false),
            (Action::ToDesktop(n), _) => self.send_to_desktop(window, usize::from(n), false),
            (Action::CarryLeft, _) => self.send_to_desktop(window, desktops::beside(self.desktop, true), true),
            (Action::CarryRight, _) => self.send_to_desktop(window, desktops::beside(self.desktop, false), true),
            (Action::Close, _) => {
                if let Some(t) = window.toplevel() {
                    t.send_close();
                }
            }
            (Action::Maximise, Mode::Maximized) => self.unmaximize(window),
            (Action::Maximise, Mode::Normal) => self.maximize(window),
            (Action::Maximise, Mode::Snapped(side)) => match side.up() {
                Some(higher) => self.snap(window, higher),
                None => self.maximize(window),
            },
            (Action::SnapLeft, Mode::Snapped(side)) => self.snap(window, side.moved(true)),
            (Action::SnapRight, Mode::Snapped(side)) => self.snap(window, side.moved(false)),
            (Action::SnapLeft, _) => self.snap(window, Side::Left),
            (Action::SnapRight, _) => self.snap(window, Side::Right),
            (Action::Lower, Mode::Snapped(side)) => match side.down() {
                Some(lower) => self.snap(window, lower),
                None => self.unsnap(window),
            },
            (Action::Fullscreen, Mode::Fullscreen) => self.unfullscreen(window),
            (Action::Fullscreen, _) => self.fullscreen(window, None),
            (Action::Lower, Mode::Fullscreen) => self.unfullscreen(window),
            (Action::Lower, Mode::Maximized) => self.unmaximize(window),
            (Action::Lower, Mode::Normal) | (Action::Minimise, _) => self.minimize(window),
            _ => {}
        }
    }

    /// A click or a touch at `location`: the window there gets the keyboard and comes to the front. A bar takes the
    /// keyboard only if it asks for it. A click on empty ground or the wallpaper takes the keyboard away.
    fn focus_at(&mut self, location: Point<f64, Logical>) {
        // `sync_lock` keeps the keyboard with the lock program
        if self.lock.locked {
            return;
        }
        match self.hit(location) {
            Some(Hit { target: Target::Window(window) | Target::Frame(window, _), .. }) => self.focus_window(&window),
            Some(Hit { target: Target::Layer(layer), .. }) => {
                if layer.can_receive_keyboard_focus() {
                    let keyboard = self.seat.get_keyboard().unwrap();
                    keyboard.set_focus(self, Some(layer.wl_surface().clone()), SERIAL_COUNTER.next_serial());
                } else if matches!(layer.layer(), Layer::Background | Layer::Bottom) {
                    self.focus_ground();
                }
            }
            None => self.focus_ground(),
        }
    }
}
