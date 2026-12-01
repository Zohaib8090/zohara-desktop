//! Preset parser, validator, and versioning.
//! Operates entirely on `shell_model::preset::Preset` (plain Rust types).
//! Safety rules (from PRESETS.md) enforced here; see `validate()`.

pub mod archive;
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
        if text.len() > MAX_TEXT {
            return Err(ValidationError(format!(
                "{field} is longer than {MAX_TEXT} bytes"
            )));
        }
    }

    validate_look(&preset.look)?;
    validate_windows(&preset.windows)?;
    if !(320..=1600).contains(&preset.launcher.width) {
        return Err(ValidationError(format!(
            "launcher.width {} is out of range [320, 1600]",
            preset.launcher.width
        )));
    }
    if preset.bar.len() > MAX_BARS {
        return Err(ValidationError(format!("more than {MAX_BARS} bars")));
    }
    for (i, bar) in preset.bar.iter().enumerate() {
        validate_bar(bar)?;
        if preset.bar[..i].iter().any(|other| other.id == bar.id) {
            return Err(ValidationError(format!(
                "two bars have the id {:?}",
                bar.id
            )));
        }
    }
    preset
        .ui
        .validate()
        .map_err(|e| ValidationError(e.to_string()))?;

    Ok(())
}

const MAX_ID: usize = 64;
const MAX_TEXT: usize = 512;
const MAX_BARS: usize = 16;
const MAX_PARTS: usize = 64;

/// Safe as a file name and as a style class.
fn usable_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && !id.starts_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn validate_look(look: &LookConfig) -> Result<(), ValidationError> {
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
    bar.sizes
        .validate(&format!("bar[{}].sizes", bar.id), PART_NAMES)
        .map_err(|e| ValidationError(e.to_string()))?;
    if !(24..=128).contains(&bar.size) {
        return Err(ValidationError(format!(
            "bar[{}].size {} is out of range [24, 128]",
            bar.id, bar.size
        )));
    }
    if bar.margin > 128 {
        return Err(ValidationError(format!(
            "bar[{}].margin {} exceeds maximum 128",
            bar.id, bar.margin
        )));
    }
    Ok(())
}

/// Reject asset paths that contain "..", are absolute, or look like commands.
fn validate_asset_path(path: &str, field: &str) -> Result<(), ValidationError> {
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
const KNOWN_TOP_LEVEL: &[&str] = &["schema", "meta", "look", "windows", "bar", "launcher", "ui"];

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

    const MINIMAL: &str = r##"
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
}
