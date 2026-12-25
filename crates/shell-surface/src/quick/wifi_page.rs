//! The network page of quick settings: every Wi-Fi network (the one in use with Disconnect and Forget), a hidden network
//! by name, the VPN connections, and the hotspot with its password on request. The changes are asked of NetworkManager
//! in `shell_services::network`; this page asks and draws.

use std::rc::Rc;

use gtk4::{
    Box as GtkBox, Button, Entry as NameEntry, Image, Label, Orientation, PasswordEntry, PolicyType,
    ScrolledWindow, prelude::*,
};
use shell_parts::nm_bus;
use shell_services::{network as nm, system::WifiNetwork};

use super::{Now, QuickSettings, heading, shown};

/// The longest a Wi-Fi name may be, in characters: the entries stop there.
const NAME_CHARS: i32 = 32;

impl QuickSettings {
    /// The network page: the Wi-Fi networks, a hidden one by name, the VPN connections and the hotspot.
    pub(super) fn draw_network(self: &Rc<Self>, now: &Now) {
        let head = GtkBox::new(Orientation::Horizontal, 8);
        head.append(&self.back());
        let title = Label::new(Some("Networks"));
        title.set_hexpand(true);
        title.set_xalign(0.0);
        head.append(&title);
        self.body.append(&head);

        self.body.append(&heading("Wi-Fi"));
        if now.network.wifi_on == Some(false) {
            self.body.append(&Label::new(Some("Wi-Fi is off")));
        } else if now.networks.is_empty() {
            self.body.append(&Label::new(Some("No networks found yet")));
        } else {
            self.body.append(&self.all_networks(&now.networks));
        }
        self.body.append(&self.hidden_network());

        self.body.append(&heading("VPN"));
        if now.vpns.is_empty() {
            self.body.append(&Label::new(Some("No VPN connections")));
        }
        for (place, vpn) in now.vpns.iter().enumerate() {
            let row = self.vpn_row(vpn);
            if let Some(switch) = row.last_child() {
                switch.set_widget_name(&format!("qs-vpn-{place}"));
            }
            self.body.append(&row);
        }

        self.body.append(&heading("Hotspot"));
        self.body.append(&self.hotspot_card(now));

        if let Some(note) = self.note.borrow().as_ref() {
            let label = Label::new(Some(note));
            label.set_wrap(true);
            self.body.append(&label);
        }
    }

    /// Every network the scan has seen, the strongest first, in a list that scrolls.
    fn all_networks(self: &Rc<Self>, networks: &[WifiNetwork]) -> ScrolledWindow {
        let list = GtkBox::new(Orientation::Vertical, 4);
        for net in networks {
            list.append(&self.network_row(net));
        }
        let scroll = ScrolledWindow::new();
        scroll.set_policy(PolicyType::Never, PolicyType::Automatic);
        scroll.set_propagate_natural_height(true);
        scroll.set_max_content_height(260);
        scroll.set_child(Some(&list));
        scroll
    }

    /// One network: a button to join it, or, for the one in use, Disconnect and Forget (Forget asks first).
    fn network_row(self: &Rc<Self>, net: &WifiNetwork) -> GtkBox {
        let holder = GtkBox::new(Orientation::Vertical, 4);
        let row = GtkBox::new(Orientation::Horizontal, 8);
        row.append(&Image::from_icon_name(match net.signal {
            0..=33 => "network-wireless-signal-weak-symbolic",
            34..=66 => "network-wireless-signal-good-symbolic",
            _ => "network-wireless-signal-excellent-symbolic",
        }));
        let name = Label::new(Some(&shown(&net.name)));
        name.set_hexpand(true);
        name.set_xalign(0.0);
        name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        row.append(&name);
        if net.secured {
            row.append(&Image::from_icon_name("system-lock-screen-symbolic"));
        }
        if net.in_use {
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
            row.append(&disconnect);
            let forget = Button::with_label("Forget");
            forget.set_widget_name("qs-net-forget");
            let weak = Rc::downgrade(self);
            let wanted = net.name.clone();
            forget.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.asking.borrow_mut().take();
                    *this.net_forget.borrow_mut() = Some(wanted.clone());
                    this.refresh();
                }
            });
            row.append(&forget);
            holder.append(&row);
            if self.net_forget.borrow().as_deref() == Some(net.name.as_str()) {
                holder.append(&self.forget_network_question(&net.name));
            }
            return holder;
        }
        let button = Button::new();
        button.set_child(Some(&row));
        let weak = Rc::downgrade(self);
        let net = net.clone();
        let slot = holder.clone();
        button.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade()
                && this.asking.borrow().is_none()
            {
                this.pick(&slot, &net);
            }
        });
        holder.append(&button);
        holder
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
                this.asking.borrow_mut().take();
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
        card.append(&heading("Hidden network"));
        let name = NameEntry::new();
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
            this.then_refresh(
                move || nm_bus::connect_hidden(&ssid, secret.as_deref()),
                "Could not join that network. Check its name and password.",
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

    /// The hotspot: when there is one, its name, its switch and its password on request; when not, a form that makes
    /// one with a password made here (typed out only when asked to see it).
    fn hotspot_card(self: &Rc<Self>, now: &Now) -> GtkBox {
        let card = GtkBox::new(Orientation::Vertical, 6);
        let Some(spot) = &now.hotspot else {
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
                    this.then_refresh(
                        move || nm_bus::create_hotspot(&ssid, &secret),
                        "Could not make the hotspot. Check the name and password, and that Wi-Fi is on.",
                    );
                }
            });
            card.append(&name);
            card.append(&password);
            card.append(&make);
            return card;
        };
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let name = Label::new(Some(&format!("Name: {}", shown(&spot.ssid))));
        name.set_hexpand(true);
        name.set_xalign(0.0);
        name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        row.append(&name);
        let on = spot.on;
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
        card.append(&row);

        if self.reveal.get() {
            let shown_secret = match &now.secret {
                Some(secret) => Label::new(Some(&format!("Password: {secret}"))),
                None => Label::new(Some("The hotspot has no password kept.")),
            };
            shown_secret.set_selectable(true);
            shown_secret.set_wrap(true);
            // a password has no spaces to break at, and must not widen the panel
            shown_secret.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
            shown_secret.set_xalign(0.0);
            card.append(&shown_secret);
            let hide = Button::with_label("Hide password");
            let weak = Rc::downgrade(self);
            hide.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.asking.borrow_mut().take();
                    this.reveal.set(false);
                    this.refresh();
                }
            });
            card.append(&hide);
        } else {
            let show = Button::with_label("Show password");
            show.set_widget_name("qs-hotspot-show");
            let weak = Rc::downgrade(self);
            show.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.asking.borrow_mut().take();
                    this.reveal.set(true);
                    this.refresh();
                }
            });
            card.append(&show);
        }
        card
    }
}
