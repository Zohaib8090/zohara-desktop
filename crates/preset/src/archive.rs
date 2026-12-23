//! Deterministic `.zpreset` ZIP export and hardened import.

use std::fmt;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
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
        validate_svg_xml(name, text)
    } else {
        Err(ArchiveError::Rejected(format!(
            "{name} has unsupported asset extension; only PNG, JPEG, or SVG are allowed"
        )))
    }
}

const ALLOWED_SVG_ELEMENTS: &[&str] = &[
    "svg",
    "g",
    "defs",
    "symbol",
    "title",
    "desc",
    "path",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "lineargradient",
    "radialgradient",
    "stop",
    "clippath",
    "mask",
];

const ALLOWED_SVG_ATTRS: &[&str] = &[
    "xmlns",
    "id",
    "class",
    "viewbox",
    "width",
    "height",
    "x",
    "y",
    "x1",
    "y1",
    "x2",
    "y2",
    "cx",
    "cy",
    "r",
    "rx",
    "ry",
    "d",
    "points",
    "fill",
    "fill-opacity",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-opacity",
    "stroke-dasharray",
    "stroke-dashoffset",
    "opacity",
    "transform",
    "gradientunits",
    "gradienttransform",
    "spreadmethod",
    "offset",
    "stop-color",
    "stop-opacity",
    "clip-path",
    "clip-rule",
    "mask",
    "preserveaspectratio",
    "version",
    "baseprofile",
];

fn local_name_lower(raw: &[u8]) -> Result<String, ArchiveError> {
    let s = std::str::from_utf8(raw)
        .map_err(|_| ArchiveError::Rejected("non-UTF-8 XML name in SVG".into()))?;
    let local = s.rsplit(':').next().unwrap_or(s);
    Ok(local.to_ascii_lowercase())
}

fn validate_svg_start(
    name: &str,
    e: &BytesStart<'_>,
    is_root: bool,
) -> Result<String, ArchiveError> {
    let elem = local_name_lower(e.name().as_ref())?;
    if is_root && elem != "svg" {
        return Err(ArchiveError::Rejected(format!(
            "{name} root element must be <svg>, got <{elem}>"
        )));
    }
    if !ALLOWED_SVG_ELEMENTS.contains(&elem.as_str()) {
        return Err(ArchiveError::Rejected(format!(
            "{name} contains disallowed SVG element <{elem}>"
        )));
    }

    for attr_res in e.attributes() {
        let attr = attr_res.map_err(|err| {
            ArchiveError::Rejected(format!("{name} has malformed SVG attribute: {err}"))
        })?;
        let raw_key = std::str::from_utf8(attr.key.as_ref())
            .map_err(|_| ArchiveError::Rejected(format!("{name} has non-UTF-8 attribute name")))?
            .to_ascii_lowercase();
        let local_key = local_name_lower(attr.key.as_ref())?;

        if local_key.starts_with("on") {
            return Err(ArchiveError::Rejected(format!(
                "{name} contains disallowed event attribute {local_key:?}"
            )));
        }

        let is_xmlns = raw_key == "xmlns" || raw_key.starts_with("xmlns:");
        if !is_xmlns && !ALLOWED_SVG_ATTRS.contains(&local_key.as_str()) {
            return Err(ArchiveError::Rejected(format!(
                "{name} contains disallowed SVG attribute {raw_key:?}"
            )));
        }

        let decoded = attr
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(|err| {
                ArchiveError::Rejected(format!("{name} has invalid entity in attribute: {err}"))
            })?
            .to_ascii_lowercase();

        if is_xmlns {
            if decoded != "http://www.w3.org/2000/svg" && decoded != "http://www.w3.org/1999/xlink"
            {
                return Err(ArchiveError::Rejected(format!(
                    "{name} has disallowed XML namespace {decoded:?}"
                )));
            }
            continue;
        }

        for bad in [
            "javascript:",
            "data:",
            "http:",
            "https:",
            "file:",
            "ftp:",
            "//",
        ] {
            if decoded.contains(bad) {
                return Err(ArchiveError::Rejected(format!(
                    "{name} contains disallowed URI/scheme {bad:?} in attribute {raw_key:?}"
                )));
            }
        }

        // Only local fragment references url(#id) are allowed in presentation attributes.
        if let Some(rest) = decoded.split("url(").nth(1) {
            let inner = rest
                .split(')')
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches(&['\'', '"'][..]);
            if !inner.starts_with('#') {
                return Err(ArchiveError::Rejected(format!(
                    "{name} contains non-local url() reference in {raw_key:?}"
                )));
            }
        }
    }

    Ok(elem)
}

fn validate_svg_xml(name: &str, text: &str) -> Result<(), ArchiveError> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().check_end_names = true;

    let mut seen_root = false;
    let mut stack: Vec<String> = Vec::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let elem = validate_svg_start(name, &e, !seen_root)?;
                seen_root = true;
                stack.push(elem);
            }
            Ok(Event::Empty(e)) => {
                validate_svg_start(name, &e, !seen_root)?;
                seen_root = true;
            }
            Ok(Event::End(e)) => {
                let elem = local_name_lower(e.name().as_ref())?;
                if stack.pop().as_deref() != Some(elem.as_str()) {
                    return Err(ArchiveError::Rejected(format!(
                        "{name} has mismatched closing tag </{elem}>"
                    )));
                }
            }
            Ok(Event::Text(e)) => {
                let decoded = e.decode().map_err(|err| {
                    ArchiveError::Rejected(format!("{name} has invalid XML text: {err}"))
                })?;
                if !decoded.trim().is_empty() {
                    let parent = stack.last().map(String::as_str).unwrap_or("");
                    if parent != "title" && parent != "desc" {
                        return Err(ArchiveError::Rejected(format!(
                            "{name} contains unexpected text content inside <{parent}>"
                        )));
                    }
                }
            }
            Ok(Event::Decl(_) | Event::Comment(_)) => {}
            Ok(Event::CData(_)) => {
                return Err(ArchiveError::Rejected(format!(
                    "{name} contains disallowed CDATA section"
                )));
            }
            Ok(Event::DocType(_)) => {
                return Err(ArchiveError::Rejected(format!(
                    "{name} contains disallowed DOCTYPE declaration"
                )));
            }
            Ok(Event::PI(_)) => {
                return Err(ArchiveError::Rejected(format!(
                    "{name} contains disallowed XML processing instruction"
                )));
            }
            Ok(Event::GeneralRef(e)) => {
                let ref_name = std::str::from_utf8(e.as_ref()).unwrap_or("");
                if !matches!(ref_name, "lt" | "gt" | "amp" | "quot" | "apos")
                    && !ref_name.starts_with('#')
                {
                    return Err(ArchiveError::Rejected(format!(
                        "{name} contains disallowed XML entity &{ref_name};"
                    )));
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => {
                return Err(ArchiveError::Rejected(format!(
                    "{name} is not valid XML: {err}"
                )));
            }
        }
    }

    if !seen_root || !stack.is_empty() {
        return Err(ArchiveError::Rejected(format!(
            "{name} does not contain a complete <svg> document"
        )));
    }
    Ok(())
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
            w.start_file("preset.toml", SimpleFileOptions::default())
                .unwrap();
            w.write_all(SAMPLE_TOML.as_bytes()).unwrap();
            w.start_file("../escape.txt", SimpleFileOptions::default())
                .unwrap();
            w.write_all(b"pwned").unwrap();
            w.finish().unwrap();
        }
        let err = import_zpreset(&zip_path, &dir.join("out")).unwrap_err();
        let msg = err.to_string();
        assert!(
            matches!(err, ArchiveError::Rejected(_)) && msg.contains("unsafe path component"),
            "expected unsafe path component rejection, got: {msg}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn p3_rejects_symlink() {
        let dir = temp_dir("symlink");
        let zip_path = dir.join("link.zpreset");
        {
            let f = File::create(&zip_path).unwrap();
            let mut w = ZipWriter::new(f);
            w.start_file("preset.toml", SimpleFileOptions::default())
                .unwrap();
            w.write_all(SAMPLE_TOML.as_bytes()).unwrap();
            w.add_symlink(
                "assets/wall.png",
                "/etc/passwd",
                SimpleFileOptions::default(),
            )
            .unwrap();
            w.finish().unwrap();
        }
        let err = import_zpreset(&zip_path, &dir.join("out")).unwrap_err();
        let msg = err.to_string();
        assert!(
            matches!(err, ArchiveError::Rejected(_)) && msg.contains("symlink"),
            "expected symlink rejection, got: {msg}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn p3_rejects_oversize_or_too_many_files() {
        let dir = temp_dir("many");
        let zip_path = dir.join("many.zpreset");
        {
            let f = File::create(&zip_path).unwrap();
            let mut w = ZipWriter::new(f);
            w.start_file("preset.toml", SimpleFileOptions::default())
                .unwrap();
            w.write_all(SAMPLE_TOML.as_bytes()).unwrap();
            for i in 0..=MAX_ARCHIVE_FILES {
                w.start_file(format!("assets/f{i}.png"), SimpleFileOptions::default())
                    .unwrap();
                w.write_all(&png_bytes()).unwrap();
            }
            w.finish().unwrap();
        }
        let err = import_zpreset(&zip_path, &dir.join("out")).unwrap_err();
        let msg = err.to_string();
        assert!(
            matches!(err, ArchiveError::Rejected(_)) && msg.contains("entries"),
            "expected entry-count rejection, got: {msg}"
        );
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
        let msg = err.to_string();
        assert!(
            matches!(err, ArchiveError::Rejected(_)) && msg.contains("not a valid PNG"),
            "expected invalid PNG rejection, got: {msg}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn p3_rejects_svg_with_script_or_external_ref() {
        let payloads: &[(&str, &[u8])] = &[
            ("script", b"<svg><script>alert(1)</script></svg>"),
            (
                "doctype-xxe",
                b"<!DOCTYPE svg [<!ENTITY xxe SYSTEM \"file:///etc/passwd\">]><svg>&xxe;</svg>",
            ),
            (
                "cdata",
                b"<svg><g><![CDATA[<script>alert(1)</script>]]></g></svg>",
            ),
            (
                "style-element",
                b"<svg><style>@import 'evil.css';</style></svg>",
            ),
            ("image-element", b"<svg><image href=\"/etc/passwd\"/></svg>"),
            (
                "use-element",
                b"<svg><use href=\"#x\"/></svg>",
            ),
            (
                "non-svg-root",
                b"<html><svg xmlns=\"http://www.w3.org/2000/svg\"></svg></html>",
            ),
            (
                "entity-encoded-url-in-fill",
                b"<svg xmlns=\"http://www.w3.org/2000/svg\"><rect fill=\"url(&#104;ttps://evil.example/a)\"/></svg>",
            ),
        ];

        for (label, svg) in payloads {
            let dir = temp_dir(&format!("badsvg-{label}"));
            let zip_path = dir.join("badsvg.zpreset");
            {
                let f = File::create(&zip_path).unwrap();
                let mut w = ZipWriter::new(f);
                w.start_file("preset.toml", SimpleFileOptions::default())
                    .unwrap();
                w.write_all(SAMPLE_TOML.as_bytes()).unwrap();
                w.start_file("assets/icon.svg", SimpleFileOptions::default())
                    .unwrap();
                w.write_all(svg).unwrap();
                w.finish().unwrap();
            }
            let err = import_zpreset(&zip_path, &dir.join("out")).unwrap_err();
            assert!(
                matches!(err, ArchiveError::Rejected(_)),
                "payload '{label}' must be rejected, got: {err}"
            );
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn p3_accepts_safe_svg_with_shapes_and_local_gradient() {
        let dir = temp_dir("goodsvg");
        let src = dir.join("src");
        fs::create_dir_all(src.join("assets")).unwrap();
        fs::write(src.join("preset.toml"), SAMPLE_TOML).unwrap();
        fs::write(src.join("assets/wall.png"), png_bytes()).unwrap();
        fs::write(
            src.join("assets/icon.svg"),
            br##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24">
  <title>Safe Icon</title>
  <defs>
    <linearGradient id="g1" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#4c8dff"/>
      <stop offset="100%" stop-color="#1c5bd8"/>
    </linearGradient>
  </defs>
  <rect x="2" y="2" width="20" height="20" rx="4" fill="url(#g1)"/>
  <path d="M6 12 L18 12" stroke="#ffffff" stroke-width="2" stroke-linecap="round"/>
</svg>"##,
        )
        .unwrap();

        let z = dir.join("good.zpreset");
        export_zpreset(&src, &z).unwrap();
        let (preset, _) = import_zpreset(&z, &dir.join("imported")).unwrap();
        assert_eq!(preset.meta.id, "archive-test");
        let _ = fs::remove_dir_all(&dir);
    }
}
