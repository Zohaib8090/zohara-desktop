//! What the shell is told about the settings file: `zohara-settings-notice-$WAYLAND_DISPLAY` in the runtime directory is
//! empty while all of it is used. Otherwise its first line is `refused` (nothing of it is used, the settings before it
//! stay) or `partly` (some entries were left out), the second the file's path, and the rest says why. The shell shows it
//! as a notification (`shell_model::settings_notice` reads the same words). The list of the shortcuts goes with it.

use std::path::Path;

use crate::{shortcut_sheet, state::State};

/// The most of a reason that is passed on, in characters.
const MOST: usize = 2000;

/// The notice's text. `refused` is why the file was not used; `left_out` are the entries that were not.
pub fn text(path: &Path, refused: Option<&str>, left_out: &[String]) -> String {
    let path = path.display().to_string();
    let (kind, why) = match refused {
        // the path has its own line
        Some(why) => ("refused", why.strip_prefix(&format!("{path}: ")).unwrap_or(why).to_owned()),
        None if left_out.is_empty() => return String::new(),
        None => ("partly", left_out.join("\n")),
    };
    let why: String = why.chars().take(MOST).collect();
    format!("{kind}\n{}\n{why}\n", path.replace('\n', " "))
}

impl State {
    /// Tells the shell how the settings file fared, and which shortcuts there are now.
    pub fn say_settings(&self, refused: Option<&str>) {
        let notice = self.config_source.path().map(|path| text(path, refused, &self.config.left_out)).unwrap_or_default();
        self.write_file("zohara-settings-notice", &notice);
        self.write_file("zohara-shortcuts", &shortcut_sheet::text(&self.config.shortcuts, &self.config.timed));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_good_file_says_nothing_and_a_bad_one_says_where_and_why() {
        let path = Path::new("/home/a/.config/zohara/compositor.toml");
        assert_eq!(text(path, None, &[]), "");
        assert_eq!(
            text(path, Some("/home/a/.config/zohara/compositor.toml: TOML parse error at line 2\nexpected `=`"), &[]),
            "refused\n/home/a/.config/zohara/compositor.toml\nTOML parse error at line 2\nexpected `=`\n"
        );
        assert_eq!(text(path, None, &["one".into(), "two".into()]), "partly\n/home/a/.config/zohara/compositor.toml\none\ntwo\n");
        assert!(text(path, Some(&"x".repeat(9000)), &[]).len() < 2100);
    }

    #[test]
    fn entries_that_are_left_out_are_told() {
        let c = crate::config::Config::from_text("[window_rules]\n\"foot\" = \"sideways\"\n").unwrap();
        assert_eq!(c.left_out.len(), 1, "{:?}", c.left_out);
        assert!(text(Path::new("/a"), None, &c.left_out).starts_with("partly\n/a\nwindow_rules.\"foot\" left out: "));
        assert!(crate::config::Config::default().left_out.is_empty());
    }
}
