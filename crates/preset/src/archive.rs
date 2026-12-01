//! Deterministic `.zpreset` ZIP export and hardened import.

use std::fmt;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use shell_model::preset::Preset;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

pub const MAX_ARCHIVE_FILES: usize = 100;
pub const MAX_UNPACKED_BYTES: u64 = 50 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchiveError {
    Io(String),
    Zip(String),
    Rejected(String),
}

impl fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(msg) => write!(f, "i/o error: {msg}"),
            Self::Zip(msg) => write!(f, "zip error: {msg}"),
            Self::Rejected(msg) => write!(f, "archive rejected: {msg}"),
        }
    }
}

impl std::error::Error for ArchiveError {}

/// Exports a preset directory (`preset.toml` + optional `assets/`) into a deterministic `.zpreset` ZIP.
pub fn export_zpreset(preset_dir: &Path, out_file: &Path) -> Result<Preset, ArchiveError> {
    let toml_path = preset_dir.join("preset.toml");
    let toml_text = fs::read_to_string(&toml_path).map_err(|e| ArchiveError::Io(e.to_string()))?;
    let preset = crate::parse(&toml_text).map_err(|e| ArchiveError::Rejected(e.0))?;

    let mut entries: Vec<(String, Vec<u8>)> = vec![("preset.toml".into(), toml_text.into_bytes())];

    let assets_dir = preset_dir.join("assets");
    if assets_dir.is_dir() {
        let mut asset_paths = Vec::new();
        collect_files(&assets_dir, &assets_dir, &mut asset_paths)?;
        asset_paths.sort();
        for rel in asset_paths {
            let rel_str = format!("assets/{}", rel.to_string_lossy().replace('\\', "/"));
            let data =
                fs::read(assets_dir.join(&rel)).map_err(|e| ArchiveError::Io(e.to_string()))?;
            validate_image_bytes(&rel_str, &data)?;
            entries.push((rel_str, data));
        }
    }

    if entries.len() > MAX_ARCHIVE_FILES {
        return Err(ArchiveError::Rejected(format!(
            "too many files ({}; max {MAX_ARCHIVE_FILES})",
            entries.len()
        )));
    }

    if let Some(parent) = out_file.parent() {
        fs::create_dir_all(parent).map_err(|e| ArchiveError::Io(e.to_string()))?;
    }
    let file = File::create(out_file).map_err(|e| ArchiveError::Io(e.to_string()))?;
    let mut writer = ZipWriter::new(file);

    let opts = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(DateTime::default_for_write())
        .unix_permissions(0o644);

    for (name, bytes) in entries {
        writer
            .start_file(name, opts)
            .map_err(|e| ArchiveError::Zip(e.to_string()))?;
        writer
            .write_all(&bytes)
            .map_err(|e| ArchiveError::Io(e.to_string()))?;
    }

    writer
        .finish()
        .map_err(|e| ArchiveError::Zip(e.to_string()))?;
    Ok(preset)
}

/// Imports a `.zpreset` archive into `dest_parent/<preset.meta.id>/`, rejecting hostile archives.
pub fn import_zpreset(
    archive_path: &Path,
    dest_parent: &Path,
) -> Result<(Preset, PathBuf), ArchiveError> {
    let file = File::open(archive_path).map_err(|e| ArchiveError::Io(e.to_string()))?;
    let mut archive = ZipArchive::new(file).map_err(|e| ArchiveError::Zip(e.to_string()))?;

    if archive.len() > MAX_ARCHIVE_FILES {
        return Err(ArchiveError::Rejected(format!(
            "archive has {} entries (max {MAX_ARCHIVE_FILES})",
            archive.len()
        )));
    }

    let mut total_unpacked: u64 = 0;
    let mut extracted: Vec<(String, Vec<u8>)> = Vec::new();
    let mut preset_text: Option<String> = None;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| ArchiveError::Zip(e.to_string()))?;

        if let Some(mode) = entry.unix_mode()
            && (mode & 0o170000) == 0o120000
        {
            return Err(ArchiveError::Rejected(format!(
                "symlink entry {:?} is not allowed",
                entry.name()
            )));
        }

        if entry.is_symlink() {
            return Err(ArchiveError::Rejected(format!(
                "symlink entry {:?} is not allowed",
                entry.name()
            )));
        }

        let name = entry.name().to_owned();
        validate_archive_entry_path(&name, entry.is_dir())?;
        if entry.is_dir() {
            continue;
        }

        let remaining = MAX_UNPACKED_BYTES.saturating_sub(total_unpacked);
        let mut buf = Vec::new();
        entry
            .by_ref()
            .take(remaining + 1)
            .read_to_end(&mut buf)
            .map_err(|e| ArchiveError::Io(e.to_string()))?;

        total_unpacked = total_unpacked.saturating_add(buf.len() as u64);
        if total_unpacked > MAX_UNPACKED_BYTES {
            return Err(ArchiveError::Rejected(format!(
                "unpacked archive exceeds {MAX_UNPACKED_BYTES} bytes"
            )));
        }

        if name == "preset.toml" {
            let text = String::from_utf8(buf.clone())
                .map_err(|_| ArchiveError::Rejected("preset.toml is not valid UTF-8".into()))?;
            preset_text = Some(text);
        } else {
            validate_image_bytes(&name, &buf)?;
        }

        extracted.push((name, buf));
    }

    let toml_text = preset_text
        .ok_or_else(|| ArchiveError::Rejected("archive is missing preset.toml".into()))?;
    let preset = crate::parse(&toml_text).map_err(|e| ArchiveError::Rejected(e.0))?;

    let target_dir = dest_parent.join(&preset.meta.id);
    // a downloaded file must not replace a preset the person already has
    if target_dir.exists() {
        return Err(ArchiveError::Rejected(format!(
            "a preset called {:?} is already installed",
            preset.meta.id
        )));
    }
    let staging_dir = dest_parent.join(format!(".import-staging-{}", preset.meta.id));
    if staging_dir.exists() {
        let _ = fs::remove_dir_all(&staging_dir);
    }
    fs::create_dir_all(&staging_dir).map_err(|e| ArchiveError::Io(e.to_string()))?;

    for (rel, bytes) in extracted {
        let out_path = staging_dir.join(&rel);
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| ArchiveError::Io(e.to_string()))?;
        }
        fs::write(&out_path, bytes).map_err(|e| ArchiveError::Io(e.to_string()))?;
    }

    fs::rename(&staging_dir, &target_dir).map_err(|e| ArchiveError::Io(e.to_string()))?;

    Ok((preset, target_dir))
}

fn collect_files(base: &Path, current: &Path, out: &mut Vec<PathBuf>) -> Result<(), ArchiveError> {
    for entry in fs::read_dir(current).map_err(|e| ArchiveError::Io(e.to_string()))? {
        let entry = entry.map_err(|e| ArchiveError::Io(e.to_string()))?;
        let meta =
            fs::symlink_metadata(entry.path()).map_err(|e| ArchiveError::Io(e.to_string()))?;
        if meta.file_type().is_symlink() {
            return Err(ArchiveError::Rejected(format!(
                "symlink {:?} is not allowed in preset assets",
                entry.path()
            )));
        }
        if meta.is_dir() {
            collect_files(base, &entry.path(), out)?;
        } else if meta.is_file() {
            let rel = entry
                .path()
                .strip_prefix(base)
                .map_err(|e| ArchiveError::Io(e.to_string()))?
                .to_path_buf();
            out.push(rel);
        }
    }
    Ok(())
}

fn validate_archive_entry_path(name: &str, is_dir: bool) -> Result<(), ArchiveError> {
    if name.is_empty() || name.starts_with('/') || name.contains('\\') || name.contains('\0') {
        return Err(ArchiveError::Rejected(format!("invalid path {name:?}")));
    }
    let path = Path::new(name);
    for comp in path.components() {
        match comp {
            Component::Normal(_) => {}
            _ => {
                return Err(ArchiveError::Rejected(format!(
                    "unsafe path component in {name:?}"
                )));
            }
        }
    }
    if is_dir {
        if name == "assets/" || name.starts_with("assets/") {
            return Ok(());
        }
        return Err(ArchiveError::Rejected(format!(
            "unexpected directory {name:?}"
        )));
    }
    if name == "preset.toml" || name.starts_with("assets/") {
        Ok(())
    } else {
        Err(ArchiveError::Rejected(format!(
            "unexpected file {name:?}; only preset.toml and assets/* are allowed"
        )))
    }
}

fn validate_image_bytes(name: &str, bytes: &[u8]) -> Result<(), ArchiveError> {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".png") {
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err(ArchiveError::Rejected(format!(
                "{name} is not a valid PNG image"
            )));
        }
        Ok(())
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        if !bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            return Err(ArchiveError::Rejected(format!(
                "{name} is not a valid JPEG image"
            )));
        }
        Ok(())
    } else if lower.ends_with(".svg") {
        let text = std::str::from_utf8(bytes)
            .map_err(|_| ArchiveError::Rejected(format!("{name} is not valid UTF-8 SVG")))?;
        let lower_svg = text.to_ascii_lowercase();
        if !lower_svg.contains("<svg") {
            return Err(ArchiveError::Rejected(format!(
                "{name} does not contain an <svg> element"
            )));
        }
        let sanitized = lower_svg
            .replace("http://www.w3.org/2000/svg", "")
            .replace("http://www.w3.org/1999/xlink", "");
        for forbidden in [
            "<script",
            "<foreignobject",
            "javascript:",
            "data:",
            "http://",
            "https://",
            "file://",
            "ftp://",
            "href=\"//",
            "href='//",
        ] {
            if sanitized.contains(forbidden) {
                return Err(ArchiveError::Rejected(format!(
                    "{name} contains forbidden SVG construct {forbidden:?}"
                )));
            }
        }
        // Reject any inline event-handler attributes (on<name>=).
        if has_svg_event_handler(&sanitized) {
            return Err(ArchiveError::Rejected(format!(
                "{name} contains forbidden SVG event handler attribute"
            )));
        }
        Ok(())
    } else {
        Err(ArchiveError::Rejected(format!(
            "{name} has unsupported asset extension; only PNG, JPEG, or SVG are allowed"
        )))
    }
}

fn has_svg_event_handler(lower_svg: &str) -> bool {
    let bytes = lower_svg.as_bytes();
    for i in 0..bytes.len() {
        if i + 3 < bytes.len() && &bytes[i..i + 2] == b"on" {
            let prev_is_delim =
                i == 0 || bytes[i - 1].is_ascii_whitespace() || bytes[i - 1] == b'<';
            if !prev_is_delim {
                continue;
            }
            let mut j = i + 2;
            while j < bytes.len() && bytes[j].is_ascii_alphabetic() {
                j += 1;
            }
            if j > i + 2 {
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'=' {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_TOML: &str = r##"
schema = 1
[meta]
id = "archive-test"
name = "Archive Test"
author = "Zohara"
description = "Test archive preset"

[look]
mode = "dark"
accent = "#4c8dff"
icons = "Fluent-dark"
wallpaper = "assets/wall.png"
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

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zohara-p3-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn png_bytes() -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
        b.extend_from_slice(&[0u8; 16]);
        b
    }

    #[test]
    fn p3_round_trip_byte_stable() {
        let dir = temp_dir("roundtrip");
        let src = dir.join("src");
        fs::create_dir_all(src.join("assets")).unwrap();
        fs::write(src.join("preset.toml"), SAMPLE_TOML).unwrap();
        fs::write(src.join("assets/wall.png"), png_bytes()).unwrap();
        fs::write(
            src.join("assets/icon.svg"),
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>",
        )
        .unwrap();

        let z1 = dir.join("out1.zpreset");
        export_zpreset(&src, &z1).unwrap();
        let bytes1 = fs::read(&z1).unwrap();

        let imported_parent = dir.join("imported");
        let (preset, imported_dir) = import_zpreset(&z1, &imported_parent).unwrap();
        assert_eq!(preset.meta.id, "archive-test");

        let z2 = dir.join("out2.zpreset");
        export_zpreset(&imported_dir, &z2).unwrap();
        let bytes2 = fs::read(&z2).unwrap();

        assert_eq!(bytes1, bytes2, "re-exported .zpreset must be byte-stable");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn p3_rejects_path_escape() {
        let dir = temp_dir("escape");
        let zip_path = dir.join("evil.zpreset");
        {
            let f = File::create(&zip_path).unwrap();
            let mut w = ZipWriter::new(f);
            w.start_file("../escape.txt", SimpleFileOptions::default())
                .unwrap();
            w.write_all(b"pwned").unwrap();
            w.finish().unwrap();
        }
        let err = import_zpreset(&zip_path, &dir.join("out")).unwrap_err();
        assert!(matches!(err, ArchiveError::Rejected(_)));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn p3_rejects_symlink() {
        let dir = temp_dir("symlink");
        let zip_path = dir.join("link.zpreset");
        {
            let f = File::create(&zip_path).unwrap();
            let mut w = ZipWriter::new(f);
            let opts = SimpleFileOptions::default().unix_permissions(0o120777);
            w.start_file("assets/wall.png", opts).unwrap();
            w.write_all(b"/etc/passwd").unwrap();
            w.finish().unwrap();
        }
        let err = import_zpreset(&zip_path, &dir.join("out")).unwrap_err();
        assert!(matches!(err, ArchiveError::Rejected(_)));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn p3_rejects_oversize_or_too_many_files() {
        let dir = temp_dir("many");
        let zip_path = dir.join("many.zpreset");
        {
            let f = File::create(&zip_path).unwrap();
            let mut w = ZipWriter::new(f);
            for i in 0..=MAX_ARCHIVE_FILES {
                w.start_file(format!("assets/f{i}.png"), SimpleFileOptions::default())
                    .unwrap();
                w.write_all(&png_bytes()).unwrap();
            }
            w.finish().unwrap();
        }
        let err = import_zpreset(&zip_path, &dir.join("out")).unwrap_err();
        assert!(matches!(err, ArchiveError::Rejected(_)));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn p3_rejects_fake_image() {
        let dir = temp_dir("fakeimg");
        let zip_path = dir.join("fake.zpreset");
        {
            let f = File::create(&zip_path).unwrap();
            let mut w = ZipWriter::new(f);
            w.start_file("preset.toml", SimpleFileOptions::default())
                .unwrap();
            w.write_all(SAMPLE_TOML.as_bytes()).unwrap();
            w.start_file("assets/wall.png", SimpleFileOptions::default())
                .unwrap();
            w.write_all(b"NOT_A_PNG_FILE").unwrap();
            w.finish().unwrap();
        }
        let err = import_zpreset(&zip_path, &dir.join("out")).unwrap_err();
        assert!(matches!(err, ArchiveError::Rejected(_)));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn p3_rejects_svg_with_script_or_external_ref() {
        let dir = temp_dir("badsvg");
        let zip_path = dir.join("badsvg.zpreset");
        {
            let f = File::create(&zip_path).unwrap();
            let mut w = ZipWriter::new(f);
            w.start_file("preset.toml", SimpleFileOptions::default())
                .unwrap();
            w.write_all(SAMPLE_TOML.as_bytes()).unwrap();
            w.start_file("assets/icon.svg", SimpleFileOptions::default())
                .unwrap();
            w.write_all(b"<svg><script>alert(1)</script></svg>")
                .unwrap();
            w.finish().unwrap();
        }
        let err = import_zpreset(&zip_path, &dir.join("out")).unwrap_err();
        assert!(matches!(err, ArchiveError::Rejected(_)));
        let _ = fs::remove_dir_all(&dir);
    }
}
