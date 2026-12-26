# Dependencies (Compositor Workspace)

Every external crate added to `compositor/` must be listed here with its name, version, licence (compatible with AGPL-3.0), and reason.

| Crate | Version | Licence | Reason |
|---|---|---|---|
| `smithay` | `0.7.0` (git rev `840be4e6db402d2c3d92e624955e805a68604454`) | `MIT` | Wayland compositor framework (wayland_frontend, calloop, wayland-server) |
| `bitflags` | `2` | `MIT OR Apache-2.0` | Resize edge flags in the window resize grab (`session` feature) |
| `xcursor` | `0.3` | `MIT` | Reads cursor themes for the pointer (`session` feature) |
| `zohara-lock-sys` | local | `AGPL-3.0-or-later` | The lock screen's unsafe code (PAM, local time) |
| `libc` | `0.2` | `MIT OR Apache-2.0` | C types for `zohara-lock-sys` |
| `smithay-client-toolkit` | `0.21` | `MIT` | The program side of Wayland for `zohara-lock` |
| `xkbcommon` | `0.9` | `MIT` | What each key types, for `zohara-lock` |
| `ab_glyph` | `0.2` | `Apache-2.0` | Text on the lock screen |
| `zohara-shm-write` | local | `AGPL-3.0-or-later` | Our one-function crate holding the only unsafe code (`session` feature) |
| `serde` | `1` | `MIT OR Apache-2.0` | Reading the settings file (`session` feature) |
| `toml` | `0.8` | `MIT OR Apache-2.0` | Format of the settings file (`session` feature) |
| `png` | `0.18` | `MIT OR Apache-2.0` | Reading a PNG wallpaper (`session` feature) |
| `zune-jpeg` | `0.5` | `MIT OR Apache-2.0 OR Zlib` | Reading a JPEG wallpaper (`session` feature) |
| `smithay-drm-extras` | git rev `840be4e6db402d2c3d92e624955e805a68604454` | `MIT` | Connector scanning for the real-screen backend (`drm` feature) |
| `input` | `0.10.0` (the crate Smithay already uses) | `MIT` | libinput 1.28 choices (three-finger drag, sticky drag lock) behind a feature Smithay does not switch on (`drm` feature) |
| `zbus` | `5` | `MIT` | Talking to `logind` over D-Bus: suspend, and the lock before sleep (`session` feature) |
| `png`, `zune-jpeg`, `zbus` in `zohara-lock` | as above | as above | The lock screen's wallpaper (the compositor's own reader) and its media buttons (MPRIS); no new crate |
| `tracing` | `0.1` | `MIT` | Dev only: the GPU tests read what Smithay logs about copying between cards |
