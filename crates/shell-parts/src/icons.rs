//! Pictures for programs, at the size a part asks for.

use gtk4::prelude::*;
use gtk4::{IconTheme, Image, gdk};
use shell_adapter::AppEntry;

const ANY_PROGRAM: &str = "application-x-executable";

/// Whether the icon theme in use can draw this name.
pub fn known(name: &str) -> bool {
    gdk::Display::default().is_some_and(|display| IconTheme::for_display(&display).has_icon(name))
}

/// The program a window or a dock slot stands for: by its id, whatever the case, by the window class its entry names,
/// or by the last part of a dotted id.
pub fn find<'a>(apps: &'a [AppEntry], id: &str) -> Option<&'a AppEntry> {
    let last = |s: &str| s.rsplit('.').next().unwrap_or(s).to_ascii_lowercase();
    apps.iter()
        .find(|a| a.id.0.eq_ignore_ascii_case(id))
        .or_else(|| apps.iter().find(|a| a.wm_class.as_deref().is_some_and(|class| class.eq_ignore_ascii_case(id))))
        .or_else(|| apps.iter().find(|a| last(&a.id.0) == last(id)))
}

/// The one name a program goes by, for comparing a pin with a window: the id of its `.desktop` file, else the name
/// given.
pub fn program_key(apps: &[AppEntry], id: &str) -> String {
    find(apps, id).map_or_else(|| id.to_owned(), |a| a.id.0.clone())
}

/// A picture `size` points high: the program's own icon (a theme name or a file), else one named like the program,
/// else the general one.
pub fn image(icon: Option<&str>, id: &str, size: i32) -> Image {
    let image = match icon {
        Some(path) if path.starts_with('/') => Image::from_file(path),
        Some(name) if known(name) => Image::from_icon_name(name),
        _ if known(id) => Image::from_icon_name(id),
        _ => Image::from_icon_name(ANY_PROGRAM),
    };
    image.set_pixel_size(size);
    image.add_css_class("zohara-icon");
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, class: Option<&str>) -> AppEntry {
        AppEntry { id: id.into(), wm_class: class.map(str::to_owned), name: id.to_owned(), icon: None, categories: Vec::new() }
    }

    #[test]
    fn a_window_is_matched_by_the_class_its_entry_names() {
        let apps = [app("systemsettings", None), app("org.other.Settings", None), app("zohara-settings", Some("os.zohara.Settings"))];
        let id = |window: &str| find(&apps, window).map(|a| a.id.0.as_str());
        assert_eq!(id("os.zohara.Settings"), Some("zohara-settings"));
        assert_eq!(id("OS.Zohara.settings"), Some("zohara-settings"));
        assert_eq!(id("systemsettings"), Some("systemsettings"));
        // no class names it: the last part decides, as before
        assert_eq!(id("com.example.Settings"), Some("org.other.Settings"));
    }
}
