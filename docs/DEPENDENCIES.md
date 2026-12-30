# Dependencies (Desktop Workspace)

Every external crate added to the root workspace (`Cargo.toml` / `crates/*` / `bins/*`) must be listed here with its name, version, licence (GPL-3.0-compatible), and reason.

| Crate | Version | Licence | Reason |
|---|---|---|---|
| `serde` | `1.0.229` | `MIT OR Apache-2.0` | Serialization/deserialization for `shell-model` plain types and presets |
| `serde_json` | `1.0.157` | `MIT OR Apache-2.0` | Keyboard themes and the choices of Zohara Extensions, which are JSON, in `shell-model` and `shell-services` |
| `toml` | `0.8.23` | `MIT OR Apache-2.0` | TOML preset parsing in `preset` |
| `zip` | `2.6.1` | `MIT` | `.zpreset` archive export and hardened import in `preset` |
| `quick-xml` | `0.41.0` | `MIT` | XML-parsed SVG allowlist validation in `preset` |
| `wayland-client` | `0.31.15` | `MIT` | Wayland client connection and event loop in `adapter-kwin` |
| `wayland-protocols-plasma` | `0.3.12` | `MIT` | KDE Plasma Wayland protocols (`org_kde_plasma_window_management`, etc.) in `adapter-kwin` and `shell-surface` |
| `gtk4` | `0.11.5` | `MIT` | GTK4 UI toolkit in `shell-surface` |
| `gtk4-layer-shell` | `0.9.0` | `MIT` | Wayland layer-shell integration for GTK4 in `shell-surface` |
| `gdk4-wayland` | `0.11.5` | `MIT` | Wayland display/surface access for `org_kde_kwin_blur` in `shell-surface` |
| `wayland-backend` | `0.3.17` | `MIT` | Foreign Wayland display/object ID wrapping in `shell-surface` |
| `libc` | `0.2` | `MIT OR Apache-2.0` | POSIX signal handler registration (`libc::signal`, `SIGUSR1`) in `shell-surface` bin |
