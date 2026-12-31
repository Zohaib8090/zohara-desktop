//! The network and hotspot pages of quick settings: every Wi-Fi network (the one in use with Disconnect and Forget), a
//! hidden network by name, the VPN connections; and on its own page the hotspot with its password on request. The changes are asked of NetworkManager
//! in `shell_services::network`; this page asks and draws.

use std::{cell::RefCell, rc::Rc};

use gtk4::{
    Box as GtkBox, Button, Entry as NameEntry, Image, Label, Orientation, PasswordEntry, PolicyType,
    ScrolledWindow, glib, prelude::*,
};
use shell_parts::nm_bus;
use shell_services::{network as nm, system, system::WifiNetwork};

use super::{HotStep, Now, QuickSettings, heading, sheet::Sheet, sheet::Update, shown};

/// The longest a Wi-Fi name may be, in characters: the entries stop there.
const NAME_CHARS: i32 = 32;

/// The icon for a network's strength, in percent.
fn signal_icon(signal: u8) -> &'static str {
    match signal {
        0..=33 => "network-wireless-signal-weak-symbolic",
        34..=66 => "network-wireless-signal-good-symbolic",
        _ => "network-wireless-signal-excellent-symbolic",
    }
}

/// Small lines under a connection. Set as text, never as markup.
fn details_label(lines: &str) -> Label {
    let label = Label::new(Some(lines));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.add_css_class("dim-label");
    label
}

impl QuickSettings {
    /// The network page: the Wi-Fi networks, a hidden one by name, and the VPN connections.
    pub(super) fn draw_network(self: &Rc<Self>, sheet: &mut Sheet, now: &Now) {
        sheet.still("head", "", || Self::head(&self.back(), "Networks"));

        let state = now.network.wifi_on;
        sheet.still("wifi", &format!("{state:?}"), || self.wifi_head(state));
        if now.network.wifi_on == Some(false) {
            sheet.still("wifi-off", "", || Label::new(Some("Wi-Fi is off")));
        } else if now.networks.is_empty() && self.asking.borrow().is_none() {
            let words = if self.looking.get() { "Looking for networks…" } else { "No networks found yet" };
            sheet.still("no-networks", words, || Label::new(Some(words)));
        } else {
            sheet.live("networks", "", || self.all_networks());
        }
        // closed until asked for: the fields of a hidden network are seldom wanted
        sheet.still("hidden-row", "", || self.hidden_row());
        if self.hidden_open.get() {
            sheet.still("hidden", "", || self.hidden_network());
        }

        sheet.still("vpn", "", || heading("VPN"));
        if now.vpns.is_empty() {
            sheet.still("no-vpn", "", || Label::new(Some("No VPN connections")));
        }
        for (place, vpn) in now.vpns.iter().enumerate() {
            let key = format!("{:?}", (place, &vpn.name, vpn.on));
            sheet.still(&format!("vpn-{}", vpn.uuid), &key, || {
                let row = self.vpn_row(vpn);
                if let Some(switch) = row.last_child() {
                    switch.set_widget_name(&format!("qs-vpn-{place}"));
                }
                row
            });
        }

        // last, so that no row above moves when a cable is in
        if !now.details.cable.is_empty() {
            let lines = now.details.cable.join("\n");
            sheet.still("cable-head", "", || heading("Cable"));
            sheet.still("cable", &lines, || details_label(&lines));
        }
        // for the tests' event log only, when it changes
        let told = format!("wifi {}; cable {}", now.details.wifi.join(", "), now.details.cable.join(", "));
        sheet.still("details-told", &told, || {
            self.event(&format!("quick:net-details {told}"));
            let nothing = GtkBox::new(Orientation::Vertical, 0);
            nothing.set_visible(false);
            nothing
        });
        self.note_part(sheet);
    }

    /// The hotspot's own page, opened by its tile.
    pub(super) fn draw_hotspot(self: &Rc<Self>, sheet: &mut Sheet, now: &Now) {
        sheet.still("head", "", || Self::head(&self.back(), "Hotspot"));
        self.hotspot_parts(sheet, now);
        self.note_part(sheet);
    }

    /// Opens and closes the fields of a hidden network.
    fn hidden_row(self: &Rc<Self>) -> Button {
        let row = Button::with_label("Hidden network…");
        row.set_widget_name("qs-hidden-open");
        let weak = Rc::downgrade(self);
        row.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.hidden_open.set(!this.hidden_open.get());
                this.refresh();
            }
        });
        row
    }

    /// "Wi-Fi" and its switch; no switch on a computer without a Wi-Fi device.
    fn wifi_head(self: &Rc<Self>, state: Option<bool>) -> GtkBox {
        let head = GtkBox::new(Orientation::Horizontal, 8);
        let title = heading("Wi-Fi");
        title.set_hexpand(true);
        head.append(&title);
        if let Some(on) = state {
            let switch = Button::with_label(if on { "On" } else { "Off" });
            switch.set_widget_name("qs-wifi-switch");
            if on {
                switch.add_css_class("on");
            }
            let weak = Rc::downgrade(self);
            switch.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.then_do(
                        move || system::set_wifi(!on),
                        "Could not switch Wi-Fi",
                        // a radio just switched on has seen nothing yet
                        move |this, ok| {
                            if ok && !on {
                                this.look_for_networks();
                            }
                        },
                    );
                }
            });
            head.append(&switch);
        }
        head
    }

    /// Every network the scan has seen, the strongest first, in a list that scrolls.
    fn all_networks(self: &Rc<Self>) -> (gtk4::Widget, Update) {
        let list = GtkBox::new(Orientation::Vertical, 4);
        let scroll = ScrolledWindow::new();
        scroll.set_policy(PolicyType::Never, PolicyType::Automatic);
        scroll.set_propagate_natural_height(true);
        scroll.set_max_content_height(260);
        scroll.set_child(Some(&list));
        let weak = Rc::downgrade(self);
        let rows = RefCell::new(Vec::new());
        let update: Update = Box::new(move |now: &Now| {
            let Some(this) = weak.upgrade() else { return };
            let mut sheet = Sheet::new(list.clone(), rows.take(), Some(now));
            for (place, net) in this.listed(&now.networks, usize::MAX).iter().enumerate() {
                this.network_part(&mut sheet, place, net);
            }
            *rows.borrow_mut() = sheet.finish().0;
        });
        (scroll.upcast(), update)
    }

    /// One network of a list. Its strength is set in place: a password being typed under it stays.
    pub(super) fn network_part(self: &Rc<Self>, sheet: &mut Sheet, place: usize, net: &WifiNetwork) {
        let asking = self.asking.borrow().as_ref().is_some_and(|a| a.name == net.name);
        let forgetting = self.net_forget.borrow().as_deref() == Some(net.name.as_str());
        // while its password is typed, nothing that changes in a scan builds the row anew
        let key = if asking {
            "asking".to_owned()
        } else {
            format!("{:?}", (place, net.secured, net.in_use, forgetting))
        };
        sheet.live(&format!("net-{}", net.name), &key, || self.network_row(place, net, asking, forgetting));
    }

    /// One network: a button to join it (and the field for its password while that is asked), or, on the network page,
    /// for the one in use, Disconnect and Forget (Forget asks first).
    fn network_row(
        self: &Rc<Self>,
        place: usize,
        net: &WifiNetwork,
        asking: bool,
        forgetting: bool,
    ) -> (gtk4::Widget, Update) {
        let holder = GtkBox::new(Orientation::Vertical, 4);
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let strength = Image::from_icon_name(signal_icon(net.signal));
        row.append(&strength);
        let name = Label::new(Some(&shown(&net.name)));
        name.set_hexpand(true);
        name.set_xalign(0.0);
        name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        row.append(&name);
        if net.secured {
            row.append(&Image::from_icon_name("system-lock-screen-symbolic"));
        }
        let ssid = net.name.clone();
        // what is known of the connection, under the network in use on the network page
        let details = details_label("");
        details.set_visible(false);
        let shown_under = details.clone();
        let here = net.in_use;
        let update: Update = Box::new(move |now: &Now| {
            if let Some(net) = now.networks.iter().find(|n| n.name == ssid) {
                strength.set_icon_name(Some(signal_icon(net.signal)));
            }
            let lines = if here { now.details.wifi.join("\n") } else { String::new() };
            shown_under.set_visible(!lines.is_empty());
            shown_under.set_text(&lines);
        });
        if net.in_use && self.page.get() == super::Page::Network {
            // on a line of their own: beside the name they left room for a few letters of it
            let choices = GtkBox::new(Orientation::Horizontal, 8);
            let disconnect = Button::with_label("Disconnect");
            disconnect.set_widget_name("qs-net-disconnect");
            let weak = Rc::downgrade(self);
            let wanted = net.name.clone();
            disconnect.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    let wanted = wanted.clone();
                    this.then_refresh(
                        move || nm::disconnect_wifi(&wanted),
                        "Could not disconnect from the network.",
                    );
                }
            });
            choices.append(&disconnect);
            let forget = Button::with_label("Forget");
            forget.set_widget_name("qs-net-forget");
            let weak = Rc::downgrade(self);
            let wanted = net.name.clone();
            forget.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    *this.net_forget.borrow_mut() = Some(wanted.clone());
                    this.refresh();
                }
            });
            choices.append(&forget);
            holder.append(&row);
            holder.append(&choices);
            // above the details: the list is short where the panel is full, and a question below them is cut off
            if forgetting {
                holder.append(&self.forget_network_question(&net.name));
            }
            holder.append(&details);
            return (holder.upcast(), update);
        }
        let button = Button::new();
        button.set_child(Some(&row));
        button.set_widget_name(&format!("qs-join-{place}"));
        if net.in_use {
            button.add_css_class("on");
        }
        let weak = Rc::downgrade(self);
        let wanted = net.clone();
        button.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade()
                && !wanted.in_use
            {
                this.pick(&wanted);
            }
        });
        holder.append(&button);
        if asking {
            holder.append(&self.password_entry(net));
        }
        (holder.upcast(), update)
    }

    /// Asked before a network is forgotten: Forget or Keep.
    fn forget_network_question(self: &Rc<Self>, name: &str) -> GtkBox {
        let card = GtkBox::new(Orientation::Vertical, 6);
        let text = Label::new(Some(&format!(
            "Forget {}? Its password is asked for again to join.",
            shown(name)
        )));
        text.set_wrap(true);
        text.set_xalign(0.0);
        card.append(&text);
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let yes = Button::with_label("Forget");
        yes.set_widget_name("qs-net-forget-yes");
        let weak = Rc::downgrade(self);
        let wanted = name.to_owned();
        yes.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.net_forget.borrow_mut().take();
                let wanted = wanted.clone();
                this.then_refresh(
                    move || nm::forget_wifi(&wanted),
                    "Could not forget the network.",
                );
            }
        });
        let keep = Button::with_label("Keep");
        let weak = Rc::downgrade(self);
        keep.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.net_forget.borrow_mut().take();
                this.refresh();
            }
        });
        row.append(&yes);
        row.append(&keep);
        card.append(&row);
        card
    }

    /// A network that does not show in the list: its name, and a password if it has one.
    fn hidden_network(self: &Rc<Self>) -> GtkBox {
        let card = GtkBox::new(Orientation::Vertical, 6);
        let name = NameEntry::new();
        // it takes the keyboard once it is on the panel: before that there is no window to give it
        name.connect_map(|name| {
            let name = name.clone();
            glib::idle_add_local_once(move || {
                name.grab_focus();
            });
        });
        name.set_placeholder_text(Some("Network name"));
        name.set_max_length(NAME_CHARS);
        name.set_widget_name("qs-hidden-name");
        let password = PasswordEntry::new();
        password.set_show_peek_icon(true);
        password.set_placeholder_text(Some("Password, if it has one"));
        password.set_widget_name("qs-hidden-password");
        let join = Button::with_label("Connect");
        join.set_widget_name("qs-hidden-join");
        let weak = Rc::downgrade(self);
        let (typed_name, typed_password) = (name.clone(), password.clone());
        join.connect_clicked(move |join| {
            let Some(this) = weak.upgrade() else {
                return;
            };
            let ssid = typed_name.text().to_string();
            let secret = typed_password.text().to_string();
            let secret = (!secret.is_empty()).then_some(secret);
            // one join at a time
            join.set_sensitive(false);
            let (join, name, password) = (join.clone(), typed_name.clone(), typed_password.clone());
            this.then_do(
                move || nm_bus::connect_hidden(&ssid, secret.as_deref()),
                "Could not join that network. Check its name and password.",
                move |this, joined| {
                    join.set_sensitive(true);
                    if joined {
                        this.hidden_open.set(false);
                    }
                    // joined: nothing typed stays. Not joined: it stays, to be put right
                    if joined {
                        name.set_text("");
                        password.set_text("");
                    }
                },
            );
        });
        card.append(&name);
        card.append(&password);
        card.append(&join);
        card
    }

    /// A VPN connection with its switch.
    fn vpn_row(self: &Rc<Self>, vpn: &nm::Vpn) -> GtkBox {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let on = vpn.on;
        let label = Label::new(Some(&shown(&vpn.name)));
        label.set_hexpand(true);
        label.set_xalign(0.0);
        label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        row.append(&label);
        let switch = Button::with_label(if on { "On" } else { "Off" });
        if on {
            switch.add_css_class("on");
        }
        let weak = Rc::downgrade(self);
        let wanted = vpn.uuid.clone();
        switch.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                let wanted = wanted.clone();
                this.then_refresh(
                    move || nm::set_vpn(&wanted, !on),
                    "Could not change the VPN connection.",
                );
            }
        });
        row.append(&switch);
        row
    }

    /// The hotspot. When there is none, a form that makes one with a password made here (shown only when asked). When
    /// there is one: its name and switch, its password on request, and renaming it, a new password and removing it.
    fn hotspot_parts(self: &Rc<Self>, sheet: &mut Sheet, now: &Now) {
        let Some(spot) = &now.hotspot else {
            self.hot_step.set(HotStep::Shown);
            sheet.still("hot-new", "", || self.new_hotspot());
            return;
        };
        let on = spot.on;
        sheet.live("hot-head", &format!("{on}"), || self.hotspot_head(on));

        let reveal = self.reveal.get();
        // the password itself is in no key: it is kept nowhere but in the label that shows it
        let key = format!("{:?}", (reveal, now.secret.is_some()));
        sheet.live("hot-secret", &key, || self.hotspot_secret(reveal, now.secret.is_some()));

        sheet.still("hot-actions", "", || self.hotspot_actions());
        let step = self.hot_step.get();
        if step != HotStep::Shown {
            sheet.still("hot-step", &format!("{step:?}"), || self.hotspot_step(step, &spot.ssid));
        }
    }

    fn new_hotspot(self: &Rc<Self>) -> GtkBox {
        let card = GtkBox::new(Orientation::Vertical, 6);
        card.append(&Label::new(Some("No hotspot yet.")));
        let name = NameEntry::new();
        name.set_text("Zohara");
        name.set_placeholder_text(Some("Hotspot name"));
        name.set_max_length(NAME_CHARS);
        let password = PasswordEntry::new();
        password.set_show_peek_icon(true);
        password.set_placeholder_text(Some("Password, 8 to 63 characters"));
        if let Some(made) = nm::new_password() {
            password.set_text(&made);
        }
        let make = Button::with_label("Make and turn on");
        make.set_widget_name("qs-hotspot-make");
        let weak = Rc::downgrade(self);
        let (typed_name, typed_password) = (name.clone(), password.clone());
        make.connect_clicked(move |make| {
            if let Some(this) = weak.upgrade() {
                let ssid = typed_name.text().to_string();
                let secret = typed_password.text().to_string();
                // two at once would leave two profiles of the same name
                make.set_sensitive(false);
                let make = make.clone();
                this.then_do(
                    move || nm_bus::create_hotspot(&ssid, &secret),
                    "Could not make the hotspot. Check the name and password, and that Wi-Fi is on.",
                    move |_, _| make.set_sensitive(true),
                );
            }
        });
        card.append(&name);
        card.append(&password);
        card.append(&make);
        card
    }

    fn hotspot_head(self: &Rc<Self>, on: bool) -> (gtk4::Widget, Update) {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let name = Label::new(None);
        name.set_hexpand(true);
        name.set_xalign(0.0);
        name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        row.append(&name);
        let switch = Button::with_label(if on { "On" } else { "Off" });
        switch.set_widget_name("qs-hotspot-switch");
        if on {
            switch.add_css_class("on");
        }
        let weak = Rc::downgrade(self);
        switch.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.then_refresh(
                    move || nm::set_hotspot(!on),
                    "Could not switch the hotspot.",
                );
            }
        });
        row.append(&switch);
        let update: Update = Box::new(move |now: &Now| {
            if let Some(spot) = &now.hotspot {
                name.set_text(&format!("Name: {}", shown(&spot.ssid)));
            }
        });
        (row.upcast(), update)
    }

    /// "Show password", or the password with a button that hides it.
    fn hotspot_secret(self: &Rc<Self>, reveal: bool, kept: bool) -> (gtk4::Widget, Update) {
        let card = GtkBox::new(Orientation::Vertical, 6);
        if !reveal {
            let show = Button::with_label("Show password");
            show.set_widget_name("qs-hotspot-show");
            let weak = Rc::downgrade(self);
            show.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.reveal.set(true);
                    this.refresh();
                }
            });
            card.append(&show);
            return (card.upcast(), Box::new(|_| {}));
        }
        let label = Label::new(Some("The hotspot has no password kept."));
        label.set_selectable(true);
        label.set_wrap(true);
        // a password has no spaces to break at, and must not widen the panel
        label.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        label.set_xalign(0.0);
        card.append(&label);
        let hide = Button::with_label("Hide password");
        hide.set_widget_name("qs-hotspot-hide");
        let weak = Rc::downgrade(self);
        hide.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.reveal.set(false);
                this.refresh();
            }
        });
        card.append(&hide);
        let update: Update = Box::new(move |now: &Now| {
            if kept && let Some(secret) = &now.secret {
                label.set_text(&format!("Password: {secret}"));
            }
        });
        (card.upcast(), update)
    }

    /// Rename, New password and Remove.
    fn hotspot_actions(self: &Rc<Self>) -> GtkBox {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        row.set_homogeneous(true);
        for (label, id, step) in [
            ("Rename", "qs-hotspot-rename", HotStep::Rename),
            ("New password", "qs-hotspot-newpass", HotStep::Password),
            ("Remove", "qs-hotspot-remove", HotStep::Remove),
        ] {
            let button = Button::with_label(label);
            button.set_widget_name(id);
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.hot_step.set(step);
                    this.refresh();
                }
            });
            row.append(&button);
        }
        row
    }

    /// What one of the three buttons asks for: a field with Save, or the question before removing.
    fn hotspot_step(self: &Rc<Self>, step: HotStep, ssid: &str) -> GtkBox {
        let card = GtkBox::new(Orientation::Vertical, 6);
        let yes = Button::with_label(if step == HotStep::Remove { "Remove" } else { "Save" });
        let weak = Rc::downgrade(self);
        match step {
            HotStep::Rename => {
                let name = NameEntry::new();
                name.set_text(ssid);
                name.set_max_length(NAME_CHARS);
                name.set_widget_name("qs-hotspot-name");
                card.append(&name);
                yes.set_widget_name("qs-hotspot-rename-save");
                yes.connect_clicked(move |yes| {
                    if let Some(this) = weak.upgrade() {
                        let ssid = name.text().to_string();
                        this.change_hotspot(yes, move || nm_bus::change_hotspot(Some(&ssid), None));
                    }
                });
            }
            HotStep::Password => {
                let password = PasswordEntry::new();
                password.set_show_peek_icon(true);
                password.set_placeholder_text(Some("Password, 8 to 63 characters"));
                password.set_widget_name("qs-hotspot-password");
                if let Some(made) = nm::new_password() {
                    password.set_text(&made);
                }
                card.append(&password);
                yes.set_widget_name("qs-hotspot-newpass-save");
                yes.connect_clicked(move |yes| {
                    if let Some(this) = weak.upgrade() {
                        let secret = password.text().to_string();
                        this.change_hotspot(yes, move || nm_bus::change_hotspot(None, Some(&secret)));
                    }
                });
            }
            HotStep::Remove => {
                let question = Label::new(Some("Remove the hotspot? Devices that joined it cannot join again."));
                question.set_wrap(true);
                question.set_xalign(0.0);
                card.append(&question);
                yes.set_widget_name("qs-hotspot-remove-yes");
                yes.connect_clicked(move |yes| {
                    if let Some(this) = weak.upgrade() {
                        this.change_hotspot(yes, nm::delete_hotspot);
                    }
                });
            }
            HotStep::Shown => {}
        }
        let keep = Button::with_label(if step == HotStep::Remove { "Keep" } else { "Cancel" });
        keep.set_widget_name("qs-hotspot-keep");
        let weak = Rc::downgrade(self);
        keep.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.hot_step.set(HotStep::Shown);
                this.refresh();
            }
        });
        let row = GtkBox::new(Orientation::Horizontal, 8);
        row.append(&yes);
        row.append(&keep);
        card.append(&row);
        card
    }

    /// Does a change to the hotspot. When it worked its form goes, and a shown password is no longer shown.
    fn change_hotspot(self: &Rc<Self>, button: &Button, what: impl FnOnce() -> bool + Send + 'static) {
        button.set_sensitive(false);
        let button = button.clone();
        self.then_do(what, "Could not change the hotspot.", move |this, done| {
            button.set_sensitive(true);
            if done {
                this.hot_step.set(HotStep::Shown);
                this.reveal.set(false);
            }
        });
    }
}
