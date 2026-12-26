//! The card that waits before a shutdown, in real GTK: it names what blocks the action. Needs a display, so it is ignored
//! in a normal run: `GDK_BACKEND=x11 GSK_RENDERER=cairo xvfb-run cargo test -p shell-surface --test session_end_gtk -- --ignored`

use std::rc::Rc;

use gtk4::{gio, prelude::*};
use shell_model::session_end::{Action, Card};
use shell_surface::SessionEndCard;

#[test]
#[ignore = "needs a display; run under xvfb-run"]
fn the_card_names_what_blocks_and_what_is_open() {
    gtk4::init().unwrap();
    let app = gtk4::Application::builder().flags(gio::ApplicationFlags::NON_UNIQUE).build();
    app.register(gio::Cancellable::NONE).unwrap();
    let preset = preset::parse(include_str!("../../../compositor/vm/guest/session.toml")).expect("the test preset");
    let card = SessionEndCard::new(&app, &preset.look, Rc::new(|| {}), Rc::new(|| {}));
    card.show(&Card { action: Action::Shutdown, blockers: vec!["Backup: Copying".into()], titles: vec![], more: 0 });
    assert_eq!(card.lines(), ["A program asks to wait", "Backup: Copying"]);
    card.show(&Card {
        action: Action::Shutdown,
        blockers: vec!["Backup: Copying".into(), "Burner: Writing".into()],
        titles: vec!["Draft".into()],
        more: 2,
    });
    assert_eq!(
        card.lines(),
        ["2 programs ask to wait", "Backup: Copying", "Burner: Writing", "3 windows are still open", "Draft", "and 2 more"]
    );
}
