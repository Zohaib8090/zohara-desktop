//! The system tray on the bar: the programs' status icons (`StatusNotifierItem`). Icons beyond the preset's number
//! (`max_visible`, 4) and the passive ones are behind a small arrow, which opens a card with them; one that needs
//! attention stands on the bar while it does. A left click activates, a middle click is the second action, and a right
//! click opens the program's menu. The preset can also name icons that are never shown (`hidden`), set the space between
//! them (`spacing`) and have the card open when the pointer rests on the arrow (`hover`). The bus side is `tray_bus`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, Expander, EventControllerMotion, GestureClick, Image, Label, Orientation, Popover, ScrolledWindow, Separator,
    Widget, gdk, gio, glib,
};
use shell_model::tray::{
    DEFAULT_ON_BAR, DEFAULT_SPACING, MOST_ICON_FILE, MOST_SPACING, Status, argb_to_rgba, best_size, is_hidden,
    png_size, split, theme_file,
};

use crate::{PartContext, PartOnEvent};
use crate::tray_bus::{MenuItem, Pixmap, Props, Tray};

const FALLBACK: &str = "application-x-executable-symbolic";

/// An item's button, kept while the item is there, so that a change does not take it from under the pointer.
struct Slot {
    key: String,
    props: Rc<RefCell<Props>>,
    button: Button,
}

struct Part {
    tray: Tray,
    /// the whole part, which the menu is a child of; weak, as the refresh timer holds this struct
    outer: glib::WeakRef<GtkBox>,
    slots: RefCell<Vec<Slot>>,
    icons: GtkBox,
    arrow: Button,
    card: Popover,
    held: GtkBox,
    menu: Popover,
    /// the latest menu asked for: an answer that comes after a newer click is not opened
    asked: Cell<u64>,
    /// the item whose menu was opened last
    open: RefCell<Option<String>>,
    on_bar: usize,
    hidden: Vec<String>,
    size: i32,
    emit: PartOnEvent,
    said: RefCell<(String, String)>,
}

pub fn build(
    max_visible: Option<u16>,
    hidden: &[String],
    spacing: Option<u16>,
    hover: bool,
    ctx: &PartContext,
) -> Widget {
    let spacing = spacing.map_or(DEFAULT_SPACING, |s| i32::from(s.min(MOST_SPACING)));
    let outer = GtkBox::new(ctx.direction(), spacing);
    outer.add_css_class("zohara-tray");
    let icons = GtkBox::new(ctx.direction(), spacing);
    let arrow = Button::from_icon_name(if ctx.vertical { "pan-end-symbolic" } else { "pan-up-symbolic" });
    arrow.add_css_class("zohara-tray-arrow");
    arrow.set_tooltip_text(Some("More tray icons"));
    arrow.set_visible(false);
    outer.append(&arrow);
    outer.append(&icons);

    let card = popover(&outer);
    let held = GtkBox::new(Orientation::Horizontal, spacing.max(4));
    card.set_child(Some(&held));
    let menu = popover(&outer);
    outer.set_visible(false);

    let part = Rc::new(Part {
        tray: Tray::get(),
        outer: outer.downgrade(),
        slots: RefCell::default(),
        icons,
        arrow,
        card,
        held,
        menu,
        asked: Cell::new(0),
        open: RefCell::default(),
        on_bar: max_visible.map_or(DEFAULT_ON_BAR, usize::from),
        hidden: hidden.to_vec(),
        size: ctx.icon("tray", 20),
        emit: ctx.on_event.clone(),
        said: RefCell::default(),
    });
    {
        let (card, emit) = (part.card.downgrade(), part.emit.clone());
        let open: Rc<dyn Fn(&Button)> = Rc::new(move |arrow: &Button| {
            if let Some(card) = card.upgrade().filter(|card| !card.is_visible()) {
                point_at(&card, arrow);
                card.popup();
                if let Some(emit) = &emit {
                    emit("tray:card:opened");
                }
            }
        });
        if hover {
            rest_on(&part.arrow, Rc::clone(&open));
        }
        part.arrow.connect_clicked(move |arrow| open(arrow));
    }
    show(&part);
    // told of changes, not woken to look for them
    let weak = Rc::downgrade(&part);
    part.tray.on_change(move || {
        let Some(part) = weak.upgrade() else { return false };
        show(&part);
        true
    });
    cancel_on_clicks(&outer, &part);
    {
        let weak = Rc::downgrade(&part);
        part.card.connect_closed(move |_| {
            if let Some(part) = weak.upgrade() {
                cancel(&part);
            }
        });
    }
    // the widget holds the part, and its popovers go with it
    outer.connect_destroy(move |_| {
        part.card.unparent();
        part.menu.unparent();
    });
    outer.upcast()
}

/// Calls `then` once the pointer has stayed on the arrow for a moment; leaving first calls nothing.
fn rest_on(arrow: &Button, then: Rc<dyn Fn(&Button)>) {
    let motion = EventControllerMotion::new();
    let visit = Rc::new(Cell::new(0u64));
    let (weak, now) = (arrow.downgrade(), Rc::clone(&visit));
    motion.connect_enter(move |_, _, _| {
        now.set(now.get() + 1);
        let (weak, now, then, this) = (weak.clone(), Rc::clone(&now), Rc::clone(&then), now.get());
        glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
            if let Some(arrow) = weak.upgrade().filter(|_| now.get() == this) {
                then(&arrow);
            }
        });
    });
    motion.connect_leave(move |_| visit.set(visit.get() + 1));
    arrow.add_controller(motion);
}

/// A menu still being asked for is not opened any more.
fn cancel(part: &Part) {
    part.asked.set(part.asked.get() + 1);
}

/// A press anywhere on the bar, seen on the way down: the person has moved on from a menu that has not come yet.
fn cancel_on_clicks(outer: &GtkBox, part: &Rc<Part>) {
    let click = GestureClick::new();
    click.set_button(0);
    click.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let weak = Rc::downgrade(part);
    click.connect_pressed(move |_, _, _, _| {
        if let Some(part) = weak.upgrade() {
            cancel(&part);
        }
    });
    let on = click.clone();
    outer.connect_realize(move |outer| {
        if let Some(root) = outer.root() {
            root.add_controller(on.clone());
        }
    });
    outer.connect_unrealize(move |_| {
        if let Some(root) = click.widget() {
            root.remove_controller(&click);
        }
    });
}

fn popover(parent: &GtkBox) -> Popover {
    let popover = Popover::new();
    popover.add_css_class("zohara-task-popover");
    popover.set_parent(parent);
    popover
}

/// Points a popover of the part at one of its widgets.
fn point_at(popover: &Popover, at: &impl IsA<Widget>) {
    let bounds = popover.parent().and_then(|parent| at.compute_bounds(&parent));
    if let Some(b) = bounds {
        let rect = gdk::Rectangle::new(b.x() as i32, b.y() as i32, b.width() as i32, b.height() as i32);
        popover.set_pointing_to(Some(&rect));
    }
}

/// Brings the buttons up to date when the items have changed.
fn show(part: &Rc<Part>) {
    let Some(outer) = part.outer.upgrade() else { return };
    let mut items = part.tray.items();
    items.retain(|(_, p)| !is_hidden(&part.hidden, [&p.id, &p.title, &p.tooltip]));
    // the menu of a program that left goes with it
    let gone = part.open.borrow().as_ref().is_some_and(|open| !items.iter().any(|(key, _)| key == open));
    if gone {
        part.open.take();
        cancel(part);
        part.menu.popdown();
        part.menu.set_child(None::<&Widget>);
    }
    let statuses: Vec<Status> = items.iter().map(|(_, p)| p.status).collect();
    let (bar, behind) = split(&statuses, part.on_bar);
    let buttons: Vec<Button> = {
        let mut slots = part.slots.borrow_mut();
        slots.retain(|slot| items.iter().any(|(key, _)| *key == slot.key));
        items
            .iter()
            .map(|(key, props)| match slots.iter().find(|s| s.key == *key) {
                Some(slot) => {
                    if *slot.props.borrow() != *props {
                        *slot.props.borrow_mut() = props.clone();
                        dress(&slot.button, props, part.size);
                    }
                    slot.button.clone()
                }
                None => {
                    let props = Rc::new(RefCell::new(props.clone()));
                    let button = button(part, key, &props);
                    slots.push(Slot { key: key.clone(), props, button: button.clone() });
                    button
                }
            })
            .collect()
    };
    let pick = |at: &[usize]| at.iter().map(|&i| buttons[i].clone()).collect::<Vec<_>>();
    // taken out of both before either is filled: a button moves from one to the other
    let (on_bar, in_card) = (pick(&bar), pick(&behind));
    let same = |of: &GtkBox, wanted: &[Button]| {
        let mut child = of.first_child();
        for button in wanted {
            if child.as_ref() != Some(button.upcast_ref()) {
                return false;
            }
            child = child.and_then(|c| c.next_sibling());
        }
        child.is_none()
    };
    if !same(&part.icons, &on_bar) || !same(&part.held, &in_card) {
        clear(&part.icons);
        clear(&part.held);
        for button in &on_bar {
            part.icons.append(button);
        }
        for button in &in_card {
            part.held.append(button);
        }
    }
    part.arrow.set_visible(!behind.is_empty());
    if behind.is_empty() {
        part.card.popdown();
    }
    outer.set_visible(!items.is_empty());
    say(part, &items, &bar, &behind);
}

fn clear(of: &GtkBox) {
    while let Some(child) = of.first_child() {
        of.remove(&child);
    }
}

/// The program's own name for itself, as one word, for the log.
fn word(props: &Props) -> String {
    let name: String = props.id.chars().filter(|c| !c.is_whitespace() && *c != ',').take(40).collect();
    if name.is_empty() { "unnamed".to_owned() } else { name }
}

/// Logs which items are where, when that changes.
fn say(part: &Part, items: &[(String, Props)], bar: &[usize], behind: &[usize]) {
    let names = |at: &[usize]| at.iter().map(|&i| word(&items[i].1)).collect::<Vec<_>>().join(",");
    let now = (format!("tray:bar:{}", names(bar)), format!("tray:behind:{}", names(behind)));
    if *part.said.borrow() == now {
        return;
    }
    if let Some(emit) = &part.emit {
        emit(&now.0);
        emit(&now.1);
    }
    *part.said.borrow_mut() = now;
}

/// The button's picture, tip and attention mark.
fn dress(button: &Button, props: &Props, size: i32) {
    if props.status == Status::Attention {
        button.add_css_class("zohara-tray-attention");
    } else {
        button.remove_css_class("zohara-tray-attention");
    }
    button.set_child(Some(&picture(props, size)));
    let tip = [&props.tooltip, &props.title, &props.id].into_iter().find(|t| !t.is_empty());
    button.set_tooltip_text(tip.map(String::as_str));
}

fn button(part: &Rc<Part>, key: &str, props: &Rc<RefCell<Props>>) -> Button {
    let button = Button::new();
    button.add_css_class("zohara-tray-item");
    dress(&button, &props.borrow(), part.size);

    // weak: the buttons are held by the part, so a strong hold would keep it for ever
    let (weak, key) = (Rc::downgrade(part), key.to_owned());
    let menu_for = {
        let (weak, key, props) = (weak.clone(), key.clone(), Rc::clone(props));
        Rc::new(move |from: &Button| {
            if let Some(part) = weak.upgrade() {
                let props = props.borrow().clone();
                open_menu(&part, &key, props, from);
            }
        })
    };
    {
        let (weak, key, props, menu_for) = (weak.clone(), key.clone(), Rc::clone(props), Rc::clone(&menu_for));
        button.connect_clicked(move |from| {
            let Some(part) = weak.upgrade() else { return };
            let props = props.borrow().clone();
            if props.item_is_menu {
                menu_for(from);
                return;
            }
            tell(&part, "activate", &props);
            part.card.popdown();
            cancel(&part);
            let (menu_for, from) = (Rc::clone(&menu_for), from.downgrade());
            let (serial, then) = (part.asked.get(), Rc::downgrade(&part));
            part.tray.activate(&key, move || {
                // not when the person has clicked elsewhere since
                let still = then.upgrade().is_some_and(|part| part.asked.get() == serial);
                if let Some(from) = from.upgrade().filter(|_| still) {
                    menu_for(&from);
                }
            });
        });
    }
    let other = GestureClick::new();
    other.set_button(0);
    let weak_button = button.downgrade();
    other.connect_pressed(move |gesture, _, _, _| {
        let Some(from) = weak_button.upgrade() else { return };
        match gesture.current_button() {
            3 => menu_for(&from),
            2 => {
                if let Some(part) = weak.upgrade() {
                    cancel(&part);
                    part.tray.secondary_activate(&key);
                }
            }
            _ => {}
        }
    });
    button.add_controller(other);
    button
}

fn tell(part: &Part, what: &str, props: &Props) {
    if let Some(emit) = &part.emit {
        emit(&format!("tray:{what}:{}", word(props)));
    }
}

/// Opens the item's menu, pointing at its button, or at the arrow for one in the card. A program without a menu on the
/// bus is asked to show its own.
fn open_menu(part: &Rc<Part>, key: &str, props: Props, from: &Button) {
    let serial = part.asked.get() + 1;
    part.asked.set(serial);
    let in_card = from.is_ancestor(&part.held);
    let anchor: Widget = if in_card { part.arrow.clone().upcast() } else { from.clone().upcast() };
    let Some(menu) = props.menu.clone() else {
        part.card.popdown();
        part.tray.context_menu(key);
        return;
    };
    let (weak, key) = (Rc::downgrade(part), key.to_owned());
    let path = menu.clone();
    part.tray.menu(&key.clone(), &path, move |items| {
        let Some(part) = weak.upgrade() else { return };
        if part.asked.get() != serial || !part.slots.borrow().iter().any(|slot| slot.key == key) {
            return;
        }
        let Some(items) = items.filter(|i| !i.is_empty()) else {
            part.tray.context_menu(&key);
            return;
        };
        part.card.popdown();
        let list = menu_list(&part, &key, &menu, &items);
        let scroll = ScrolledWindow::new();
        scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        scroll.set_propagate_natural_height(true);
        scroll.set_propagate_natural_width(true);
        scroll.set_max_content_height(480);
        scroll.set_child(Some(&list));
        part.menu.set_child(Some(&scroll));
        // the button may have been made again while the program answered
        let anchor = if anchor.parent().is_some() { anchor } else { part.icons.clone().upcast() };
        point_at(&part.menu, &anchor);
        *part.open.borrow_mut() = Some(key.clone());
        part.menu.popup();
        tell(&part, &format!("menu:{}", items.len()), &props);
    });
}

fn menu_list(part: &Rc<Part>, key: &str, menu: &str, items: &[MenuItem]) -> GtkBox {
    let list = GtkBox::new(Orientation::Vertical, 2);
    list.add_css_class("zohara-task-list");
    for item in items {
        if item.separator {
            list.append(&Separator::new(Orientation::Horizontal));
            continue;
        }
        let label = match item.toggle {
            Some(true) => format!("\u{2713} {}", item.label),
            _ => item.label.clone(),
        };
        if !item.children.is_empty() {
            let more = Expander::new(Some(&label));
            more.set_child(Some(&menu_list(part, key, menu, &item.children)));
            more.set_sensitive(item.enabled);
            list.append(&more);
            continue;
        }
        let text = Label::new(Some(&label));
        text.set_xalign(0.0);
        text.set_halign(Align::Fill);
        let row = Button::new();
        row.set_child(Some(&text));
        row.set_has_frame(false);
        row.set_sensitive(item.enabled);
        let (weak, key, menu, id) = (Rc::downgrade(part), key.to_owned(), menu.to_owned(), item.id);
        row.connect_clicked(move |_| {
            if let Some(part) = weak.upgrade() {
                part.menu.popdown();
                part.tray.menu_clicked(&key, &menu, id);
            }
        });
        list.append(&row);
    }
    list
}

/// The item's icon: the named one the theme has, else the pixels it sent, else the named file of its own folder.
fn picture(props: &Props, size: i32) -> Image {
    let attention = props.status == Status::Attention;
    let (name, pixmaps) = match attention && !(props.attention_name.is_empty() && props.attention_pixmaps.is_empty()) {
        true => (&props.attention_name, &props.attention_pixmaps),
        false => (&props.icon_name, &props.icon_pixmaps),
    };
    let image = Image::new();
    image.set_pixel_size(size);
    let themed = gdk::Display::default().map(|d| gtk4::IconTheme::for_display(&d));
    let known = shell_model::tray::icon_name(name).filter(|n| themed.is_some_and(|t| t.has_icon(n)));
    if let Some(name) = known {
        image.set_icon_name(Some(name));
    } else if let Some(texture) = texture(pixmaps, size) {
        image.set_paintable(Some(&texture));
    } else {
        image.set_icon_name(Some(FALLBACK));
        if let Some(path) = theme_file(&props.theme_path, name) {
            load_file(&image, &path);
        }
    }
    image
}

fn texture(pixmaps: &[Pixmap], size: i32) -> Option<gdk::MemoryTexture> {
    let sizes: Vec<(i32, i32)> = pixmaps.iter().map(|p| (p.width, p.height)).collect();
    let pixmap = &pixmaps[best_size(&sizes, size)?];
    let rgba = glib::Bytes::from_owned(argb_to_rgba(&pixmap.argb));
    Some(gdk::MemoryTexture::new(
        pixmap.width,
        pixmap.height,
        gdk::MemoryFormat::R8g8b8a8,
        &rgba,
        pixmap.width as usize * 4,
    ))
}

/// Reads a program's own icon file off the main loop (its folder may be on a slow or dead mount): an ordinary file of a
/// small size holding a small PNG, or nothing.
fn load_file(image: &Image, path: &str) {
    let file = gio::File::for_path(path);
    let weak = image.downgrade();
    file.clone().query_info_async(
        "standard::type,standard::size",
        gio::FileQueryInfoFlags::NONE,
        glib::Priority::DEFAULT,
        gio::Cancellable::NONE,
        move |info| {
            let ordinary = info.is_ok_and(|i| {
                i.file_type() == gio::FileType::Regular && u64::try_from(i.size()).is_ok_and(|s| s <= MOST_ICON_FILE)
            });
            if !ordinary {
                return;
            }
            file.load_contents_async(gio::Cancellable::NONE, move |read| {
                if let (Ok((data, _)), Some(image)) = (read, weak.upgrade())
                    && png_size(&data).is_some()
                    && let Ok(texture) = gdk::Texture::from_bytes(&glib::Bytes::from(&data[..]))
                {
                    image.set_paintable(Some(&texture));
                }
            });
        },
    );
}
