//! The sharing and recording signs over everything, for when the taskbar's own cannot be seen: a window fills a screen,
//! or another program's surface lies over one, or no bar with them stays. Neither a share nor a recording must go on unseen. It takes no key, only the clicks on its
//! buttons, and the compositor leaves it out of what is shared and recorded.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk4::{Application, ApplicationWindow, Box as GtkBox, Orientation, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use shell_model::{
    preset::{BarConfig, record_sign_seen, share_sign_seen},
    share::SIGN_NAMESPACE,
};
use shell_parts::{
    recording::Signs,
    sharing::{Sign, watch},
};

use crate::SurfaceEventCallback;

pub struct ShareSign {
    win: ApplicationWindow,
    sign: Sign,
    recording: Signs,
    bars: RefCell<Vec<BarConfig>>,
    fullscreen: Cell<bool>,
    on_event: Option<SurfaceEventCallback>,
}

impl ShareSign {
    pub fn new(app: &Application, bars: &[BarConfig], on_event: Option<SurfaceEventCallback>) -> Rc<Self> {
        let win = ApplicationWindow::builder().application(app).build();
        win.init_layer_shell();
        win.set_namespace(Some(SIGN_NAMESPACE));
        win.set_layer(Layer::Overlay);
        win.set_anchor(Edge::Top, true);
        // below the privacy dot, which may show at the same place
        win.set_margin(Edge::Top, 34);
        win.set_exclusive_zone(-1);
        win.set_keyboard_mode(KeyboardMode::None);
        win.add_css_class("zohara-sharing-window");
        let css = crate::panel::provider();
        css.load_from_string("window.zohara-sharing-window { background: transparent; }");
        let mut sign = Sign::new(false, 16);
        sign.keep_whole();
        let recording = Signs::new(false, 16);
        sign.root.set_visible(false);
        recording.root.set_visible(false);
        let row = GtkBox::new(Orientation::Horizontal, 0);
        row.append(&sign.root);
        row.append(&recording.root);
        win.set_child(Some(&row));
        let this = Rc::new(Self { win, sign, recording, bars: RefCell::new(bars.to_vec()), fullscreen: Cell::new(false), on_event });
        let weak = Rc::downgrade(&this);
        this.sign.stop.connect_clicked(move |_| {
            let Some(this) = weak.upgrade() else { return };
            if shell_services::control::share_stop() {
                this.show_sharing(false);
                this.log("sharing-sign:stop");
            }
        });
        let weak = Rc::downgrade(&this);
        let say = this.sign.sayer();
        watch(move |text| {
            let Some(this) = weak.upgrade() else { return false };
            if let Some(text) = text {
                say(text);
            }
            this.show_sharing(text.is_some() && !share_sign_seen(&this.bars.borrow(), this.covered()));
            true
        });
        let weak = Rc::downgrade(&this);
        this.recording.connect(move |what| {
            if let Some(this) = weak.upgrade() {
                this.log(&format!("recording-sign:{what}"));
            }
        });
        let weak = Rc::downgrade(&this);
        let places = RefCell::new([String::new(), String::new()]);
        this.recording.watch(move |state, _| {
            let Some(this) = weak.upgrade() else { return false };
            this.show_recording(state.any() && !record_sign_seen(&this.bars.borrow(), this.covered()));
            this.say_places(&mut places.borrow_mut());
            true
        });
        this
    }

    pub fn set_bars(&self, bars: &[BarConfig]) {
        *self.bars.borrow_mut() = bars.to_vec();
    }

    /// Whether some window fills a screen now.
    pub fn set_fullscreen(&self, fullscreen: bool) {
        self.fullscreen.set(fullscreen);
    }

    /// Whether something lies over the bars: a full-screen window, or another program's surface.
    fn covered(&self) -> bool {
        self.fullscreen.get() || shell_services::control::bars_covered()
    }

    fn log(&self, what: &str) {
        if let Some(log) = &self.on_event {
            log(what);
        }
    }

    fn show_sharing(&self, on: bool) {
        if on != self.sign.root.get_visible() {
            self.sign.root.set_visible(on);
            self.settle();
            self.log(if on { "sharing-sign:shown" } else { "sharing-sign:hidden" });
        }
    }

    fn show_recording(&self, on: bool) {
        if on != self.recording.root.get_visible() {
            self.recording.root.set_visible(on);
            self.settle();
            self.log(if on { "recording-sign:shown" } else { "recording-sign:hidden" });
        }
    }

    /// The window is there while it has something to show, as small as that is.
    fn settle(&self) {
        // a layer window does not shrink by itself
        self.win.set_default_size(1, 1);
        self.win.set_visible(self.sign.root.get_visible() || self.recording.root.get_visible());
    }

    /// Where the buttons are, for the tests: in points from the window's corner, and how wide the window is (it is in
    /// the middle of the screen's top).
    fn say_places(&self, places: &mut [String; 2]) {
        if !self.recording.root.get_visible() {
            return;
        }
        for ((name, button), place) in [("stop-at", &self.recording.stop), ("save-at", &self.recording.save)].iter().zip(places.iter_mut()) {
            let bounds = button.is_mapped().then(|| button.compute_bounds(&self.win)).flatten().filter(|b| b.width() >= 8.0 && b.height() >= 8.0);
            let Some(b) = bounds else { continue };
            let now = format!("{},{},{},{} {}", b.x() as i32, b.y() as i32, b.width() as i32, b.height() as i32, self.win.width());
            if *place != now {
                self.log(&format!("recording-sign:{name} {now}"));
                *place = now;
            }
        }
    }
}
