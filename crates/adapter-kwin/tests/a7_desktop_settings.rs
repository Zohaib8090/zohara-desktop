//! A7 integration test: PlasmaDesktopSettings allow-list, apply, and restore.
//!
//! Expects isolated XDG_CONFIG_HOME (via tests/A7.sh + guard.sh).
//! Never runs against the owner's real config.

use std::process::Command;

use adapter_kwin::settings::PlasmaDesktopSettings;
use shell_adapter::{AdapterError, DesktopSettings};
use shell_model::DesktopValues;

fn kread(file: &str, group: &str, key: &str) -> String {
    let out = Command::new("kreadconfig6")
        .args([
            "--file",
            file,
            "--group",
            group,
            "--key",
            key,
            "--default",
            "__UNSET__",
        ])
        .output()
        .expect("run kreadconfig6");
    assert!(out.status.success(), "kreadconfig6 failed");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

#[test]
#[ignore = "requires isolated XDG_CONFIG_HOME; run via tests/A7.sh"]
fn a7_desktop_settings_apply_restore_and_allowlist() {
    let settings = PlasmaDesktopSettings::new();

    // 1. Key outside the allow-list must be refused without touching anything.
    let err = settings
        .apply(&DesktopValues {
            entries: vec![
                ("windows.buttons_right".into(), "X".into()),
                ("evil.arbitrary_key".into(), "bad".into()),
            ],
        })
        .expect_err("disallowed key must be rejected");
    assert!(
        matches!(err, AdapterError::InvalidArgument(_)),
        "expected InvalidArgument, got {err:?}"
    );
    assert_eq!(
        kread("kwinrc", "org.kde.kdecoration2", "ButtonsOnRight"),
        "IAX"
    );

    // 2. Apply allow-listed keys across all categories (buttons, corners, wallpaper, colours, shortcuts, tiling).
    let wanted = DesktopValues {
        entries: vec![
            ("windows.buttons_left".into(), "M".into()),
            ("windows.buttons_right".into(), "IAX".into()),
            ("windows.corner_radius".into(), "12".into()),
            ("wallpaper.image".into(), "/tmp/zohara-wall.png".into()),
            ("look.color_scheme".into(), "BreezeDark".into()),
            ("look.accent_color".into(), "#4c8dff".into()),
            (
                "shortcuts.window_close".into(),
                "Alt+F4,none,Close Window".into(),
            ),
            ("tiling.padding".into(), "10".into()),
        ],
    };
    let token = settings.apply(&wanted).expect("apply allow-listed keys");

    assert_eq!(
        kread("kwinrc", "org.kde.kdecoration2", "ButtonsOnLeft"),
        "M"
    );
    assert_eq!(
        kread("kwinrc", "org.kde.kdecoration2", "CornerRadius"),
        "12"
    );
    assert_eq!(kread("kdeglobals", "General", "ColorScheme"), "BreezeDark");
    assert_eq!(kread("kdeglobals", "General", "AccentColor"), "#4c8dff");
    assert_eq!(kread("kwinrc", "Tiling", "padding"), "10");

    // 3. Restore returns every old value (including deleting previously unset keys).
    settings.restore(&token).expect("restore old values");

    assert_eq!(
        kread("kwinrc", "org.kde.kdecoration2", "ButtonsOnLeft"),
        "__UNSET__"
    );
    assert_eq!(
        kread("kwinrc", "org.kde.kdecoration2", "ButtonsOnRight"),
        "IAX"
    );
    assert_eq!(
        kread("kwinrc", "org.kde.kdecoration2", "CornerRadius"),
        "__UNSET__"
    );
    assert_eq!(kread("kdeglobals", "General", "ColorScheme"), "BreezeLight");
    assert_eq!(kread("kdeglobals", "General", "AccentColor"), "__UNSET__");
    assert_eq!(kread("kwinrc", "Tiling", "padding"), "__UNSET__");
}
