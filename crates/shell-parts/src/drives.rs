//! The removable drives button: hidden while no USB stick or card is plugged in. A click opens a card with each drive's
//! name, size and free room, with Open and Eject. A drive that comes in gets a notice with Open and Eject. A locked
//! (LUKS) drive asks for its passphrase in the card (a password field, cleared after each use), never in the notice,
//! which cannot take a passphrase. Nothing is mounted until a person presses Open.

use std::time::Duration;

use gtk4::{
    Box as GtkBox, Button, Image, Label, Orientation, PasswordEntry, Popover, Widget, gio, glib,
    prelude::*,
};
use shell_model::removable::{self, Entry};

use crate::{ICON, PartContext, udisks_bus::{self, Row}};

/// How often the drives are read again (UDisks2 is asked, off the drawing thread).
const EVERY: Duration = Duration::from_secs(2);
/// The notice's action: the target is the block's path, checked before anything is mounted.
const OPEN_ACTION: &str = "open-drive";
/// The notice's other action: the target is the drive's path; only a drive that is on the card is touched.
const EJECT_ACTION: &str = "eject-drive";

/// Builds the button. It shows itself, with the card, only while a drive is there.
pub fn build(ctx: &PartContext) -> Widget {
    let image = Image::from_icon_name("drive-removable-media-symbolic");
    image.set_pixel_size(ctx.icon("drives", ICON));
    let button = Button::new();
    button.add_css_class("zohara-drives");
    button.set_focusable(false);
    button.set_child(Some(&image));
    button.set_visible(false);

    let card = GtkBox::new(Orientation::Vertical, 8);
    card.set_margin_start(12);
    card.set_margin_end(12);
    card.set_margin_top(12);
    card.set_margin_bottom(12);
    let drives_box = GtkBox::new(Orientation::Vertical, 8);
    // kept while the rows are made again, so that what it says stays
    let status = Label::new(None);
    status.set_wrap(true);
    status.set_xalign(0.0);
    status.set_max_width_chars(36);
    // with nothing to say it takes no room: the card would end in an empty strip
    status.set_visible(false);
    status.connect_label_notify(|l| l.set_visible(!l.text().is_empty()));
    card.append(&drives_box);
    card.append(&status);
    let popover = Popover::new();
    popover.set_child(Some(&card));
    popover.set_parent(&button);
    let shown = popover.clone();
    button.connect_clicked(move |_| {
        status_cleared(&shown);
        shown.popup();
    });
    // the popover is not the button's child to GTK, so it is let go of here
    let gone = popover.clone();
    button.connect_destroy(move |_| gone.unparent());

    register_open_action();
    register_eject_action();

    let weak = button.downgrade();
    let log = ctx.on_event.clone();
    glib::spawn_future_local(async move {
        let mut seen: Option<Vec<String>> = None;
        let mut last: Vec<Entry> = Vec::new();
        let mut details: Vec<Label> = Vec::new();
        loop {
            let Ok(read) = gio::spawn_blocking(udisks_bus::read).await else {
                break;
            };
            let Some(button) = weak.upgrade() else {
                break;
            };
            // a read that failed says nothing about the drives: the last state stays
            let Some(rows) = read else {
                glib::timeout_future(EVERY).await;
                continue;
            };
            let drives: Vec<String> = rows.iter().map(|r| r.entry.drive.clone()).collect();
            // the drives that were there at the start get no notice: only a drive that comes in does
            if let Some(before) = &seen {
                let added = removable::newly_added(before, &drives);
                for row in rows.iter().filter(|r| added.contains(&r.entry.drive)) {
                    notice(row);
                }
            }
            if let Some(log) = log.as_ref().filter(|_| seen.as_ref().is_none_or(|b| b.len() != drives.len())) {
                log(&format!("drives:{}", drives.len()));
            }
            seen = Some(drives);
            button.set_visible(!rows.is_empty());
            // the rows are made again only when a drive changes: the room left changes by itself, and a passphrase
            // being typed must not be lost to that
            let entries: Vec<Entry> = rows.iter().map(|r| r.entry.clone()).collect();
            if entries != last {
                details = fill(&drives_box, &status, &rows);
                let names: Vec<String> = entries.iter().map(|e| e.name.clone()).collect();
                button.set_tooltip_text((!names.is_empty()).then(|| names.join("\n")).as_deref());
                last = entries;
                if rows.is_empty() {
                    popover.popdown();
                }
            } else {
                for (label, row) in details.iter().zip(&rows) {
                    label.set_text(&details_text(row));
                }
            }
            glib::timeout_future(EVERY).await;
        }
    });
    button.upcast()
}

/// What an earlier press said is gone when the card is opened again.
fn status_cleared(popover: &Popover) {
    let card = popover.child().and_downcast::<GtkBox>();
    if let Some(status) = card.and_then(|c| c.last_child()).and_downcast::<Label>() {
        status.set_text("");
    }
}

/// Makes the card's rows: one per drive, with Open (a password field first for a locked drive) and Eject. Gives back
/// each row's line of size and room, to be kept current.
fn fill(drives_box: &GtkBox, status: &Label, rows: &[Row]) -> Vec<Label> {
    while let Some(child) = drives_box.first_child() {
        drives_box.remove(&child);
    }
    rows.iter()
        .map(|row| {
            let (line, details) = drive_row(row, status);
            drives_box.append(&line);
            details
        })
        .collect()
}

fn details_text(row: &Row) -> String {
    format!(
        "{} · {}{}",
        removable::size_text(row.entry.size),
        removable::free_text(row.free),
        if row.entry.encrypted { " · locked" } else { "" }
    )
}

/// One drive: its name, its size and room, and its buttons.
fn drive_row(row: &Row, status: &Label) -> (GtkBox, Label) {
    let entry: &Entry = &row.entry;
    let line = GtkBox::new(Orientation::Vertical, 4);
    let name = Label::new(Some(&entry.name));
    name.set_xalign(0.0);
    name.add_css_class("heading");
    line.append(&name);
    let details = Label::new(Some(&details_text(row)));
    details.set_xalign(0.0);
    line.append(&details);

    let buttons = GtkBox::new(Orientation::Horizontal, 6);
    let secret = PasswordEntry::new();
    secret.set_show_peek_icon(true);
    secret.set_placeholder_text(Some("Passphrase"));
    secret.set_visible(entry.encrypted && entry.mounted.is_none());
    buttons.append(&secret);

    let open = Button::with_label(if entry.mounted.is_some() { "Show" } else { "Open" });
    let eject = Button::with_label("Eject");
    buttons.append(&open);
    buttons.append(&eject);
    line.append(&buttons);

    let (block, mounted, status_open) = (entry.block.clone(), entry.mounted.clone(), status.clone());
    let secret_open = secret.clone();
    let press_open = move || {
        if let Some(mount) = mounted.as_deref() {
            launch(mount);
            return;
        }
        // the passphrase is taken out of the field and the field cleared, before anything is sent
        let passphrase = secret_open.is_visible().then(|| secret_open.text().to_string()).filter(|t| !t.is_empty());
        secret_open.set_text("");
        if passphrase.is_none() && secret_open.is_visible() {
            status_open.set_text("Type the passphrase first.");
            return;
        }
        status_open.set_text("Opening...");
        let (block, status) = (block.clone(), status_open.clone());
        glib::spawn_future_local(async move {
            match gio::spawn_blocking(move || udisks_bus::open(&block, passphrase)).await {
                Ok(Ok(mount)) => {
                    launch(&mount);
                    status.set_text("Opened.");
                }
                Ok(Err(text)) => status.set_text(text),
                Err(_) => status.set_text("The drive could not be opened."),
            }
        });
    };
    let press_open = std::rc::Rc::new(press_open);
    let first = press_open.clone();
    open.connect_clicked(move |_| first());
    let typed = press_open.clone();
    secret.connect_activate(move |_| typed());

    let (drive, name_text, status_eject) = (entry.drive.clone(), entry.name.clone(), status.clone());
    eject.connect_clicked(move |_| {
        status_eject.set_text("Ejecting...");
        let (drive, name, status) = (drive.clone(), name_text.clone(), status_eject.clone());
        glib::spawn_future_local(async move {
            let key = drive.clone();
            match gio::spawn_blocking(move || udisks_bus::eject(&drive)).await {
                Ok(Ok(())) => {
                    let text = format!("Safe to remove: {name}.");
                    status.set_text(&text);
                    // the drive leaves the list, and the button with it: the notice is what stays to be read
                    say(&format!("drive:{key}"), "Safe to remove", &removable::notice_text(&name));
                }
                Ok(Err(text)) => status.set_text(text),
                Err(_) => status.set_text("The drive could not be ejected. Do not unplug it yet."),
            }
        });
    });
    (line, details)
}

/// A plain notice from the shell.
fn say(id: &str, title: &str, body: &str) {
    let Some(app) = gio::Application::default() else {
        return;
    };
    let notification = gio::Notification::new(title);
    notification.set_body(Some(body));
    app.send_notification(Some(id), &notification);
}

/// Opens a folder of a mounted drive in the file manager. The path goes through GIO, never a shell.
fn launch(mount: &str) {
    if let Some(uri) = udisks_bus::folder_uri(mount) {
        let _ = gio::AppInfo::launch_default_for_uri(&uri, None::<&gio::AppLaunchContext>);
    }
}

/// Adds the notice's action to the shell, once: the action mounts the block named in its target.
fn register_open_action() {
    let Some(app) = gio::Application::default() else {
        return;
    };
    if app.lookup_action(OPEN_ACTION).is_some() {
        return;
    }
    let action = gio::SimpleAction::new(OPEN_ACTION, Some(glib::VariantTy::STRING));
    action.connect_activate(|_, target| {
        let Some(block) = target.and_then(|t| t.str()).map(str::to_owned) else {
            return;
        };
        if !udisks_bus::is_block_path(&block) {
            return;
        }
        glib::spawn_future_local(async move {
            match gio::spawn_blocking(move || udisks_bus::open(&block, None)).await {
                Ok(Ok(mount)) => launch(&mount),
                Ok(Err(text)) => say("drive-open", "Drive not opened", text),
                Err(_) => {}
            }
        });
    });
    app.add_action(&action);
}

/// Adds the notice's eject action to the shell, once. `udisks_bus::eject` refuses a drive that is not listed.
fn register_eject_action() {
    let Some(app) = gio::Application::default() else {
        return;
    };
    if app.lookup_action(EJECT_ACTION).is_some() {
        return;
    }
    let action = gio::SimpleAction::new(EJECT_ACTION, Some(glib::VariantTy::STRING));
    action.connect_activate(|_, target| {
        let Some(drive) = target.and_then(|t| t.str()).map(str::to_owned) else {
            return;
        };
        if !udisks_bus::is_drive_path(&drive) {
            return;
        }
        glib::spawn_future_local(async move {
            let key = drive.clone();
            match gio::spawn_blocking(move || udisks_bus::eject(&drive)).await {
                Ok(Ok(())) => say(&format!("drive:{key}"), "Safe to remove", "The drive can be pulled out."),
                Ok(Err(text)) => say("drive-eject", "Drive not ejected", text),
                Err(_) => say("drive-eject", "Drive not ejected", "Do not unplug it yet."),
            }
        });
    });
    app.add_action(&action);
}

/// The notice's buttons: their words, the action and its target. A locked drive gets no Open button: the card asks for
/// its passphrase.
fn notice_buttons(entry: &Entry) -> Vec<(&'static str, &'static str, &str)> {
    let mut buttons = Vec::new();
    if !entry.encrypted {
        buttons.push(("Open", OPEN_ACTION, entry.block.as_str()));
    }
    buttons.push(("Eject", EJECT_ACTION, entry.drive.as_str()));
    buttons
}

/// The notice for a drive that came in.
fn notice(row: &Row) {
    let Some(app) = gio::Application::default() else {
        return;
    };
    let entry = &row.entry;
    let notification = gio::Notification::new("Drive connected");
    let size = removable::size_text(entry.size);
    let name = removable::notice_text(&entry.name);
    if entry.encrypted {
        notification.set_body(Some(&format!("{name} · {size}. Locked: open it from the drive button.")));
    } else {
        notification.set_body(Some(&format!("{name} · {size}")));
    }
    for (words, action, target) in notice_buttons(entry) {
        notification.add_button_with_target_value(words, &format!("app.{action}"), Some(&target.to_variant()));
    }
    app.send_notification(Some(&format!("drive:{}", entry.drive)), &notification);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_drive_offers_open_and_eject_and_a_locked_one_eject_alone() {
        let entry = |encrypted| Entry {
            drive: "/d/stick".into(),
            block: "/b/sdb1".into(),
            name: "Stick".into(),
            size: 1,
            mounted: None,
            encrypted,
        };
        assert_eq!(notice_buttons(&entry(false)), [("Open", OPEN_ACTION, "/b/sdb1"), ("Eject", EJECT_ACTION, "/d/stick")]);
        assert_eq!(notice_buttons(&entry(true)), [("Eject", EJECT_ACTION, "/d/stick")]);
    }
}
