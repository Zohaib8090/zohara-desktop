// Parts adapted from Smithay's smallvil and anvil examples (https://github.com/Smithay/smithay, rev 840be4e6).
// MIT licence, (c) 2017 Victor Berger and Victoria Brekenfeld. See THIRD-PARTY-LICENSES.md.
//! Keyboard, mouse and touch input from any backend.

use smithay::input::pointer::{CursorIcon, CursorImageStatus};
use smithay::{
    desktop::Window,
    wayland::shell::wlr_layer::Layer,
    backend::input::{
        AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, InputBackend, InputEvent, InputTime, KeyState, TouchSlot,
        KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent, Switch, SwitchState, SwitchToggleEvent, TouchEvent,
        GestureBeginEvent, GestureEndEvent, GesturePinchUpdateEvent as _, GestureSwipeUpdateEvent as _,
        Device as _, DeviceCapability,
    },
    input::{
        keyboard::{FilterResult, Keycode, Keysym, ModifiersState, keysyms as xkb},
        pointer::{AxisFrame, ButtonEvent, GestureHoldBeginEvent as HoldBegin, GestureHoldEndEvent as HoldEnd,
            GesturePinchBeginEvent as PinchBegin, GesturePinchEndEvent as PinchEnd, GesturePinchUpdateEvent as PinchUpdate,
            GestureSwipeBeginEvent as SwipeBegin, GestureSwipeEndEvent as SwipeEnd, GestureSwipeUpdateEvent as SwipeUpdate,
            MotionEvent, RelativeMotionEvent},
        touch::{DownEvent, MotionEvent as TouchMotionEvent, UpEvent},
    },
    reexports::wayland_server::Resource,
    utils::{Logical, Point, SERIAL_COUNTER},
};

use smithay::reexports::calloop::timer::{TimeoutAction, Timer};

use crate::{desktops, keymove};
use crate::{
    config::Action,
    frame::{Held, OverviewKey, SwitcherKey},
    protocols::Hold,
    state::State,
    windows::{self, Hit, Mode, Side, Stretch, Target},
};

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const BTN_MIDDLE: u32 = 0x112;

enum Shortcut {
    Quit,
    SwitchVt(i32),
    /// One of the actions the settings give keys to.
    Do(Action),
    /// The release of a key that was a shortcut.
    Nothing,
    /// A number pad key with mouse keys on.
    Pad(u32, crate::access::Mouse),
    /// A key for the open window menu.
    Menu(crate::frame::MenuKey),
    /// A key for the window being moved or resized.
    Arrange(crate::keymove::Key),
    /// Alt+Tab or Super+Tab: the window switcher opens, or the plain switch goes on when it cannot.
    Open(Option<Held>, bool),
    /// Alt+`: the same panel, with the windows of the program in use only.
    OpenProgram(Option<Held>, bool),
    /// A key for the open window switcher.
    Switcher(SwitcherKey),
    /// A key for the open displays panel (Super+P).
    Display(SwitcherKey),
    /// A key for the open snap layouts panel (Super+Z).
    Layout(SwitcherKey),
    /// A key for the open overview (Super+W).
    Overview(OverviewKey),
    /// A key with a release or hold shortcut went down: the press's number, and whether it can be held.
    Timed(u64, bool),
}

/// How the picture of a screen is turned for the hand that points at it. The window of the nested session says that it is
/// upside down only for its picture (`nested.rs`): what points at it is not.
fn turn_of(output: &smithay::output::Output) -> smithay::utils::Transform {
    if output.name() == "nested" { smithay::utils::Transform::Normal } else { output.current_transform() }
}

impl State {
    /// Tells the program under the pointer which modifier keys are held, for Shift+click and Ctrl+scroll. The program
    /// with the keyboard knows already; another, such as the bar, is only told here, so each click and scroll says it
    /// anew: what it heard last may have changed since.
    pub(crate) fn tell_modifiers(&self) {
        let (Some(pointer), Some(keyboard)) = (self.seat.get_pointer(), self.seat.get_keyboard()) else { return };
        let Some(surface) = pointer.current_focus() else { return };
        if keyboard.client_of_object_has_focus(&surface.id()) {
            return;
        }
        let Some(client) = surface.client() else { return };
        let held = keyboard.modifier_state().serialized;
        for told in keyboard.client_keyboards(&client) {
            told.modifiers(SERIAL_COUNTER.next_serial().into(), held.depressed, held.latched, held.locked, held.layout_effective);
        }
    }

    /// Where an absolute device (a touch screen, a tablet) points on the desktop. It covers the whole desktop. When every
    /// screen is turned alike its points are in the screens' own frame, so they are taken back through that turn.
    pub fn absolute_location<B: InputBackend, E: AbsolutePositionEvent<B>>(&self, event: &E) -> Point<f64, Logical> {
        let bounds = self.bounds();
        let turns: Vec<_> = self.space.outputs().map(turn_of).collect();
        let turn = crate::screens::shared_turn(&turns);
        let panel = turn.transform_size(bounds.size);
        let at = event.position_transformed(panel);
        crate::screens::desktop_point(turn, at, panel.to_f64()) + bounds.loc.to_f64()
    }

    /// The corner of the view and the zoom, when `output` is the screen the magnifier magnifies: the one its view is
    /// on, or nearest to.
    pub fn magnified(&self, output: &smithay::output::Output) -> Option<(Point<f64, Logical>, f64)> {
        let reduced = !self.access.magnifier_smooth || !self.animations_on();
        let (centre, factor) = self.magnifier.view(std::time::Instant::now(), reduced)?;
        let outputs: Vec<_> = self.space.outputs().filter_map(|o| Some((o, self.space.output_geometry(o)?.to_f64()))).collect();
        let areas: Vec<_> = outputs.iter().map(|(_, a)| *a).collect();
        let (on, area) = outputs.get(crate::magnify::nearest(&areas, centre)?)?;
        (*on == output).then(|| (crate::magnify::view_loc(*area, centre, factor), factor))
    }

    /// Where a finger that touched `at` on the screen is on the desktop, when the magnifier shows that screen larger: the
    /// finger is on the picture, which shows what lies `1 / zoom` as far from the view's corner. A mouse or a tablet
    /// moves the pointer to the point itself, which the view keeps where it is (`magnify::view_loc`).
    fn through_magnifier(&self, at: Point<f64, Logical>) -> Point<f64, Logical> {
        let output = self.space.outputs().find(|o| self.space.output_geometry(o).is_some_and(|g| g.to_f64().contains(at)));
        let Some((output, area)) = output.and_then(|o| Some((o, self.space.output_geometry(o)?.to_f64()))) else { return at };
        self.magnified(output).map_or(at, |(view, factor)| crate::magnify::behind(view, at - area.loc, factor))
    }

    /// Where a finger is on the desktop. A touch screen lies on one screen, when it can be told which: its points are
    /// taken onto that screen, through its turn. Otherwise it covers the whole desktop, as other absolute devices do.
    pub fn touch_location<B: InputBackend, E: AbsolutePositionEvent<B>>(&self, event: &E) -> Point<f64, Logical> {
        #[cfg(feature = "drm")]
        {
            let screen = self.touched_screen(&event.device().id());
            if let Some((output, geo)) = screen.and_then(|o| Some((o.clone(), self.space.output_geometry(&o)?))) {
                let turn = turn_of(&output);
                let panel = turn.transform_size(geo.size);
                let at = event.position_transformed(panel);
                return self.through_magnifier(crate::screens::desktop_point(turn, at, panel.to_f64()) + geo.loc.to_f64());
            }
        }
        self.through_magnifier(self.absolute_location(event))
    }

    /// The pointer moved by the person or a device: at an edge shared with another screen it may be held back
    /// (`[windows] edge_resistance`), except while a window is dragged or a program holds the pointer.
    pub fn pointer_moved_to(&mut self, to: Point<f64, Logical>, time: smithay::backend::input::InputTime) {
        let resistance = f64::from(self.config.windows.edge_resistance);
        let grabbed = self.seat.get_pointer().is_some_and(|p| p.is_grabbed());
        let free = grabbed || matches!(self.pointer_hold(to), Hold::Stays);
        let screens: Vec<(i32, i32, i32, i32)> = self.space.outputs().filter_map(|o| self.space.output_geometry(o)).map(|g| (g.loc.x, g.loc.y, g.size.w, g.size.h)).collect();
        let from = (self.pointer_location.x, self.pointer_location.y);
        let ((x, y), push) = crate::screens::resist_edge(&screens, from, (to.x, to.y), resistance, self.edge_push, free);
        self.edge_push = push;
        self.pointer_to((x, y).into(), time);
    }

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
        // only a real movement takes the magnifier's view: the pointer is also "moved" where it stands, after a panel closes
        let moved = location != self.pointer_location;
        self.pointer_location = location;
        if moved {
            self.magnifier.follow(location);
        }
        self.overview_motion(location);
        if let Some(icon) = self.drag_icon.as_mut().filter(|i| i.finger.is_none()) {
            icon.at = location;
        }
        let under = self.surface_under(location);
        let pointer = self.seat.get_pointer().unwrap();
        // a shake of the pointer finds it; a drag (a window dragged, shaken by its own rule) is not counted
        if !self.access.shake_pointer || pointer.is_grabbed() || self.buttons_down > 0 || self.lock.locked {
            self.pointer_shake.clear();
        } else if self.pointer_shake.push(std::time::Instant::now(), location.x) {
            self.locate.shook(std::time::Instant::now());
        }
        pointer.motion(self, under, &MotionEvent { location, serial: SERIAL_COUNTER.next_serial(), time });
        pointer.frame(self);
        self.start_pointer_hold();
        self.frame_motion(None, location);
        self.frame_cursor();
        // the cross while a window is picked for force close
        if self.close_pick && !self.lock.locked {
            self.cursor_status = CursorImageStatus::Named(CursorIcon::Crosshair);
        }
        self.window_menu_motion(location);
        self.desktop_menu_motion(location);
        self.maximise_hover();
        self.layout_motion(location);
    }

    /// Pushing the pointer into an outer corner does its `[corners]` action, once per visit. Only the mouse moving counts,
    /// not the compositor putting the pointer somewhere. Nothing happens while the screen is locked, a button is held, a
    /// grab moves something, a program is full screen or holds the pointer, or a panel of ours is open.
    fn corner_motion(&mut self, at: Point<f64, Logical>) {
        let screens: Vec<_> = self.space.outputs().filter_map(|o| self.space.output_geometry(o)).collect();
        let Some(spot) = self.corner_watch.enter(crate::corners::spot_at(at, &screens)) else { return };
        let grabbed = self.seat.get_pointer().is_some_and(|p| p.is_grabbed());
        let full = self.space.outputs().any(|o| self.fullscreen_on(o).is_some());
        let panel = self.choosing() || self.switcher.is_some() || self.overview.is_some() || self.displays.is_some() || self.layouts.is_some();
        if self.lock.locked || self.buttons_down > 0 || grabbed || full || panel || self.pointer_held() {
            return;
        }
        if let Some(action) = self.config.corners.get(spot).action() {
            self.end_key_move(true);
            self.close_window_menu();
            self.close_desktop_menu();
            self.act(action);
        }
    }

    pub fn process_input_event<I: InputBackend>(&mut self, event: InputEvent<I>) {
        // a touch screen switched off: its touches are dropped before anything hears of them, so they wake nothing and
        // do not count as a finger for the on-screen keyboard (the device is disabled too, where it can be)
        if self.touch.off
            && matches!(
                event,
                InputEvent::TouchDown { .. } | InputEvent::TouchMotion { .. } | InputEvent::TouchUp { .. } | InputEvent::TouchFrame { .. } | InputEvent::TouchCancel { .. }
            )
        {
            return;
        }
        self.note_input(&event);
        if !matches!(event, InputEvent::DeviceAdded { .. } | InputEvent::DeviceRemoved { .. } | InputEvent::SwitchToggle { .. }) {
            self.someone_is_here();
        }
        // a press ends a peek, also when the shell that asked for it is gone
        // the switcher's own peek stays while its keys are used: it ends it itself, when the choice moves or it closes
        if matches!(event, InputEvent::Keyboard { .. } | InputEvent::PointerButton { .. } | InputEvent::TouchDown { .. })
            && self.switcher.as_ref().is_none_or(|s| s.peeked().is_none())
        {
            self.peek = None;
        }
        if matches!(
            event,
            InputEvent::PointerMotion { .. } | InputEvent::PointerMotionAbsolute { .. } | InputEvent::PointerButton { .. } | InputEvent::PointerAxis { .. }
        ) {
            self.pointer_used();
        }
        // a key, a click, a finger or an unplugged device ends a swipe of ours
        if matches!(&event, InputEvent::Keyboard { event } if event.state() == KeyState::Pressed)
            || matches!(&event, InputEvent::PointerButton { event } if event.state() == ButtonState::Pressed)
            || matches!(event, InputEvent::TouchDown { .. } | InputEvent::DeviceRemoved { .. })
        {
            self.break_swipe();
        }
        if let InputEvent::DeviceRemoved { device } = &event {
            self.tablet.device_gone(&device.id());
            self.forget_gesture_device(&device.id());
            // a mouse unplugged has nothing to do with a finger on the screen
            if device.has_capability(DeviceCapability::Touch) {
                self.gesture.edge = None;
            }
        }
        match event {
            InputEvent::Keyboard { event } => {
                if event.state() == KeyState::Pressed {
                    self.key_pressed_for_pointer();
                }
                // the accessibility filters first; what passes them comes to `keyboard_key`
                self.physical_key(event.key_code(), event.state(), Event::time(&event));
            }
            InputEvent::PointerMotion { event } => self.mouse_moved_by(event.delta(), event.delta_unaccel(), event.time()),
            InputEvent::PointerMotionAbsolute { event } => {
                let to = self.absolute_location(&event);
                self.pointer_moved_to(to, event.time());
                self.corner_motion(self.pointer_location);
                self.hover_motion();
                if self.choosing() {
                    self.chooser_motion();
                }
            }
            InputEvent::PointerButton { event } => self.pointer_button(event.button_code(), event.state(), event.time()),
            InputEvent::PointerAxis { event } => {
                self.super_alone.spoil();
                self.locate.ctrl.spoil();
                self.keys_used();
                let source = event.source();
                // Super+Ctrl and the wheel: how much of the window under the pointer is seen through
                let notches = event.amount_v120(Axis::Vertical).map_or_else(|| event.amount(Axis::Vertical).unwrap_or(0.0) / 15.0, |v| v / 120.0);
                if self.opacity_wheel(notches) {
                    return;
                }
                // the overview's cube is turned by the wheel and by two fingers
                if self.browsing_cube() {
                    let amount = |axis| event.amount(axis).unwrap_or_else(|| event.amount_v120(axis).unwrap_or(0.0) * 15.0 / 120.0);
                    // over the side panel it scrolls the list, and the cube stays
                    if self.panel_scroll(amount(Axis::Vertical)) {
                        return;
                    }
                    self.cube_scroll(amount(Axis::Vertical) + amount(Axis::Horizontal));
                    return;
                }
                // a finger on a touchpad scrolls with the touchpad's speed, a wheel or a mouse with the mouse's
                let speed = if source == AxisSource::Finger { self.config.touchpad.scroll_speed } else { self.config.mouse.scroll_speed };
                let amount = |axis| event.amount(axis).unwrap_or_else(|| event.amount_v120(axis).unwrap_or(0.0) * 15.0 / 120.0);
                let mut frame = AxisFrame::new(event.time()).source(source);
                for axis in [Axis::Horizontal, Axis::Vertical] {
                    let value = amount(axis);
                    if value != 0.0 {
                        let (value, steps) = scaled_scroll(value, event.amount_v120(axis), speed);
                        frame = frame.value(axis, value);
                        if let Some(steps) = steps {
                            frame = frame.v120(axis, steps);
                        }
                    }
                    if source == AxisSource::Finger && event.amount(axis) == Some(0.0) {
                        frame = frame.stop(axis);
                    }
                }
                let pointer = self.seat.get_pointer().unwrap();
                self.tell_modifiers();
                pointer.axis(self, frame);
                pointer.frame(self);
            }
            InputEvent::TouchDown { event } => {
                self.keys_used();
                // a second finger ends the wait for a hold, and a slot used again is a new finger
                self.touch_hold.new_finger(event.slot());
                let location = self.touch_location(&event);
                let time = Event::time(&event);
                if !self.edge_touch_down(event.slot(), location, time) {
                    self.touch_down(event.slot(), location, time);
                }
            }
            InputEvent::TouchMotion { event } => {
                let location = self.touch_location(&event);
                if self.touch_hold.moved(event.slot(), location) {
                    return;
                }
                if self.edge_touch_motion(event.slot(), location, Event::time(&event)) {
                    return;
                }
                if self.choosing() {
                    self.colour_move(location, Some(event.slot()));
                    self.pick_move(location, Some(event.slot()));
                    return;
                }
                if self.browsing_cube() {
                    if !self.panel_finger_motion(event.slot(), location) {
                        self.cube_motion(location);
                    }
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
                self.desktop_menu_motion(location);
                self.desktop_hold_motion(event.slot(), location);
            }
            InputEvent::TouchUp { event } => {
                if self.edge_touch_up(event.slot()) {
                    return;
                }
                // a finger lifted from the overview's cube: where it last was is where it lifts
                if self.browsing_cube() {
                    if self.panel_finger_lift(event.slot()) {
                        return;
                    }
                    self.cube_lift();
                }
                // after the edge's: a tap held back there has only now been given to its program
                if self.touch_hold.lifted(event.slot()) {
                    return;
                }
                if self.choosing() {
                    self.colour_release(Some(event.slot()));
                    self.pick_done(Some(event.slot()));
                    return;
                }
                // a tap on the ground with every window minimised brings one back now: it did not when the finger landed
                if let Some(at) = self.desktop_hold_end(event.slot()) {
                    if self.space.elements().next().is_none() {
                        self.focus_at(at);
                    }
                }
                if let Some(at) = self.fingers.iter().find(|(slot, _)| *slot == event.slot()).map(|f| f.1) {
                    self.frame_release(Some(event.slot()), at);
                    self.window_menu_release(at, Some(event.slot()));
                    self.desktop_menu_release(at, Some(event.slot()));
                }
                self.fingers.retain(|(slot, _)| *slot != event.slot());
                let touch = self.seat.get_touch().unwrap();
                touch.up(self, &UpEvent { slot: event.slot(), serial: SERIAL_COUNTER.next_serial(), time: Event::time(&event) });
                touch.frame(self);
                // a tap is a click: it takes the latched modifiers
                if self.fingers.is_empty() {
                    self.click_done(Event::time(&event));
                }
            }
            InputEvent::TouchCancel { .. } => {
                self.gesture.edge = None;
                // the colour picker was following the finger: it closes, and nothing is taken
                if self.colour_picker.as_ref().is_some_and(|p| p.finger.is_some()) {
                    self.end_colour_pick();
                }
                self.pick_cancel_touch();
                self.panel_finger_cancel();
                self.touch_hold.all_gone();
                self.cancel_touches();
            }
            InputEvent::TouchFrame { .. } => {
                let touch = self.seat.get_touch().unwrap();
                touch.frame(self);
            }
            InputEvent::SwitchToggle { event } => {
                if event.switch() == Some(Switch::TabletMode) {
                    self.someone_is_here();
                    self.tablet.switched(event.device().id(), event.state() == SwitchState::On);
                }
                if event.switch() == Some(Switch::Lid) {
                    match event.state() {
                        SwitchState::On => self.lid_closed(),
                        SwitchState::Off => {
                            self.someone_is_here();
                            self.lid_opened();
                        }
                    }
                }
            }
            InputEvent::GestureSwipeBegin { event } => {
                if self.swipe_begin(event.device().id(), event.fingers()) {
                    return;
                }
                let pointer = self.seat.get_pointer().unwrap();
                pointer.gesture_swipe_begin(self, &SwipeBegin { serial: SERIAL_COUNTER.next_serial(), time: event.time(), fingers: event.fingers() });
            }
            InputEvent::GestureSwipeUpdate { event } => {
                let delta = event.delta();
                if self.swipe_update(&event.device().id(), event.time().millis(), delta.x, delta.y) {
                    return;
                }
                let pointer = self.seat.get_pointer().unwrap();
                pointer.gesture_swipe_update(self, &SwipeUpdate { time: event.time(), delta: event.delta() });
            }
            InputEvent::GestureSwipeEnd { event } => {
                if self.swipe_end(&event.device().id(), event.time().millis(), event.cancelled()) {
                    return;
                }
                let pointer = self.seat.get_pointer().unwrap();
                pointer.gesture_swipe_end(self, &SwipeEnd { serial: SERIAL_COUNTER.next_serial(), time: event.time(), cancelled: event.cancelled() });
            }
            InputEvent::GesturePinchBegin { event } => {
                let pointer = self.seat.get_pointer().unwrap();
                pointer.gesture_pinch_begin(self, &PinchBegin { serial: SERIAL_COUNTER.next_serial(), time: event.time(), fingers: event.fingers() });
            }
            InputEvent::GesturePinchUpdate { event } => {
                let pointer = self.seat.get_pointer().unwrap();
                let delta = event.delta();
                pointer.gesture_pinch_update(self, &PinchUpdate { time: event.time(), delta, scale: event.scale(), rotation: event.rotation() });
            }
            InputEvent::GesturePinchEnd { event } => {
                let pointer = self.seat.get_pointer().unwrap();
                pointer.gesture_pinch_end(self, &PinchEnd { serial: SERIAL_COUNTER.next_serial(), time: event.time(), cancelled: event.cancelled() });
            }
            InputEvent::GestureHoldBegin { event } => {
                let pointer = self.seat.get_pointer().unwrap();
                pointer.gesture_hold_begin(self, &HoldBegin { serial: SERIAL_COUNTER.next_serial(), time: event.time(), fingers: event.fingers() });
            }
            InputEvent::GestureHoldEnd { event } => {
                let pointer = self.seat.get_pointer().unwrap();
                pointer.gesture_hold_end(self, &HoldEnd { serial: SERIAL_COUNTER.next_serial(), time: event.time(), cancelled: event.cancelled() });
            }
            _ => {}
        }
    }

    /// A key that passed the accessibility filters: the shortcuts, then the programs.
    pub(crate) fn keyboard_key(&mut self, code: Keycode, key_state: KeyState, time: InputTime) {
        let serial = SERIAL_COUNTER.next_serial();
        let keyboard = self.seat.get_keyboard().unwrap();
        self.restore_keymap();
        // an input method may have taken hold of the keyboard again since the screen locked
        if self.lock.locked && keyboard.is_grabbed() {
            keyboard.unset_grab(self);
        }
        // Super let go alone opens the start menu; the key itself still goes to the program as before
        let mut super_alone = false;
        // Ctrl let go alone rings the pointer
        let mut ctrl_alone = false;
        // the switcher is switched to when the key that held it open is let go
        let mut switched = false;
        // a key that closes the snap layouts panel drops it inside the filter; the pointer is told after it
        let layouts_open = self.layouts.is_some();
        let shortcut = keyboard.input::<Shortcut, _>(self, code, key_state, serial, time, |state, mods, handle| {
            state.shift_held = mods.shift;
            let key = handle.modified_sym();
            if key.raw() == xkb::KEY_Control_L || key.raw() == xkb::KEY_Control_R {
                if key_state == KeyState::Pressed {
                    state.locate.ctrl.press();
                } else if state.locate.ctrl.release() && state.access.locate_pointer && !state.lock.locked && !state.shortcuts_inhibited() {
                    ctrl_alone = true;
                }
            } else if key_state == KeyState::Pressed {
                state.locate.ctrl.spoil();
            }
            if key.raw() == xkb::KEY_Super_L || key.raw() == xkb::KEY_Super_R {
                if key_state == KeyState::Pressed {
                    state.super_alone.press();
                } else if state.super_alone.release() && !state.lock.locked && !state.shortcuts_inhibited() && state.overview.is_none() {
                    super_alone = true;
                }
            } else if key_state == KeyState::Pressed {
                state.super_alone.spoil();
            }
            if key_state != KeyState::Pressed {
                // the key itself still goes to the program, which saw it go down
                if state.switcher.as_ref().is_some_and(|s| s.holds(key.raw())) {
                    switched = true;
                    return FilterResult::Forward;
                }
                if !state.suppressed_keys.remove(&code) {
                    return FilterResult::Forward;
                }
                let due = state.timed_keys.released(code).filter(|a| state.timed_may_act(*a));
                return FilterResult::Intercept(due.map_or(Shortcut::Nothing, Shortcut::Do));
            }
            let sym = handle.modified_sym();
            // any other key ends the wait for a release or a hold
            if !sym.is_modifier_key() {
                state.timed_keys.cancel();
            }
            // the letter on the key without Shift or Caps Lock
            let plain = handle.raw_latin_sym_or_raw_current_sym().unwrap_or(sym);
            // the machine's power button, before every panel, chooser and program that takes keys, and whatever modifiers
            // are held: logind is held off for it, so a press that got lost here would do nothing at all
            if plain == Keysym::XF86_PowerOff && state.config.action_for(&ModifiersState::default(), plain) == Some(Action::PowerButton) {
                state.suppressed_keys.insert(code);
                return FilterResult::Intercept(Shortcut::Do(Action::PowerButton));
            }
            // a window picked for force close: Escape gives the pick up, and that key goes no further
            if state.close_pick && !state.lock.locked && sym == Keysym::Escape {
                state.end_close_pick();
                state.suppressed_keys.insert(code);
                return FilterResult::Intercept(Shortcut::Nothing);
            }
            // mouse keys: the number pad moves and clicks, also on the lock screen and over our panels. A key that is a
            // shortcut stays one
            if state.access.mouse_keys && !(mods.ctrl && mods.alt) {
                if let Some(pad) = crate::access::mouse_key(sym.raw()) {
                    if state.config.action_for(mods, plain).or_else(|| state.config.action_for(mods, sym)).is_none() && state.config.timed_for(mods, plain) == (None, None) && state.config.timed_for(mods, sym) == (None, None) {
                        state.suppressed_keys.insert(code);
                        return FilterResult::Intercept(Shortcut::Pad(code.raw(), pad));
                    }
                }
            }
            // these two are always there, whatever the settings say
            // while locked only the consoles stay: everything else is for the lock program
            // (ending the session shows nothing, and is the way out when no lock program is left)
            let locked = state.lock.locked;
            // a program with the shortcuts off gets every key, except the console keys, Ctrl+Alt (quit) and the
            // key that locks; Super+Escape gives them back
            let console_key = (xkb::KEY_XF86Switch_VT_1..=xkb::KEY_XF86Switch_VT_12).contains(&sym.raw());
            let kept = crate::protocols::always_ours(console_key, mods.ctrl && mods.alt, state.config.action_for(mods, plain));
            // not while the overview is open: nothing is typed into a program then
            if !kept && state.overview.is_none() && state.shortcuts_inhibited() {
                if crate::protocols::gives_back(sym == Keysym::Escape, mods.logo) {
                    state.give_back_shortcuts();
                    state.suppressed_keys.insert(code);
                    return FilterResult::Intercept(Shortcut::Nothing);
                }
                return FilterResult::Forward;
            }
            // the count before a recording: the programs have the keys, and Escape gives the recording up
            if sym == Keysym::Escape && !locked && state.record.counting() {
                state.record_stop();
                state.suppressed_keys.insert(code);
                return FilterResult::Intercept(Shortcut::Nothing);
            }
            // while something is being chosen for a picture nothing is typed. While its delay counts the programs have the
            // keys again, and only Escape is ours: it stops the count. The key that locks, the console keys and Ctrl+Alt
            // stay what they are: a chooser left open must not stop the screen from being locked
            let counting_stopped = sym == Keysym::Escape && state.pick.as_ref().is_some_and(|p| p.counting());
            if (state.choosing() && !sym.is_modifier_key() && !kept) || counting_stopped {
                match sym {
                    _ if state.colour_picker.is_none() => state.pick_key(sym, mods.shift, mods.ctrl),
                    Keysym::Escape => state.end_colour_pick(),
                    Keysym::Return | Keysym::KP_Enter => state.colour_take(),
                    _ => {}
                }
                state.suppressed_keys.insert(code);
                return FilterResult::Intercept(Shortcut::Nothing);
            }
            // an open window menu takes the keys meant for programs
            if let Some(key) = (state.window_menu.is_some() || state.desktop_menu.open.is_some()).then(|| crate::frame::MenuKey::of(sym)).flatten() {
                if !mods.ctrl && !mods.alt && !mods.logo {
                    state.suppressed_keys.insert(code);
                    return FilterResult::Intercept(Shortcut::Menu(key));
                }
            }
            // the arrows, Enter and Escape of a window being moved or resized from the keyboard
            if let Some(key) = state.key_move.is_some().then(|| crate::keymove::Key::of(sym, mods.ctrl)).flatten() {
                if !mods.alt && !mods.logo {
                    state.suppressed_keys.insert(code);
                    return FilterResult::Intercept(Shortcut::Arrange(key));
                }
            }
            // the overview takes the keys: the arrows and Tab move the mark, Return and Delete act on it, and Escape or
            // Super+W leaves it. No other key goes to a program; a shortcut that is an action leaves it and goes on
            let pass = (xkb::KEY_XF86Switch_VT_1..=xkb::KEY_XF86Switch_VT_12).contains(&sym.raw()) || (mods.ctrl && mods.alt && sym == Keysym::BackSpace);
            if state.overview.is_some() && !pass && !sym.is_modifier_key() {
                state.suppressed_keys.insert(code);
                let action = state.config.action_for(mods, plain).or_else(|| state.config.action_for(mods, sym));
                if action == Some(Action::Overview) {
                    return FilterResult::Intercept(Shortcut::Overview(OverviewKey::Cancel));
                }
                if let Some(key) = OverviewKey::of(sym.raw(), mods.shift).filter(|_| !mods.ctrl && !mods.alt && !mods.logo) {
                    return FilterResult::Intercept(Shortcut::Overview(key));
                }
                // a desktop's name being typed takes the letters
                if let Some(c) = sym.key_char().filter(|_| !mods.ctrl && !mods.alt && !mods.logo) {
                    if state.overview_renaming() {
                        return FilterResult::Intercept(Shortcut::Overview(OverviewKey::Text(c)));
                    }
                }
                return FilterResult::Intercept(action.map_or(Shortcut::Nothing, |a| match a {
                    // the switcher as ever, held open by its key
                    Action::NextWindow => Shortcut::Open(Held::of(mods.alt, mods.logo), mods.shift),
                    Action::NextProgramWindow => Shortcut::OpenProgram(Held::of(mods.alt, mods.logo), mods.shift),
                    a => Shortcut::Do(a),
                }));
            }
            // the displays panel takes the keys as the switcher does; Super+P again gives up
            let console_keys = (xkb::KEY_XF86Switch_VT_1..=xkb::KEY_XF86Switch_VT_12).contains(&sym.raw()) || (mods.ctrl && mods.alt);
            if state.displays.is_some() && !console_keys && !sym.is_modifier_key() {
                state.suppressed_keys.insert(code);
                let unshifted = ModifiersState { shift: false, ..*mods };
                let again = || state.config.action_for(&unshifted, plain).filter(|a| *a == Action::Displays).map(|_| SwitcherKey::Cancel);
                let key = SwitcherKey::of(sym.raw(), mods.shift).or_else(again);
                return FilterResult::Intercept(key.map_or(Shortcut::Nothing, Shortcut::Display));
            }
            // the snap layouts panel takes the arrows, Tab, Enter and Escape; Super+Z again closes it; any other key
            // closes it and goes on as usual. One opened by resting the pointer takes no key from the program
            if state.layouts.is_some() && !console_keys && !sym.is_modifier_key() {
                let unshifted = ModifiersState { shift: false, ..*mods };
                let again = state.config.action_for(&unshifted, plain) == Some(Action::SnapLayouts);
                let by_key = state.layouts.as_ref().is_some_and(|p| p.by_key);
                let key = match again {
                    true => Some(SwitcherKey::Cancel),
                    false if !by_key => None,
                    false => SwitcherKey::of(sym.raw(), mods.shift).filter(|k| *k != SwitcherKey::Close).filter(|_| !mods.ctrl && !mods.alt && !mods.logo),
                };
                match key {
                    Some(key) => {
                        state.suppressed_keys.insert(code);
                        return FilterResult::Intercept(Shortcut::Layout(key));
                    }
                    None => {
                        state.layouts = None;
                        eprintln!("layouts: closed");
                    }
                }
            }
            // an open switcher takes the keys: Tab and the arrows choose, Escape gives up, and no program gets
            // them. Ctrl+Alt combinations and the console keys still work as they do.
            // a switcher that stays open lets another shortcut act, and goes: it is not left swallowing Super+L
            let stays = state.switcher.as_ref().is_some_and(|s| s.stays());
            if stays && !sym.is_modifier_key() && !crate::frame::own_of_staying(sym.raw(), mods.shift, mods.logo) {
                let acts = state.config.action_for(mods, plain).or_else(|| state.config.action_for(mods, sym));
                if acts.is_some_and(|a| !matches!(a, Action::NextWindow | Action::NextProgramWindow | Action::StickySwitcher)) {
                    state.close_switcher();
                }
            }
            // its own keys may still be held, or be held again: Tab with Ctrl+Alt steps it
            let tab = matches!(sym, Keysym::Tab | Keysym::ISO_Left_Tab);
            let console = (xkb::KEY_XF86Switch_VT_1..=xkb::KEY_XF86Switch_VT_12).contains(&sym.raw()) || (mods.ctrl && mods.alt && !(stays && tab));
            // snap assist takes only its own keys; any other key or shortcut closes it, and goes on as usual
            // (Ctrl+Alt shortcuts and the console keys are "any other": they close it too)
            if state.switcher.as_ref().is_some_and(|s| s.snap_offer().is_some()) && !sym.is_modifier_key() {
                // Delete closes a window in the panel only; snap assist leaves it to the program
                let own = SwitcherKey::of(sym.raw(), mods.shift).filter(|_| !mods.ctrl && !mods.alt && !mods.logo).filter(|k| *k != SwitcherKey::Close);
                match own {
                    Some(key) => {
                        state.suppressed_keys.insert(code);
                        return FilterResult::Intercept(Shortcut::Switcher(key));
                    }
                    None => state.close_snap_assist(),
                }
            }
            if state.switcher.is_some() && !console && !sym.is_modifier_key() {
                state.suppressed_keys.insert(code);
                // Alt+` again steps on, as Tab does
                let unshifted = ModifiersState { shift: false, ..*mods };
                let again = || state.config.action_for(&unshifted, plain).and_then(|a| SwitcherKey::again(a, mods.shift));
                let key = SwitcherKey::of(sym.raw(), mods.shift).or_else(again);
                return FilterResult::Intercept(key.map_or(Shortcut::Nothing, Shortcut::Switcher));
            }
            let action = if mods.ctrl && mods.alt && sym == Keysym::BackSpace && (!locked || state.lock_is_orphaned()) {
                Some(Shortcut::Quit)
            } else if (xkb::KEY_XF86Switch_VT_1..=xkb::KEY_XF86Switch_VT_12).contains(&sym.raw()) {
                Some(Shortcut::SwitchVt((sym.raw() - xkb::KEY_XF86Switch_VT_1 + 1) as i32))
            } else {
                let action = state.config.action_for(mods, plain).or_else(|| state.config.action_for(mods, sym));
                let held = Held::of(mods.alt, mods.logo);
                action.filter(|a| !locked || a.works_locked()).map(|a| match a {
                    Action::NextWindow => Shortcut::Open(held, mods.shift),
                    Action::NextProgramWindow => Shortcut::OpenProgram(held, mods.shift),
                    _ => Shortcut::Do(a),
                })
            };
            // a shortcut that waits for the key to be let go or held; a plain one of the same keys then waits with it
            let (hold, release) = match state.config.timed_for(mods, plain) {
                (None, None) => state.config.timed_for(mods, sym),
                found => found,
            };
            let may = |a: &Action| !locked || a.works_locked();
            let (hold, release) = (hold.filter(may), release.filter(may));
            let console_or_quit = matches!(action, Some(Shortcut::Quit | Shortcut::SwitchVt(_)));
            if (hold.is_some() || release.is_some()) && !console_or_quit && !state.shortcuts_inhibited() {
                let bound = state.config.action_for(mods, plain).or_else(|| state.config.action_for(mods, sym)).filter(may);
                state.suppressed_keys.insert(code);
                let press = state.timed_keys.pressed(code, hold, release, bound);
                return FilterResult::Intercept(Shortcut::Timed(press, hold.is_some()));
            }
            match action {
                Some(action) => {
                    state.suppressed_keys.insert(code);
                    FilterResult::Intercept(action)
                }
                // other keys are not typed into the window behind a menu (modifiers are no harm)
                None if (state.window_menu.is_some() || state.desktop_menu.open.is_some() || state.key_move.is_some()) && !sym.is_modifier_key() => {
                    state.suppressed_keys.insert(code);
                    FilterResult::Intercept(Shortcut::Nothing)
                }
                None => {
                    // a key typed on a real keyboard takes away a keyboard that came for a finger (`text_field`);
                    // a modifier alone, or a key of a shortcut, types nothing
                    if !sym.is_modifier_key() {
                        state.text_input.last_input = crate::text_field::Input::Key;
                    }
                    FilterResult::Forward
                }
            }
        });
        // also when a key is let go: that is when Caps Lock and Num Lock go off
        self.name_lock_keys();
        if layouts_open && self.layouts.is_none() && !self.lock.locked {
            self.pointer_to(self.pointer_location, smithay::backend::input::InputTime::now());
        }
        if ctrl_alone {
            // hidden while typing or after a rest: it is shown, or the ring would close on nothing
            self.pointer_used();
            self.locate.start_closing(std::time::Instant::now());
        }
        if super_alone {
            self.close_snap_assist();
            if self.switcher.as_ref().is_some_and(|s| s.stays()) {
                self.close_switcher();
            }
            self.close_desktop_menu();
            self.act(Action::StartMenu);
        }
        if switched {
            self.finish_switcher();
        }
        match shortcut {
            Some(Shortcut::Quit) => self.loop_signal.stop(),
            Some(Shortcut::SwitchVt(n)) => {
                // the held keys are let go on the other console and never here
                self.let_go_of_keys();
                self.drop_gesture();
                self.close_switcher();
                self.close_overview();
                self.super_alone = Default::default();
                if let Some(change) = self.change_vt.as_mut() {
                    change(n);
                }
            }
            Some(Shortcut::Do(action)) => {
                self.do_shortcut(action);
                if key_state == KeyState::Pressed && action.repeats_when_held() {
                    self.repeat_while_held(code, action);
                }
            }
            Some(Shortcut::Timed(press, can_hold)) => {
                if can_hold {
                    self.wait_for_hold(press);
                }
            }
            Some(Shortcut::Menu(key)) => {
                if self.desktop_menu.open.is_some() {
                    self.desktop_menu_key(key);
                } else {
                    self.window_menu_key(key);
                }
            }
            Some(Shortcut::Arrange(key)) => self.key_move_key(key),
            Some(Shortcut::Open(held, backward)) => {
                self.close_overview();
                self.open_switcher(held, backward);
            }
            Some(Shortcut::OpenProgram(held, backward)) => {
                self.close_overview();
                self.open_program_switcher(held, backward);
            }
            Some(Shortcut::Switcher(key)) => self.switcher_key(key),
            Some(Shortcut::Display(key)) => self.display_key(key),
            Some(Shortcut::Layout(key)) => self.layout_key(key),
            Some(Shortcut::Overview(key)) => self.overview_key(key),
            Some(Shortcut::Pad(code, key)) => self.pad_key(code, key),
            Some(Shortcut::Nothing) | None => {}
        }
    }

    /// A shortcut's action, with what is open closed first.
    fn do_shortcut(&mut self, action: Action) {
        // a shortcut that acts leaves the overview; the volume, screen, picture and magnifier keys do not
        if action != Action::Overview && action != Action::Screenshot && action.media().is_none() && !action.view_only() && !action.touchpad() {
            self.close_overview();
        }
        // any other shortcut closes the menu first; its own shortcut closes it and stops there. The
        // magnifier and the filter only change how things look: they are for reading what is open
        if !action.view_only() {
            self.end_key_move(true);
        }
        let had_menu = !action.view_only() && (self.close_window_menu() | self.close_desktop_menu());
        if !(had_menu && action == Action::WindowMenu) {
            self.act(action);
        }
    }

    /// A release or hold shortcut acts later than its keys went down: not if the screen has locked since, a program has
    /// taken the shortcuts, or a panel or chooser that takes the keys has opened.
    fn timed_may_act(&self, action: Action) -> bool {
        (!self.lock.locked || action.works_locked())
            && !self.shortcuts_inhibited()
            && !self.choosing()
            && self.overview.is_none()
            && self.switcher.is_none()
            && self.displays.is_none()
    }

    /// A level key that stays down goes on stepping: after the keyboard's delay, then ten times a second (each step
    /// starts a program, so not at the typing rate). `repeat_rate = 0` turns it off, as for typing.
    fn repeat_while_held(&mut self, code: smithay::backend::input::Keycode, action: Action) {
        self.key_repeat += 1;
        let mine = self.key_repeat;
        if self.config.keyboard.repeat_rate == 0 {
            return;
        }
        let wait = self.config.keyboard.repeat_delay.max(350);
        let timer = Timer::from_duration(std::time::Duration::from_millis(u64::from(wait.unsigned_abs())));
        let added = self.handle.insert_source(timer, move |_, _, state| {
            // a key that was let go is no longer among the ones taken
            let held = state.key_repeat == mine && state.suppressed_keys.contains(&code);
            if !held || (state.lock.locked && !action.works_locked()) {
                return TimeoutAction::Drop;
            }
            state.do_shortcut(action);
            TimeoutAction::ToDuration(std::time::Duration::from_millis(100))
        });
        if let Err(e) = added {
            eprintln!("zohara-session: a held key cannot be repeated: {e}");
        }
    }

    fn wait_for_hold(&mut self, press: u64) {
        let timer = Timer::from_duration(crate::timed_keys::HELD);
        let added = self.handle.insert_source(timer, move |_, _, state| {
            if let Some(action) = state.timed_keys.held(press).filter(|a| state.timed_may_act(*a)) {
                state.do_shortcut(action);
            }
            TimeoutAction::Drop
        });
        if let Err(e) = added {
            eprintln!("zohara-session: a held shortcut cannot be timed: {e}");
        }
    }

    /// The pointer moved by this much: a mouse, a touchpad or mouse keys.
    pub(crate) fn mouse_moved_by(&mut self, delta: Point<f64, Logical>, delta_unaccel: Point<f64, Logical>, time: InputTime) {
        // how far the mouse moved, also for a program that holds the pointer still
        let under = self.surface_under(self.pointer_location);
        let pointer = self.seat.get_pointer().unwrap();
        pointer.relative_motion(self, under, &RelativeMotionEvent { delta, delta_unaccel, time });
        let to = self.pointer_location + delta;
        self.pointer_moved_to(to, time);
        self.corner_motion(self.pointer_location);
        self.hover_motion();
        if self.choosing() {
            self.chooser_motion();
        }
    }

    /// The wheel turned `notches` with Super and Ctrl held over a window: it is seen through more, or less, never under a
    /// fifth. True when the scroll was for this, and no program gets it.
    fn opacity_wheel(&mut self, notches: f64) -> bool {
        let held = self.seat.get_keyboard().map(|k| k.modifier_state()).is_some_and(|m| m.logo && m.ctrl && !m.alt && !m.shift);
        if !held || self.lock.locked || self.choosing() || self.overview.is_some() || self.shortcuts_inhibited() {
            return false;
        }
        // a full-screen window is drawn solid whatever it is set to: the scroll is left to it
        let Some(window) = self.window_at(self.pointer_location).filter(|w| windows::mode(w) != windows::Mode::Fullscreen) else { return false };
        if notches != 0.0 {
            windows::set_opacity(&window, windows::wheeled(windows::opacity_of(&window), notches));
        }
        true
    }

    /// The pointer moved while the chooser or the colour picker is open.
    fn chooser_motion(&mut self) {
        if self.colour_picker.is_some() {
            self.colour_move(self.pointer_location, None);
        } else {
            self.pick_move(self.pointer_location, None);
            self.pick_cursor();
        }
    }

    /// A button of a mouse or of mouse keys, with what sticky keys holds for it.
    pub(crate) fn pointer_button(&mut self, code: u32, button_state: ButtonState, time: InputTime) {
        self.keys_used();
        if button_state == ButtonState::Pressed {
            self.record_click(self.pointer_location);
        }
        self.button_at_pointer(code, button_state, time);
        if button_state == ButtonState::Released && self.buttons_down == 0 {
            self.click_done(time);
        }
    }

    fn button_at_pointer(&mut self, code: u32, button_state: ButtonState, time: InputTime) {
        self.super_alone.spoil();
        self.locate.ctrl.spoil();
        self.end_key_move(true);
        let pointer = self.seat.get_pointer().unwrap();
        let serial = SERIAL_COUNTER.next_serial();
        match button_state {
            ButtonState::Pressed => self.buttons_down += 1,
            ButtonState::Released => self.buttons_down = self.buttons_down.saturating_sub(1),
        }
        // the overview takes the buttons while it is open: a click chooses, closes or moves, and one on nothing leaves it
        if self.overview_button(code, button_state == ButtonState::Pressed) {
            return;
        }
        // a window picked for force close takes the buttons: no program hears them
        if self.close_pick_button(code, button_state == ButtonState::Pressed) {
            return;
        }
        // the window switcher takes the clicks while it is open
        if self.switcher_button(code, button_state == ButtonState::Pressed) {
            return;
        }
        // the displays panel takes the clicks while it is open
        if self.display_button(code, button_state == ButtonState::Pressed) {
            return;
        }
        // the snap layouts panel takes its clicks; a click elsewhere closes it and counts as usual
        if self.layout_button(code, button_state == ButtonState::Pressed) {
            return;
        }
        // choosing a part of the screen: the buttons are for that and reach no program
        if self.colour_picker.is_some() {
            match (button_state, code) {
                (ButtonState::Pressed, BTN_LEFT) => self.colour_press(self.pointer_location, None),
                (ButtonState::Pressed, _) => self.end_colour_pick(),
                (ButtonState::Released, BTN_LEFT) => self.colour_release(None),
                _ => {}
            }
            return;
        }
        if self.choosing() {
            match (button_state, code) {
                (ButtonState::Pressed, BTN_LEFT) => self.pick_begin(self.pointer_location, None),
                (ButtonState::Pressed, _) => self.end_pick(),
                (ButtonState::Released, BTN_LEFT) => self.pick_done(None),
                _ => {}
            }
            return;
        }
        // the desktop menu takes the presses on it; a press elsewhere closes it and goes no further
        if button_state == ButtonState::Pressed && self.desktop_menu.open.is_some() {
            if !self.desktop_menu_press(self.pointer_location, None) {
                self.close_desktop_menu();
                self.swallowed_button = Some(code);
            }
            return;
        }
        let mut in_menu = false;
        if button_state == ButtonState::Pressed {
            // what is under the pointer may have appeared or moved since the mouse last did, or the mouse may
            // not have moved at all yet
            if !pointer.is_grabbed() {
                self.pointer_to(self.pointer_location, time);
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
                // with everything minimised a press on empty ground brings a window back, over the place where the
                // desktop menu is asked for: a right press for the menu does not
                let for_menu = code == BTN_RIGHT && self.config.windows.desktop_menu() && self.space.elements().next().is_none() && self.hit(at).is_none();
                if !for_menu {
                    self.focus_at(at);
                }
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
        // a middle click on a maximise button stretches its window up and down, a right click across
        let stretch = (button_state == ButtonState::Pressed && !in_menu && !pointer.is_grabbed() && (code == BTN_MIDDLE || code == BTN_RIGHT))
            .then(|| self.maximise_at(self.pointer_location))
            .flatten();
        // the right button on a title bar opens its menu, but not on a maximise button
        let open = (button_state == ButtonState::Pressed && code == BTN_RIGHT && !held && !in_menu && !pointer.is_grabbed())
            .then(|| self.title_at(self.pointer_location))
            .flatten()
            .filter(|_| stretch.is_none());
        // a right button on bare wallpaper: its release opens the desktop menu
        if code == BTN_RIGHT && button_state == ButtonState::Pressed {
            self.desktop_menu_right_down(self.pointer_location, pointer.is_grabbed() || held);
        }
        self.tell_modifiers();
        pointer.button(self, &ButtonEvent { button: code, state: button_state, serial, time: time });
        pointer.frame(self);
        if let Some(window) = open {
            self.open_window_menu(window, self.pointer_location);
        }
        if button_state == ButtonState::Released && code == BTN_RIGHT {
            self.desktop_menu_right_up(self.pointer_location);
        }
        if let Some(window) = stretch {
            let axis = if code == BTN_MIDDLE { Stretch::Vertical } else { Stretch::Horizontal };
            self.stretch_window(&window, axis);
        }
        if button_state == ButtonState::Released {
            self.window_menu_release(self.pointer_location, None);
            self.desktop_menu_release(self.pointer_location, None);
            if code == BTN_LEFT {
                self.frame_release(None, self.pointer_location);
                self.frame_cursor();
            }
        }
    }

    /// A finger put down, for whatever is under it.
    pub(crate) fn touch_down(&mut self, slot: TouchSlot, location: Point<f64, Logical>, time: InputTime) {
        self.record_click(location);
        self.end_key_move(true);
        // where a finger lands on the on-screen keyboard is what is typed: never logged while a password is in focus
        if std::env::var_os("ZOHARA_DEBUG").is_some() && !self.text_input.secret() {
            eprintln!("zohara-session: touch down at {location:?} (desktop {:?})", self.bounds());
        }
        if self.colour_picker.is_some() {
            self.colour_press(location, Some(slot));
            return;
        }
        if self.choosing() {
            self.pick_begin(location, Some(slot));
            return;
        }
        // the overview takes every finger: a tap does what a click does
        if self.overview_touch(slot, location) {
            return;
        }
        // a window picked for force close takes the finger
        if self.close_pick_touch(location) {
            return;
        }
        // snap assist takes a tap on its panel; the program never hears of that finger
        if self.switcher_touch(location) {
            return;
        }
        // the displays panel takes a finger on it, and any other while it is open
        if self.display_touch(location) {
            return;
        }
        // and a tap on its panel
        if self.layout_touch(location) {
            return;
        }
        // what is under the finger now: a window that this very tap brings back must not receive it
        let first = !self.seat.get_touch().unwrap().is_grabbed();
        // the window menu takes the first finger on it; a finger elsewhere closes it and counts as usual
        let mut in_menu = false;
        if first && self.window_menu.is_some() {
            in_menu = self.window_menu_press(location, Some(slot));
            if !in_menu {
                self.close_window_menu();
            }
        }
        // a finger outside an open menu closes it
        // (one on the on-screen keyboard is typing into the menu's text field)
        if first && self.popup_grab.is_some() && !self.surface_under(location).is_some_and(|(s, _)| self.in_popup(&s) || self.on_keyboard(&s)) {
            self.dismiss_popups();
        }
        // the desktop menu takes the finger on it; a finger elsewhere closes it and goes no further
        if self.desktop_menu.open.is_some() {
            if !self.desktop_menu_press(location, Some(slot)) {
                self.close_desktop_menu();
                return;
            }
            in_menu = true;
        }
        let under = self.surface_under(location);
        // one finger alone on bare wallpaper may hold the desktop menu open; a second finger cancels that
        let mut holding = false;
        if !self.fingers.is_empty() {
            self.desktop_hold_cancel();
        } else if !in_menu && !self.lock.locked && self.config.windows.desktop_menu() && self.hit(location).is_none() {
            self.desktop_hold_start(slot, location);
            holding = true;
        }
        self.fingers.retain(|(s, _)| *s != slot);
        self.fingers.push((slot, location));
        // only the first finger moves the focus: later ones belong to the same gesture
        // (with every window minimised the ground brings one back, over the menu being asked for: only a tap does that,
        // when it lifts)
        let waits = holding && self.space.elements().next().is_none();
        if first && !in_menu && !waits && !self.seat.get_keyboard().unwrap().is_grabbed() {
            self.focus_at(location);
        }
        let touch = self.seat.get_touch().unwrap();
        touch.down(self, under, &DownEvent { slot, location, serial: SERIAL_COUNTER.next_serial(), time });
        touch.frame(self);
        if first && !in_menu {
            self.touch_hold_start(slot, location);
            if let Some((window, part)) = self.frame_at(location) {
                self.frame_press(window, part, location, Some(slot));
            }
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

    /// Names Caps Lock, Num Lock and the layout when the last key changed one of them. The state is kept on the lock
    /// screen too, but nothing is said there.
    pub(crate) fn name_lock_keys(&mut self) {
        let Some(keyboard) = self.seat.get_keyboard() else { return };
        let mods = keyboard.modifier_state();
        let Some((layouts, _, layout)) = self.layout_in_use() else { return };
        let now = crate::key_hints::Seen { caps: mods.caps_lock, num: mods.num_lock, layout, layouts };
        let before = self.key_seen.replace(now.clone());
        if self.lock.locked {
            return;
        }
        for notice in crate::key_hints::changes(before.as_ref(), &now) {
            if notice.wanted(&self.config.notices) {
                self.spawn(&notice.command());
            }
        }
    }

    /// The touchpad key. Without a touchpad nothing happens and nothing is said.
    fn set_touchpad_off(&mut self, off: bool) {
        #[cfg(feature = "drm")]
        if self.has_touchpad() {
            self.touchpad_off = off;
            self.configure_devices();
            if self.config.notices.touchpad && !self.lock.locked {
                self.spawn(&format!("exec zohara-shell --notice touchpad {}", if off { "off" } else { "on" }));
            }
        }
        #[cfg(not(feature = "drm"))]
        let _ = off;
    }

    pub(crate) fn act(&mut self, action: Action) {
        match action {
            Action::Lock => self.start_locker(),
            Action::NightLight => self.night_switched = Some(!self.night_wanted_now()),
            Action::VolumeUp
            | Action::VolumeDown
            | Action::VolumeMute
            | Action::MicMute
            | Action::BrightnessUp
            | Action::BrightnessDown
            | Action::VolumeUpFine
            | Action::VolumeDownFine
            | Action::BrightnessUpFine
            | Action::BrightnessDownFine
            | Action::KeyboardLightUp
            | Action::KeyboardLightDown
            | Action::KeyboardLightToggle
            | Action::MediaPlayPause
            | Action::MediaPause
            | Action::MediaNext
            | Action::MediaPrevious
            | Action::MediaStop => {
                if let Some(what) = action.media() {
                    let quiet = if self.config.notices.after(action) { "" } else { " --quiet" };
                    self.spawn(&format!("exec zohara-shell --media {what}{quiet}"));
                }
            }
            Action::TouchpadToggle => self.set_touchpad_off(!self.touchpad_off),
            Action::TouchpadOn => self.set_touchpad_off(false),
            Action::TouchpadOff => self.set_touchpad_off(true),
            Action::TouchscreenToggle => self.set_touchscreen(None),
            Action::RotationLock => self.set_rotation_lock(None),
            Action::NextLayout => self.next_layout(),
            Action::WindowMenu => self.window_menu_by_key(),
            // the shell's own start menu, asked through its socket
            Action::StartMenu => self.spawn("exec zohara-shell --toggle start-menu"),
            Action::QuickSettings => self.spawn("exec zohara-shell --toggle quick-settings"),
            Action::OnScreenKeyboard => self.spawn("exec zohara-shell --toggle keyboard"),
            Action::Accessibility => self.spawn("exec zohara-shell --toggle accessibility"),
            Action::Taskbar(n) => self.spawn(&format!("exec zohara-shell --taskbar {}", n + 1)),
            Action::PowerMenu => self.spawn("exec zohara-shell --toggle power-menu"),
            Action::TaskbarKeys => self.spawn("exec zohara-shell --toggle taskbar-keys"),
            Action::TrayKeys => self.spawn("exec zohara-shell --toggle tray-keys"),
            Action::PowerButton => self.power_button(),
            Action::Notifications => self.spawn("exec zohara-shell --toggle notifications"),
            Action::Clipboard => self.spawn("exec zohara-shell --toggle clipboard"),
            Action::Emoji => self.spawn("exec zohara-shell --toggle emoji"),
            Action::Shortcuts => self.spawn("exec zohara-shell --toggle shortcuts"),
            Action::Wallpaper => self.spawn("exec zohara-shell --wallpaper"),
            Action::Displays => self.open_displays(),
            Action::SnapLayouts => self.snap_layouts_by_key(),
            Action::Overview => self.toggle_overview(),
            Action::StickySwitcher => self.open_sticky_switcher(),
            Action::ForceClose => self.start_close_pick(),
            Action::MagnifyIn => {
                // the first step aims the view at the pointer; later steps keep it where it is
                if !self.magnifier.on() {
                    self.magnifier.follow(self.pointer_location);
                }
                self.magnifier.zoom_in();
            }
            Action::MagnifyOut => self.magnifier.zoom_out(),
            Action::MagnifyReset => self.magnifier.reset(),
            Action::ColourFilter => self.colour_filter.set(self.colour_filter.get().next()),
            Action::Terminal => {
                let terminal = self.terminal();
                self.spawn(&terminal);
            }
            Action::NextWindow => self.next_window(),
            Action::NextProgramWindow => self.open_program_switcher(None, false),
            Action::ShowDesktop => self.show_desktop(),
            // the user's home, in whichever file manager opens folders
            Action::Files => {
                self.spawn("exec xdg-open \"$HOME\"");
            }
            Action::Run => {
                self.spawn("exec zohara-shell --run");
            }
            // it pastes what was said through ydotool, whose service is started here if nothing did
            Action::VoiceTyping => {
                self.spawn("systemctl --user start ydotool.service >/dev/null 2>&1; exec zohara-settings --dictate");
            }
            Action::DesktopLeft => self.switch_desktop_towards(desktops::beside(self.desktop, true, self.layout.count()), Some(false)),
            Action::DesktopRight => self.switch_desktop_towards(desktops::beside(self.desktop, false, self.layout.count()), Some(true)),
            Action::NewDesktop => self.new_desktop(),
            Action::CloseDesktop => self.close_desktop(),
            Action::Desktop(n) => self.switch_desktop(usize::from(n)),
            Action::LastDesktop => {
                if let Some(to) = desktops::back_to(self.last_desktop, self.desktop, self.layout.count()) {
                    self.switch_desktop(to);
                }
            }
            Action::ScreenshotArea => self.start_pick(),
            Action::Record => self.record_key(),
            Action::RecordScreen => self.record_screen_key(),
            Action::ReplaySave => self.replay_save(),
            Action::ReplayToggle => self.set_replay(None),
            Action::PickColour => self.start_colour_pick(),
            Action::ScreenshotWindow => self.screenshot_window(),
            Action::Screenshot => self.take_screenshot(&crate::shots::Shot::Screen),
            Action::Close
            | Action::Maximise
            | Action::Lower
            | Action::Minimise
            | Action::Fullscreen
            | Action::MaximiseVertical
            | Action::MaximiseHorizontal
            | Action::SnapLeft
            | Action::SnapRight
            | Action::ScreenLeft
            | Action::ScreenRight
            | Action::KeepAbove
            | Action::KeepBelow
            | Action::AllDesktops
            | Action::MoveWindow
            | Action::ResizeWindow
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
        self.desktop_hold_cancel();
        self.touch_hold.cancel();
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
            (Action::KeepAbove, _) => self.set_above(window, !windows::is_above(window)),
            (Action::KeepBelow, _) => self.set_below(window, !windows::is_below(window)),
            (Action::AllDesktops, _) => self.set_on_all_desktops(window, !windows::is_sticky(window)),
            (Action::MoveWindow, _) => self.start_key_move(window, keymove::Kind::Move),
            (Action::ResizeWindow, _) => self.start_key_move(window, keymove::Kind::Resize),
            (Action::ScreenLeft, _) => self.move_to_screen(window, true),
            (Action::ScreenRight, _) => self.move_to_screen(window, false),
            (Action::ToDesktop(n), _) => self.send_to_desktop(window, usize::from(n), false),
            (Action::CarryLeft, _) => self.send_to_desktop(window, desktops::beside(self.desktop, true, self.layout.count()), true),
            (Action::CarryRight, _) => self.send_to_desktop(window, desktops::beside(self.desktop, false, self.layout.count()), true),
            (Action::Close, _) => windows::close(window),
            (Action::MaximiseVertical, _) => self.stretch_window(window, Stretch::Vertical),
            (Action::MaximiseHorizontal, _) => self.stretch_window(window, Stretch::Horizontal),
            (Action::Maximise, Mode::Maximized) => self.unmaximize(window),
            (Action::Maximise, Mode::Normal) | (Action::Maximise, Mode::Columns(_)) => self.maximize(window),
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
            (Action::Lower, Mode::Columns(_)) => self.unsnap(window),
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
                    self.give_keyboard(Some(layer.wl_surface().clone()));
                } else if matches!(layer.layer(), Layer::Background | Layer::Bottom) {
                    self.focus_ground();
                }
            }
            None => self.focus_ground(),
        }
    }
}

/// The scroll amount and the wheel steps (in 120ths of a notch) sent to programs, both scaled by the speed
/// the person chose, so one notch is the same number of steps and amount at any speed.
fn scaled_scroll(amount: f64, steps: Option<f64>, speed: f64) -> (f64, Option<i32>) {
    (amount * speed, steps.map(|s| (s * speed).round() as i32))
}

#[cfg(test)]
mod tests {
    use super::scaled_scroll;

    #[test]
    fn speed_one_changes_nothing() {
        assert_eq!(scaled_scroll(15.0, Some(120.0), 1.0), (15.0, Some(120)));
        assert_eq!(scaled_scroll(-2.5, None, 1.0), (-2.5, None));
    }

    #[test]
    fn amount_and_steps_scale_together() {
        for speed in [0.1, 0.5, 2.0, 10.0] {
            let (value, steps) = scaled_scroll(15.0, Some(120.0), speed);
            assert_eq!(steps, Some((120.0 * speed).round() as i32));
            assert!((value - 15.0 * speed).abs() < 1e-9);
        }
        assert_eq!(scaled_scroll(15.0, Some(-120.0), 2.0), (30.0, Some(-240)));
        assert_eq!(scaled_scroll(15.0, Some(120.0), 0.5), (7.5, Some(60)));
    }

    #[test]
    fn a_smooth_scroll_has_no_steps() {
        assert_eq!(scaled_scroll(4.0, None, 3.0), (12.0, None));
    }
}
