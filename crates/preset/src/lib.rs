//! Preset parser, validator, and versioning.
//! Operates entirely on `shell_model::preset::Preset` (plain Rust types).
//! Safety rules (from PRESETS.md) enforced here; see `validate()`.

pub mod archive;
pub mod edit;
pub mod store;

pub use shell_model::preset::*;
pub use ui_sizes::{
    BarSizes, BorderSizes, ButtonSizes, CursorSizes, MenuSizes, PartSizes, TitlebarSizes, UiSizes,
};

/// Maximum allowed size of a preset TOML text, in bytes.
pub const MAX_PRESET_BYTES: usize = 512 * 1024; // 512 KiB

/// Only schema version 1 is currently understood.
pub const CURRENT_SCHEMA: u32 = 1;

/// A human-readable validation error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError(pub String);

impl std::fmt::Display for ValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ValidationError {}

/// Parse and validate a preset from TOML text.
pub fn parse(text: &str) -> Result<Preset, ValidationError> {
    if text.len() > MAX_PRESET_BYTES {
        return Err(ValidationError(format!(
            "preset file is too large ({} bytes; max {})",
            text.len(),
            MAX_PRESET_BYTES
        )));
    }

    // First do a loose decode to catch unknown keys.
    let raw: toml::Value =
        toml::from_str(text).map_err(|e| ValidationError(format!("TOML parse error: {e}")))?;

    check_no_unknown_keys(&raw)?;

    // Then decode into typed structs.
    let preset: Preset =
        toml::from_str(text).map_err(|e| ValidationError(format!("preset schema error: {e}")))?;

    validate(&preset)?;
    Ok(preset)
}

/// Validate typed ranges, safety constraints, and schema version.
pub fn validate(preset: &Preset) -> Result<(), ValidationError> {
    if preset.schema != CURRENT_SCHEMA {
        return Err(ValidationError(format!(
            "unsupported schema version {}; only version {CURRENT_SCHEMA} is supported",
            preset.schema
        )));
    }

    // the id names a folder: never empty, or importing it would take the place of the folder of all presets
    if !usable_id(&preset.meta.id) {
        return Err(ValidationError(format!(
            "meta.id {:?} must be 1 to {MAX_ID} of a-z, 0-9 and dashes",
            preset.meta.id
        )));
    }
    for (field, text) in [
        ("meta.name", &preset.meta.name),
        ("meta.author", &preset.meta.author),
        ("meta.description", &preset.meta.description),
    ] {
        check_no_control_chars(text, field)?;
        if text.len() > MAX_TEXT {
            return Err(ValidationError(format!(
                "{field} is longer than {MAX_TEXT} bytes"
            )));
        }
    }

    validate_look(&preset.look)?;
    validate_windows(&preset.windows)?;
    validate_launcher(&preset.launcher)?;
    validate_bars(&preset.bar)?;
    preset
        .ui
        .validate()
        .map_err(|e| ValidationError(e.to_string()))?;
    validate_gpu(&preset.gpu)?;
    if !(1..=60).contains(&preset.notifications.popup_seconds) {
        return Err(ValidationError(format!(
            "notifications.popup_seconds is 1 to 60, not {}",
            preset.notifications.popup_seconds
        )));
    }
    let notices = &preset.notifications;
    for (key, time) in [("quiet_from", &notices.quiet_from), ("quiet_to", &notices.quiet_to)] {
        if time.as_deref().is_some_and(|t| shell_model::quiet::parse_time(t).is_none()) {
            return Err(ValidationError(format!("notifications.{key} is a time like \"22:00\"")));
        }
    }
    if notices.quiet_from.is_some() != notices.quiet_to.is_some() {
        return Err(ValidationError("notifications.quiet_from and quiet_to go together".to_owned()));
    }
    if !(1..=8).contains(&notices.most) {
        return Err(ValidationError(format!("notifications.most is 1 to 8, not {}", notices.most)));
    }
    preset.taskbar.check().and_then(|()| preset.clock.check()).and_then(|()| preset.osd.check()).map_err(ValidationError)?;

    Ok(())
}

const MAX_GPU_APPS: usize = 256;
const MAX_APP_ID: usize = 128;
/// The names a preset may use for a graphics card choice.
const GPU_NAMES: &[&str] = &["auto", "hybrid", "intel", "nvidia"];

/// An app id is the name of a `.desktop` file without its extension: letters, digits and `. _ + -`.
fn usable_app_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_APP_ID
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-'))
}

fn validate_gpu(gpu: &GpuConfig) -> Result<(), ValidationError> {
    if gpu.apps.len() > MAX_GPU_APPS {
        return Err(ValidationError(format!(
            "gpu.apps has {} entries (max {MAX_GPU_APPS})",
            gpu.apps.len()
        )));
    }
    for (app, choice) in &gpu.apps {
        if !usable_app_id(app) {
            return Err(ValidationError(format!(
                "gpu.apps key {app:?} must be 1 to {MAX_APP_ID} of letters, digits and . _ + -"
            )));
        }
        if !GPU_NAMES.contains(&choice.as_str()) {
            return Err(ValidationError(format!(
                "gpu.apps.{app} is {choice:?}; it must be one of {GPU_NAMES:?}"
            )));
        }
    }
    Ok(())
}

const MAX_ID: usize = 64;
const MAX_TOKEN: usize = 64;
const MAX_TEXT: usize = 512;
const MAX_BARS: usize = 16;
const MAX_BARS_PER_EDGE: usize = 4;
const MAX_PARTS: usize = 64;
const MAX_PART_LIST: usize = 64;
const MAX_PART_LIST_ITEM: usize = 128;

/// Safe as a file name and as a style class.
fn usable_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && !id.starts_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Reject ASCII control characters (including NUL, newline, and tab).
fn check_no_control_chars(value: &str, field: &str) -> Result<(), ValidationError> {
    if value.bytes().any(|b| b.is_ascii_control()) {
        return Err(ValidationError(format!(
            "{field} must not contain control characters"
        )));
    }
    Ok(())
}

/// Accept only '#' followed by exactly 6 or 8 ASCII hex digits.
fn validate_hex_color(value: &str, field: &str) -> Result<(), ValidationError> {
    check_no_control_chars(value, field)?;
    let valid = value.strip_prefix('#').is_some_and(|hex| {
        (hex.len() == 6 || hex.len() == 8) && hex.bytes().all(|b| b.is_ascii_hexdigit())
    });
    if !valid {
        return Err(ValidationError(format!(
            "{field} {:?} must be '#' followed by 6 or 8 hex digits",
            value
        )));
    }
    Ok(())
}

/// Validate a 1..=64 byte token field with safe ASCII characters only.
fn validate_token(value: &str, field: &str, allow_space: bool) -> Result<(), ValidationError> {
    check_no_control_chars(value, field)?;
    if value.is_empty() || value.len() > MAX_TOKEN {
        return Err(ValidationError(format!(
            "{field} {:?} must be 1 to {MAX_TOKEN} bytes",
            value
        )));
    }
    let valid = value.bytes().all(|b| {
        b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') || (allow_space && b == b' ')
    });
    if !valid {
        return Err(ValidationError(format!(
            "{field} {:?} contains disallowed characters",
            value
        )));
    }
    Ok(())
}

fn validate_look(look: &LookConfig) -> Result<(), ValidationError> {
    validate_hex_color(&look.accent, "look.accent")?;
    validate_token(&look.icons, "look.icons", false)?;
    validate_token(&look.font.family, "look.font.family", true)?;
    if !(0.2..=1.0).contains(&look.glass.opacity) {
        return Err(ValidationError(format!(
            "look.glass.opacity {} is out of range [0.2, 1.0]",
            look.glass.opacity
        )));
    }
    if look.glass.radius > 32 {
        return Err(ValidationError(format!(
            "look.glass.radius {} exceeds maximum 32",
            look.glass.radius
        )));
    }
    if !(0.0..=2.0).contains(&look.motion) {
        return Err(ValidationError(format!(
            "look.motion {} is out of range [0.0, 2.0]",
            look.motion
        )));
    }
    if let Some(ref wall) = look.wallpaper {
        validate_asset_path(wall, "look.wallpaper")?;
    }
    if look.font.size == 0 || look.font.size > 72 {
        return Err(ValidationError(format!(
            "look.font.size {} is out of range [1, 72]",
            look.font.size
        )));
    }
    Ok(())
}

fn validate_windows(win: &WindowsConfig) -> Result<(), ValidationError> {
    validate_token(&win.button_style, "windows.button_style", false)?;
    validate_token(&win.open_animation, "windows.open_animation", false)?;
    validate_token(&win.minimize_animation, "windows.minimize_animation", false)?;
    if win.corner_radius > 48 {
        return Err(ValidationError(format!(
            "windows.corner_radius {} exceeds maximum 48",
            win.corner_radius
        )));
    }
    if win.gap > 48 {
        return Err(ValidationError(format!(
            "windows.gap {} exceeds maximum 48",
            win.gap
        )));
    }
    Ok(())
}

fn validate_launcher(launcher: &LauncherConfig) -> Result<(), ValidationError> {
    validate_token(&launcher.style, "launcher.style", false)?;
    if !(ui_sizes::MENU_WIDTH.min..=ui_sizes::MENU_WIDTH.max).contains(&launcher.width) {
        return Err(ValidationError(format!(
            "launcher.width {} is out of range [{}, {}]",
            launcher.width,
            ui_sizes::MENU_WIDTH.min,
            ui_sizes::MENU_WIDTH.max
        )));
    }
    Ok(())
}

fn edge_name(edge: Edge) -> &'static str {
    match edge {
        Edge::Top => "top",
        Edge::Bottom => "bottom",
        Edge::Left => "left",
        Edge::Right => "right",
    }
}

fn validate_bars(bars: &[BarConfig]) -> Result<(), ValidationError> {
    if bars.len() > MAX_BARS {
        return Err(ValidationError(format!("more than {MAX_BARS} bars")));
    }
    let mut edge_counts = [0usize; 4];
    for (i, bar) in bars.iter().enumerate() {
        validate_bar(bar)?;
        if bars[..i].iter().any(|other| other.id == bar.id) {
            return Err(ValidationError(format!(
                "two bars have the id {:?}",
                bar.id
            )));
        }
        let edge_idx = match bar.edge {
            Edge::Top => 0,
            Edge::Bottom => 1,
            Edge::Left => 2,
            Edge::Right => 3,
        };
        edge_counts[edge_idx] += 1;
        if edge_counts[edge_idx] > MAX_BARS_PER_EDGE {
            return Err(ValidationError(format!(
                "bar[{}].edge: more than {MAX_BARS_PER_EDGE} bars on the {} edge",
                bar.id,
                edge_name(bar.edge)
            )));
        }
    }
    Ok(())
}

fn validate_bar(bar: &BarConfig) -> Result<(), ValidationError> {
    if !usable_id(&bar.id) {
        return Err(ValidationError(format!(
            "bar id {:?} must be 1 to {MAX_ID} of a-z, 0-9 and dashes",
            bar.id
        )));
    }
    if bar.part.len() > MAX_PARTS {
        return Err(ValidationError(format!(
            "bar[{}] has more than {MAX_PARTS} parts",
            bar.id
        )));
    }
    for (idx, part) in bar.part.iter().enumerate() {
        validate_part(&bar.id, idx, part)?;
    }
    bar.sizes
        .validate(&format!("bar[{}].sizes", bar.id), PART_NAMES)
        .map_err(|e| ValidationError(e.to_string()))?;
    if !(ui_sizes::BAR_SIZE.min..=ui_sizes::BAR_SIZE.max).contains(&bar.size) {
        return Err(ValidationError(format!(
            "bar[{}].size {} is out of range [{}, {}]",
            bar.id,
            bar.size,
            ui_sizes::BAR_SIZE.min,
            ui_sizes::BAR_SIZE.max
        )));
    }
    if bar.margin > ui_sizes::BAR_MARGIN.max {
        return Err(ValidationError(format!(
            "bar[{}].margin {} exceeds maximum {}",
            bar.id,
            bar.margin,
            ui_sizes::BAR_MARGIN.max
        )));
    }
    Ok(())
}

fn validate_part_text(text: &str, field: &str) -> Result<(), ValidationError> {
    check_no_control_chars(text, field)?;
    if text.len() > MAX_TEXT {
        return Err(ValidationError(format!(
            "{field} is longer than {MAX_TEXT} bytes"
        )));
    }
    Ok(())
}

fn validate_part_list(items: &[String], field: &str) -> Result<(), ValidationError> {
    if items.len() > MAX_PART_LIST {
        return Err(ValidationError(format!(
            "{field} has {} entries (max {MAX_PART_LIST})",
            items.len()
        )));
    }
    for (idx, item) in items.iter().enumerate() {
        let item_field = format!("{field}[{idx}]");
        check_no_control_chars(item, &item_field)?;
        if item.len() > MAX_PART_LIST_ITEM {
            return Err(ValidationError(format!(
                "{item_field} is longer than {MAX_PART_LIST_ITEM} bytes"
            )));
        }
    }
    Ok(())
}

fn validate_part(bar_id: &str, idx: usize, part: &PartSpec) -> Result<(), ValidationError> {
    match part {
        PartSpec::LauncherButton { icon } => {
            if let Some(icon) = icon.as_deref() {
                validate_part_text(icon, &format!("bar[{bar_id}].part[{idx}].icon"))?;
            }
        }
        PartSpec::Tasks { pinned, .. } => {
            validate_part_list(pinned, &format!("bar[{bar_id}].part[{idx}].pinned"))?;
        }
        PartSpec::PinnedApps { apps } | PartSpec::Dock { apps, .. } => {
            validate_part_list(apps, &format!("bar[{bar_id}].part[{idx}].apps"))?;
        }
        PartSpec::Search { placeholder } => {
            if let Some(placeholder) = placeholder.as_deref() {
                validate_part_text(
                    placeholder,
                    &format!("bar[{bar_id}].part[{idx}].placeholder"),
                )?;
            }
        }
        PartSpec::DockFolder { name, apps } => {
            validate_part_text(name, &format!("bar[{bar_id}].part[{idx}].name"))?;
            validate_part_list(apps, &format!("bar[{bar_id}].part[{idx}].apps"))?;
        }
        PartSpec::Spacer { .. }
        | PartSpec::Separator
        | PartSpec::Clock { .. }
        | PartSpec::Calendar { .. }
        | PartSpec::Tray { .. }
        | PartSpec::QuickSettings { .. }
        | PartSpec::Volume { .. }
        | PartSpec::Network { .. }
        | PartSpec::Battery { .. }
        | PartSpec::Media { .. }
        | PartSpec::Notifications { .. }
        | PartSpec::Drives
        | PartSpec::TaskView
        | PartSpec::ScreenShare
        | PartSpec::Recording
        | PartSpec::Workspaces { .. }
        | PartSpec::WindowTitle { .. }
        | PartSpec::AppMenu
        | PartSpec::ShowDesktop
        | PartSpec::KeyboardLayout
        | PartSpec::Island { .. }
        | PartSpec::Weather { .. }
        | PartSpec::SystemMonitor { .. } => {}
        // PartSpec is non-exhaustive: a new part type that holds text must be checked in a branch above
        _ => {}
    }
    Ok(())
}

/// Reject asset paths that escape "assets/", look like URLs/commands, or contain control chars.
fn validate_asset_path(path: &str, field: &str) -> Result<(), ValidationError> {
    check_no_control_chars(path, field)?;
    if path.contains("..") {
        return Err(ValidationError(format!(
            "{field}: path {:?} must not contain '..'",
            path
        )));
    }
    if path.starts_with('/') || path.starts_with('~') {
        return Err(ValidationError(format!(
            "{field}: path {:?} must be relative and within the preset",
            path
        )));
    }
    if path.contains(':') {
        return Err(ValidationError(format!(
            "{field}: path {:?} must not contain ':'",
            path
        )));
    }
    if path.contains('\\') {
        return Err(ValidationError(format!(
            "{field}: path {:?} must not contain '\\'",
            path
        )));
    }
    if !path.starts_with("assets/") {
        return Err(ValidationError(format!(
            "{field}: path {:?} must start with \"assets/\"",
            path
        )));
    }
    if path.split('/').any(|seg| seg.is_empty()) {
        return Err(ValidationError(format!(
            "{field}: path {:?} must not contain empty path segments",
            path
        )));
    }
    // Reject anything that looks like a command (contains shell metacharacters)
    if path
        .chars()
        .any(|c| matches!(c, '|' | '&' | ';' | '$' | '`' | '(' | ')' | '<' | '>'))
    {
        return Err(ValidationError(format!(
            "{field}: path {:?} contains shell metacharacters and is not allowed",
            path
        )));
    }
    Ok(())
}

// Known top-level keys in a preset TOML.
const KNOWN_TOP_LEVEL: &[&str] = &[
    "schema", "meta", "look", "windows", "bar", "launcher", "ui", "gpu", "sounds", "notifications",
    "taskbar", "clock", "osd",
];

fn check_no_unknown_keys(val: &toml::Value) -> Result<(), ValidationError> {
    let table = match val.as_table() {
        Some(t) => t,
        None => return Err(ValidationError("preset must be a TOML table".into())),
    };
    for key in table.keys() {
        if !KNOWN_TOP_LEVEL.contains(&key.as_str()) {
            return Err(ValidationError(format!(
                "unknown top-level key {:?}; allowed: {:?}",
                key, KNOWN_TOP_LEVEL
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Puts a text into one field of a preset.
    type TextSetter = fn(&mut Preset, &str);
    type OwnedTextSetter = fn(&mut Preset, String);

    pub(crate) const MINIMAL: &str = r##"
schema = 1
[meta]
id = "my-preset"
name = "My Preset"
author = "Me"
description = "A test preset"

[look]
mode = "dark"
accent = "#4c8dff"
icons = "Fluent-dark"
motion = 1.0
[look.font]
family = "Inter"
size = 10
[look.glass]
opacity = 0.58
blur = true
radius = 14

[windows]
buttons = "right"
button_style = "round"
corner_radius = 10
open_animation = "scale"
minimize_animation = "squash"
tiling = "off"
gap = 8

[launcher]
style = "grid-with-folders"
width = 720
recommended = true
"##;

    #[test]
    fn a_gpu_choice_per_app_loads_and_comes_back() {
        let text = format!(
            "{MINIMAL}\n[gpu.apps]\n\"org.kde.dolphin\" = \"nvidia\"\nfirefox = \"hybrid\"\n\"steam_app_1\" = \"intel\"\n"
        );
        let preset = parse(&text).expect("a preset with graphics choices must load");
        assert_eq!(preset.gpu.apps.len(), 3);
        assert_eq!(preset.gpu.apps["org.kde.dolphin"], "nvidia");
        // without the section nothing changes, and an empty one is not written out
        assert!(parse(MINIMAL).unwrap().gpu.is_empty());
        assert!(
            !toml::to_string(&parse(MINIMAL).unwrap())
                .unwrap()
                .contains("gpu")
        );
        assert_eq!(parse(&toml::to_string(&preset).unwrap()).unwrap(), preset);
    }

    #[test]
    fn the_notification_sound_can_be_switched_off() {
        assert!(parse(MINIMAL).unwrap().sounds.notifications);
        let text = format!("{MINIMAL}\n[sounds]\nnotifications = false\n");
        let preset = parse(&text).expect("a preset with sounds must load");
        assert!(!preset.sounds.notifications);
        assert_eq!(parse(&toml::to_string(&preset).unwrap()).unwrap(), preset);
        assert!(parse(&format!("{MINIMAL}\n[sounds]\nnotifications = 1\n")).is_err());
        assert!(parse(&format!("{MINIMAL}\n[sounds]\nvolume = 1\n")).is_err());
    }

    #[test]
    fn the_quiet_schedule_is_two_times() {
        let set = format!("{MINIMAL}\n[notifications]\nquiet_from = \"22:00\"\nquiet_to = \"07:00\"\nquiet_fullscreen = false\n");
        let set = parse(&set).expect("a schedule must load").notifications;
        assert_eq!((set.schedule().from, set.schedule().to, set.quiet_fullscreen), (Some(1320), Some(420), false));
        assert!(parse(MINIMAL).unwrap().notifications.quiet_fullscreen);
        for bad in ["quiet_from = \"22:00\"", "quiet_from = \"9\"\nquiet_to = \"10:00\"", "quiet_to = 5"] {
            assert!(parse(&format!("{MINIMAL}\n[notifications]\n{bad}\n")).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_notification_settings_are_read_and_checked() {
        let usual = parse(MINIMAL).unwrap().notifications;
        assert!(usual.hide_when_locked && usual.popup_seconds == 5);
        let set = format!("{MINIMAL}\n[notifications]\nhide_when_locked = false\npopup_seconds = 30\n");
        let set = parse(&set).expect("a preset with notification settings must load").notifications;
        assert!(!set.hide_when_locked && set.popup_seconds == 30);
        for bad in ["popup_seconds = 0", "popup_seconds = 61", "popup_second = 5"] {
            assert!(parse(&format!("{MINIMAL}\n[notifications]\n{bad}\n")).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_bad_gpu_section_is_refused_and_says_what_is_wrong() {
        let with = |body: &str| parse(&format!("{MINIMAL}\n[gpu.apps]\n{body}\n"));
        let err = with("firefox = \"gpu0\"").unwrap_err().0;
        assert!(
            err.contains("gpu.apps.firefox") && err.contains("nvidia"),
            "{err}"
        );
        assert!(with("firefox = \"NVIDIA\"").is_err());
        assert!(
            with("\"bad id\" = \"intel\"")
                .unwrap_err()
                .0
                .contains("gpu.apps key")
        );
        assert!(with("\"--delete\" = \"intel\"").is_err());
        assert!(with("\"\" = \"intel\"").is_err());
        assert!(with(&format!("\"{}\" = \"intel\"", "a".repeat(129))).is_err());
        // too many entries
        let many: String = (0..257).map(|i| format!("app{i} = \"intel\"\n")).collect();
        assert!(with(&many).unwrap_err().0.contains("entries"));
        // an unknown key next to apps
        assert!(parse(&format!("{MINIMAL}\n[gpu]\nsession = \"intel\"\n")).is_err());
    }

    #[test]
    fn p1_valid_minimal_loads() {
        let preset = parse(MINIMAL).expect("minimal preset must load");
        assert_eq!(preset.meta.id, "my-preset");
        assert_eq!(preset.bar.len(), 0);
    }

    #[test]
    fn p1_valid_full_loads() {
        let full = format!(
            r#"{}
[[bar]]
id = "taskbar"
screen = "all"
edge = "bottom"
size = 48
length = "fill"
align = "center"
floating = false
margin = 0
visibility = "always"

[[bar.part]]
type = "spacer"

[[bar.part]]
type = "clock"
show_date = true
use_24h = true

[[bar.part]]
type = "tray"
"#,
            MINIMAL
        );
        let preset = parse(&full).expect("full preset must load");
        assert_eq!(preset.bar.len(), 1);
        assert_eq!(preset.bar[0].part.len(), 3);
    }

    #[test]
    fn each_part_has_its_own_size_and_a_wrong_one_is_named() {
        let bar = r#"
[[bar]]
id = "main"
screen = "primary"
edge = "left"
size = 56
length = "fill"
align = "center"
floating = false
margin = 0
visibility = "always"
[[bar.part]]
type = "clock"
[bar.sizes]
icon = 28
spacing = 12
[bar.sizes.part.clock]
text = 16
"#;
        let ui = "[ui.menu]\nheight = 600\ncolumns = 5\n[ui.cursor]\nsize = 32\n";
        let preset = parse(&format!("{MINIMAL}{bar}{ui}")).expect("sizes must load");
        assert_eq!(preset.bar[0].sizes.of("clock").text, Some(16));
        assert_eq!(preset.bar[0].sizes.of("clock").icon, Some(28));
        assert_eq!(preset.ui.menu.columns, Some(5));
        // written out and read back, nothing is lost
        let again = parse(&toml::to_string(&preset).unwrap()).unwrap();
        assert_eq!(again, preset);
        for (wrong, named) in [
            (
                bar.replace("icon = 28", "icon = 500"),
                "bar[main].sizes.icon",
            ),
            (bar.replace("part.clock", "part.clok"), "clok"),
            (bar.replace("spacing = 12", "spacng = 12"), "spacng"),
            (
                bar.replace("type = \"clock\"", "type = \"clock\"\nsize = 3"),
                "size",
            ),
            (bar.replace("id = \"main\"", "id = \"x y\""), "bar id"),
            (format!("{bar}{bar}"), "two bars"),
        ] {
            let err = parse(&format!("{MINIMAL}{wrong}")).unwrap_err();
            assert!(err.0.contains(named), "wanted {named}, got: {err}");
        }
        assert!(
            parse(&format!("{MINIMAL}[ui.menu]\ncolumns = 40\n"))
                .unwrap_err()
                .0
                .contains("ui.menu.columns")
        );
    }

    #[test]
    fn notification_sizes_load_and_a_wrong_one_is_named() {
        let set = "[ui.notifications]\nwidth = 420\nicon = 32\ntext = 14\nspacing = 6\npadding = 10\nradius = 20\n";
        let preset = parse(&format!("{MINIMAL}{set}")).expect("sizes must load");
        assert_eq!(preset.ui.notifications.width, Some(420));
        assert!(
            parse(&format!("{MINIMAL}[ui.notifications]\nwidth = 9000\n"))
                .unwrap_err()
                .0
                .contains("ui.notifications.width")
        );
        assert!(parse(&format!("{MINIMAL}[ui.notifications]\nwidht = 300\n")).is_err());
    }

    #[test]
    fn an_empty_or_odd_id_is_refused() {
        for id in ["", "-x", "a b", "A", &"a".repeat(65)] {
            let bad = MINIMAL.replace("id = \"my-preset\"", &format!("id = \"{id}\""));
            assert!(
                parse(&bad).unwrap_err().0.contains("meta.id"),
                "{id:?} was accepted"
            );
        }
    }

    #[test]
    fn part_names_match_their_tags() {
        for name in PART_NAMES {
            let text = if *name == "dock-folder" {
                format!("type = \"{name}\"\nname = \"x\"")
            } else {
                format!("type = \"{name}\"")
            };
            let part: PartSpec = toml::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(part.kind(), *name);
        }
    }

    #[test]
    fn p1_unknown_key_rejected() {
        let bad = MINIMAL.replace("[launcher]", "arbitrary_key = \"evil\"\n[launcher]");
        let err = parse(&bad).unwrap_err();
        assert!(
            err.0.contains("unknown field") || err.0.contains("unknown top-level key"),
            "got: {err}"
        );
    }

    #[test]
    fn p1_out_of_range_opacity_rejected() {
        let bad = MINIMAL.replace("opacity = 0.58", "opacity = 0.1");
        let err = parse(&bad).unwrap_err();
        assert!(err.0.contains("opacity"), "got: {err}");
        assert!(err.0.contains("out of range"), "got: {err}");
    }

    #[test]
    fn p1_out_of_range_radius_rejected() {
        let bad = MINIMAL.replace("radius = 14", "radius = 33");
        let err = parse(&bad).unwrap_err();
        assert!(err.0.contains("radius"), "got: {err}");
    }

    #[test]
    fn p1_out_of_range_motion_rejected() {
        let bad = MINIMAL.replace("motion = 1.0", "motion = 3.0");
        let err = parse(&bad).unwrap_err();
        assert!(err.0.contains("motion"), "got: {err}");
    }

    #[test]
    fn p1_path_outside_preset_rejected() {
        let bad = MINIMAL.replace(
            "icons = \"Fluent-dark\"",
            "icons = \"Fluent-dark\"\nwallpaper = \"../../etc/passwd\"",
        );
        let err = parse(&bad).unwrap_err();
        assert!(err.0.contains(".."), "got: {err}");
    }

    #[test]
    fn p1_command_in_wallpaper_rejected() {
        let bad = MINIMAL.replace(
            "icons = \"Fluent-dark\"",
            "icons = \"Fluent-dark\"\nwallpaper = \"assets/$(rm -rf /)\"",
        );
        let err = parse(&bad).unwrap_err();
        assert!(
            err.0.contains("metacharacters") || err.0.contains("not allowed"),
            "got: {err}"
        );
    }

    #[test]
    fn p1_oversize_text_rejected() {
        // Build a string just over MAX_PRESET_BYTES
        let padding = "x".repeat(MAX_PRESET_BYTES + 1);
        let err = parse(&padding).unwrap_err();
        assert!(err.0.contains("too large"), "got: {err}");
    }

    #[test]
    fn p1_wrong_schema_version_rejected() {
        let bad = MINIMAL.replace("schema = 1", "schema = 99");
        let err = parse(&bad).unwrap_err();
        assert!(err.0.contains("unsupported schema version"), "got: {err}");
    }

    #[test]
    fn p1_unknown_part_type_rejected() {
        let bad = format!(
            r#"{}
[[bar]]
id = "b"
screen = "all"
edge = "bottom"
size = 48
length = "fill"
align = "center"
floating = false
margin = 0
visibility = "always"

[[bar.part]]
type = "alien-gadget"
"#,
            MINIMAL
        );
        // toml deserialisation of an unknown PartSpec variant must fail
        let err = parse(&bad).unwrap_err();
        assert!(
            err.0.contains("preset schema error") || err.0.contains("alien-gadget"),
            "got: {err}"
        );
    }

    #[test]
    fn p1_readable_error_message() {
        let bad = MINIMAL.replace("opacity = 0.58", "opacity = 0.05");
        let err = parse(&bad).unwrap_err();
        // Message must be human-readable (non-empty, mentions the field)
        assert!(!err.0.is_empty());
        assert!(err.0.contains("opacity"), "got: {err}");
    }

    fn base_preset() -> Preset {
        parse(MINIMAL).expect("MINIMAL preset must parse")
    }

    fn sample_bar(id: &str, edge: Edge) -> BarConfig {
        BarConfig {
            id: id.into(),
            screen: BarScreen::All,
            edge,
            size: 48,
            length: BarLength::Fill,
            align: BarAlign::Center,
            floating: false,
            margin: 0,
            visibility: BarVisibility::Always,
            part: Vec::new(),
            sizes: BarSizes::default(),
        }
    }

    fn assert_field_rejected(preset: &Preset, field: &str) {
        let err = validate(preset).unwrap_err();
        assert!(err.0.contains(field), "expected {field}, got: {err}");
    }

    #[test]
    fn accent_requires_hash_and_6_or_8_hex_digits() {
        for good in ["#4c8dff", "#4C8DFF", "#4c8dff80"] {
            let mut preset = base_preset();
            preset.look.accent = good.into();
            validate(&preset).unwrap_or_else(|e| panic!("{good:?} should pass: {e}"));
        }
        for bad in [
            "--delete",
            "4c8dff",
            "#fff",
            "#12345",
            "#1234567",
            "#123456789",
            "#4c8dfg",
            "",
        ] {
            let mut preset = base_preset();
            preset.look.accent = bad.into();
            assert_field_rejected(&preset, "look.accent");
        }
    }

    #[test]
    fn control_characters_rejected_in_every_string_field() {
        let mut good = base_preset();
        good.look.wallpaper = Some("assets/wall.png".into());
        let mut good_bar = sample_bar("main", Edge::Bottom);
        good_bar.part = vec![
            PartSpec::LauncherButton {
                icon: Some("start-here".into()),
            },
            PartSpec::Tasks {
                pinned: vec!["firefox".into()],
                group: true,
                thumbnails: true,
            },
            PartSpec::PinnedApps {
                apps: vec!["org.kde.dolphin".into()],
            },
            PartSpec::Search {
                placeholder: Some("Search apps".into()),
            },
            PartSpec::Dock {
                apps: vec!["firefox".into()],
                magnify: true,
            },
            PartSpec::DockFolder {
                name: "Tools".into(),
                apps: vec!["kitty".into()],
            },
        ];
        good.bar.push(good_bar);
        validate(&good).expect("clean strings in all fields must pass");

        let mutators: [(&str, TextSetter); 11] = [
            ("meta.name", |p, v| p.meta.name = v.into()),
            ("meta.author", |p, v| p.meta.author = v.into()),
            ("meta.description", |p, v| p.meta.description = v.into()),
            ("look.accent", |p, v| p.look.accent = format!("#4c8d{v}")),
            ("look.icons", |p, v| p.look.icons = v.into()),
            ("look.font.family", |p, v| p.look.font.family = v.into()),
            ("look.wallpaper", |p, v| {
                p.look.wallpaper = Some(format!("assets/{v}.png"));
            }),
            ("windows.button_style", |p, v| {
                p.windows.button_style = v.into()
            }),
            ("windows.open_animation", |p, v| {
                p.windows.open_animation = v.into();
            }),
            ("windows.minimize_animation", |p, v| {
                p.windows.minimize_animation = v.into();
            }),
            ("launcher.style", |p, v| p.launcher.style = v.into()),
        ];

        for ctrl in ["a\0b", "a\nb", "a\tb"] {
            for (field, mutate) in mutators {
                let mut preset = base_preset();
                mutate(&mut preset, ctrl);
                assert_field_rejected(&preset, field);
            }

            for (field, part) in [
                (
                    "icon",
                    PartSpec::LauncherButton {
                        icon: Some(ctrl.into()),
                    },
                ),
                (
                    "pinned",
                    PartSpec::Tasks {
                        pinned: vec![ctrl.into()],
                        group: true,
                        thumbnails: true,
                    },
                ),
                (
                    "apps",
                    PartSpec::PinnedApps {
                        apps: vec![ctrl.into()],
                    },
                ),
                (
                    "placeholder",
                    PartSpec::Search {
                        placeholder: Some(ctrl.into()),
                    },
                ),
                (
                    "apps",
                    PartSpec::Dock {
                        apps: vec![ctrl.into()],
                        magnify: true,
                    },
                ),
                (
                    "name",
                    PartSpec::DockFolder {
                        name: ctrl.into(),
                        apps: vec!["firefox".into()],
                    },
                ),
                (
                    "apps",
                    PartSpec::DockFolder {
                        name: "Tools".into(),
                        apps: vec![ctrl.into()],
                    },
                ),
            ] {
                let mut preset = base_preset();
                let mut bar = sample_bar("main", Edge::Bottom);
                bar.part.push(part);
                preset.bar.push(bar);
                assert_field_rejected(&preset, field);
            }
        }

        // Also check control characters decoded from TOML escape sequences via parse().
        let bad_toml = MINIMAL.replace("name = \"My Preset\"", r#"name = "Bad\nName""#);
        let err = parse(&bad_toml).unwrap_err();
        assert!(err.0.contains("meta.name"), "got: {err}");
    }

    #[test]
    fn token_fields_enforce_length_and_charset() {
        let mut good = base_preset();
        good.look.icons = "Fluent-dark_1.0".into();
        good.look.font.family = "Noto Sans 1.0_a-b".into();
        good.windows.button_style = "a".repeat(64);
        good.windows.open_animation = "scale".into();
        good.windows.minimize_animation = "squash".into();
        good.launcher.style = "grid-with-folders".into();
        validate(&good).expect("valid token fields must pass");

        let too_long = "a".repeat(65);
        let mutators: [(&str, OwnedTextSetter); 5] = [
            ("look.icons", |p, v| p.look.icons = v),
            ("windows.button_style", |p, v| p.windows.button_style = v),
            ("windows.open_animation", |p, v| {
                p.windows.open_animation = v
            }),
            ("windows.minimize_animation", |p, v| {
                p.windows.minimize_animation = v;
            }),
            ("launcher.style", |p, v| p.launcher.style = v),
        ];
        for (field, mutate) in mutators {
            for bad in ["", &too_long, "has space", "bad/slash", "bad;cmd"] {
                let mut preset = base_preset();
                mutate(&mut preset, bad.into());
                assert_field_rejected(&preset, field);
            }
        }

        for bad in ["", &too_long, "Inter;evil", "Inter/bold"] {
            let mut preset = base_preset();
            preset.look.font.family = bad.into();
            assert_field_rejected(&preset, "look.font.family");
        }
    }

    #[test]
    fn part_string_lists_and_text_enforce_limits() {
        let ok_list = vec!["a".repeat(128); 64];
        let ok_text = "x".repeat(MAX_TEXT);
        let mut good = base_preset();
        let mut bar = sample_bar("main", Edge::Bottom);
        bar.part = vec![
            PartSpec::LauncherButton {
                icon: Some(ok_text.clone()),
            },
            PartSpec::Tasks {
                pinned: ok_list.clone(),
                group: true,
                thumbnails: true,
            },
            PartSpec::PinnedApps {
                apps: ok_list.clone(),
            },
            PartSpec::Search {
                placeholder: Some(ok_text.clone()),
            },
            PartSpec::Dock {
                apps: ok_list.clone(),
                magnify: true,
            },
            PartSpec::DockFolder {
                name: ok_text.clone(),
                apps: ok_list,
            },
        ];
        good.bar.push(bar);
        validate(&good).expect("part strings at exact limits must pass");

        let too_many = vec!["app".into(); 65];
        let too_long_item = vec!["a".repeat(129)];
        let too_long_text = "x".repeat(MAX_TEXT + 1);
        for (field, bad_part) in [
            (
                "pinned",
                PartSpec::Tasks {
                    pinned: too_many.clone(),
                    group: true,
                    thumbnails: true,
                },
            ),
            (
                "pinned",
                PartSpec::Tasks {
                    pinned: too_long_item.clone(),
                    group: true,
                    thumbnails: true,
                },
            ),
            (
                "apps",
                PartSpec::PinnedApps {
                    apps: too_many.clone(),
                },
            ),
            (
                "apps",
                PartSpec::PinnedApps {
                    apps: too_long_item.clone(),
                },
            ),
            (
                "apps",
                PartSpec::Dock {
                    apps: too_many.clone(),
                    magnify: true,
                },
            ),
            (
                "apps",
                PartSpec::Dock {
                    apps: too_long_item.clone(),
                    magnify: true,
                },
            ),
            (
                "apps",
                PartSpec::DockFolder {
                    name: "Tools".into(),
                    apps: too_many,
                },
            ),
            (
                "apps",
                PartSpec::DockFolder {
                    name: "Tools".into(),
                    apps: too_long_item,
                },
            ),
            (
                "icon",
                PartSpec::LauncherButton {
                    icon: Some(too_long_text.clone()),
                },
            ),
            (
                "placeholder",
                PartSpec::Search {
                    placeholder: Some(too_long_text.clone()),
                },
            ),
            (
                "name",
                PartSpec::DockFolder {
                    name: too_long_text,
                    apps: Vec::new(),
                },
            ),
        ] {
            let mut preset = base_preset();
            let mut bar = sample_bar("main", Edge::Bottom);
            bar.part.push(bad_part);
            preset.bar.push(bar);
            assert_field_rejected(&preset, field);
        }
    }

    #[test]
    fn at_most_four_bars_per_edge() {
        let mut good = base_preset();
        for (edge_idx, edge) in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right]
            .into_iter()
            .enumerate()
        {
            for n in 0..4 {
                good.bar
                    .push(sample_bar(&format!("bar-{edge_idx}-{n}"), edge));
            }
        }
        validate(&good).expect("4 bars on each edge (16 total) must pass");

        let mut bad = base_preset();
        for n in 0..5 {
            bad.bar
                .push(sample_bar(&format!("bottom-{n}"), Edge::Bottom));
        }
        assert_field_rejected(&bad, "edge");
    }

    #[test]
    fn asset_path_must_be_safe_under_assets() {
        for good in ["assets/wall.png", "assets/sub/dir/bg.jpg"] {
            let mut preset = base_preset();
            preset.look.wallpaper = Some(good.into());
            validate(&preset).unwrap_or_else(|e| panic!("{good:?} should pass: {e}"));
        }

        for bad in [
            "wall.png",
            "assets_extra/wall.png",
            "/etc/wall.png",
            "~/wall.png",
            "https://example.com/wall.png",
            "assets/foo:bar.png",
            "assets\\wall.png",
            "assets/",
            "assets//wall.png",
            "assets/sub/",
            "assets/../secret.png",
        ] {
            let mut preset = base_preset();
            preset.look.wallpaper = Some(bad.into());
            assert_field_rejected(&preset, "look.wallpaper");
        }
    }
}

#[cfg(test)]
mod thumbnail_setting_tests {
    use super::*;

    /// The task list of a preset with one more bar, whose part is `extra` (a `tasks` part, with or without the setting).
    fn tasks_of(extra: &str) -> PartSpec {
        let text = format!("{}\n[[bar]]\nid = \"tasks-bar\"\nscreen = \"primary\"\nedge = \"bottom\"\nsize = 40\nlength = \"fill\"\nalign = \"center\"\nfloating = false\nmargin = 0\nvisibility = \"always\"\n[[bar.part]]\ntype = \"tasks\"\n{extra}", crate::tests::MINIMAL);
        let preset = parse(&text).expect("a preset");
        preset.bar.iter().flat_map(|b| b.part.clone()).find(|p| matches!(p, PartSpec::Tasks { .. })).expect("a tasks part")
    }

    #[test]
    fn a_tasks_part_shows_cards_unless_turned_off() {
        assert!(matches!(tasks_of(""), PartSpec::Tasks { thumbnails: true, .. }));
        assert!(matches!(tasks_of("thumbnails = false\n"), PartSpec::Tasks { thumbnails: false, .. }));
    }
}
