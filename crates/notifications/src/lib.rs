//! Desktop notifications: the `org.freedesktop.Notifications` service and the list it keeps. No window is drawn here.
//!
//! Everything a program sends is untrusted: texts are cleaned and cut short (`clean`), only so many are kept
//! (`store`) and nothing from them is run. Of markup only bold, italic and web links are read (`markup`), and a link is
//! opened only by the person's click.

pub mod clean;
pub mod drafts;
pub mod markup;
pub mod sender;
pub mod server;
pub mod settings;
pub mod sound;
pub mod store;

pub use drafts::Drafts;
pub use server::{Center, OwnAction};
pub use sender::window_for;
pub use settings::Program;
pub use store::{Group, MOST_KEPT, MOST_POPUPS, MOST_POPUPS_PER_APP, Notification, Request, Store};
