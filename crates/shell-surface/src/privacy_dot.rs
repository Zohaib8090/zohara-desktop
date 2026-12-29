//! The privacy signs over everything, for when the taskbar's own cannot be counted on: a window fills a screen, or the
//! bar hides or has no status button. A program must not hide its own sign by going full screen. The small window takes
//! no key and no click; it is asked about once a second, and only while it is needed.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

use gtk4::{Application, ApplicationWindow, Box as GtkBox, Image, Orientation, gdk, gio, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use shell_model::{
    preset::BarConfig,
    privacy::{Holder, Users, bar_shows_signs},
};

use crate::{SurfaceEventCallback, panel};

const NAME: &str = "privacy-dot";

pub struct PrivacyDot {
    win: ApplicationWindow,
    signs: [Image; 3],
    bars: RefCell<Vec<BarConfig>>,
    fullscreen: Cell<bool>,
    holder: RefCell<Holder>,
    on_event: Option<SurfaceEventCallback>,
}

impl PrivacyDot {
    pub fn new(app: &Application, bars: &[BarConfig], on_event: Option<SurfaceEventCallback>) -> Rc<Self> {
        let win = ApplicationWindow::builder().application(app).build();
        win.init_layer_shell();
        win.set_namespace(Some(&format!("zohara-{NAME}")));
        win.set_layer(Layer::Overlay);
        win.set_anchor(Edge::Top, true);
        win.set_margin(Edge::Top, 4);
        win.set_exclusive_zone(-1);
        win.set_keyboard_mode(KeyboardMode::None);
        win.add_css_class(&format!("zohara-{NAME}"));

        let row = GtkBox::new(Orientation::Horizontal, 6);
        row.add_css_class(&format!("zohara-{NAME}-row"));
        let signs = [
            Image::from_icon_name("audio-input-microphone-symbolic"),
            Image::from_gicon(&gio::ThemedIcon::from_names(&["camera-web-symbolic", "camera-video-symbolic"])),
            Image::from_gicon(&gio::ThemedIcon::from_names(&["video-display-symbolic", "computer-symbolic"])),
        ];
        for sign in &signs {
            row.append(sign);
        }
        win.set_child(Some(&row));

        let css = panel::provider();
        css.load_from_string(&format!(
            "window.zohara-{NAME} {{ background: transparent; }} \
             box.zohara-{NAME}-row {{ background: #c25400; color: #ffffff; border-radius: 999px; padding: 3px 10px; }}"
        ));

        // clicks go through to what is under it
        win.connect_realize(|w| {
            if let Some(surface) = w.surface() {
                let none = gtk4::cairo::Region::create();
                surface.set_input_region(Some(&none));
                surface.connect_layout(move |s: &gdk::Surface, _, _| s.set_input_region(Some(&none)));
            }
        });

        let this = Rc::new(Self {
            win,
            signs,
            bars: RefCell::new(bars.to_vec()),
            fullscreen: Cell::new(false),
            holder: RefCell::new(Holder::default()),
            on_event,
        });
        this.start();
        this
    }

    pub fn set_bars(&self, bars: &[BarConfig]) {
        *self.bars.borrow_mut() = bars.to_vec();
    }

    /// Whether some window fills a screen now.
    pub fn set_fullscreen(&self, fullscreen: bool) {
        self.fullscreen.set(fullscreen);
    }

    fn needed(&self) -> bool {
        !bar_shows_signs(&self.bars.borrow(), self.fullscreen.get())
    }

    fn start(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            loop {
                glib::timeout_future(Duration::from_secs(1)).await;
                let Some(this) = weak.upgrade() else {
                    break;
                };
                if !this.needed() {
                    this.show(&Users::default());
                    continue;
                }
                drop(this);
                let Ok(found) = gio::spawn_blocking(shell_services::privacy::users_but_sharing).await else {
                    break;
                };
                let Some(this) = weak.upgrade() else {
                    break;
                };
                let users = this.holder.borrow_mut().update(Instant::now(), found).clone();
                this.show(&users);
            }
        });
    }

    fn show(&self, users: &Users) {
        for (sign, names) in self.signs.iter().zip([&users.microphone, &users.camera, &users.screen]) {
            sign.set_visible(!names.is_empty());
        }
        if users.any() != self.win.is_visible() {
            self.win.set_visible(users.any());
            if let Some(log) = &self.on_event {
                log(if users.any() { "privacy-dot:shown" } else { "privacy-dot:hidden" });
            }
        }
    }
}
