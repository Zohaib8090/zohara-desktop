//! Desktop notifications: the `org.freedesktop.Notifications` service and the list it keeps. No window is drawn here.
//!
//! Everything a program sends is untrusted: texts are cleaned and cut short (`clean`), only so many are kept
//! (`store`), and nothing from them is run, opened or read as markup.

pub mod clean;
pub mod server;
pub mod store;

pub use server::Center;
pub use store::{MOST_KEPT, MOST_POPUPS, Notification, Request, Store};
