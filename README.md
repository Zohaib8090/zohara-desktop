# Zohara Desktop

The desktop of Zohara OS, written in Rust: its own Wayland compositor (on Smithay), a shell with bars and a start menu,
and a lock screen.

**Experimental.** It has been tried in virtual machines only, not on real graphics hardware. The lock screen and input
handling have not had an independent security review. Do not rely on it yet.

## What is here

| Folder | What |
|---|---|
| `compositor/` | The compositor (`zohara-session`) and the lock screen (`zohara-lock`). See [SESSION.md](compositor/SESSION.md) |
| `crates/`, `bins/` | The shell: bars, start menu, presets, and the list of sizes each part can be given |
| `packaging/` | An Arch Linux package that adds a "Zohara (experimental)" entry to the login screen |
| `tests/`, `compositor/vm/` | Checks, among them scripts that drive a test virtual machine |

Every part of the interface has sizes of its own, set in a preset file: see [docs/PRESETS.md](docs/PRESETS.md).

## Building

```
cargo build --release -p zohara-shell
cd compositor && cargo build --release --features drm,nested --bin zohara-session
cargo build --release -p zohara-lock
```

## Licence

Copyright (c) 2026 Zohaib Baig. Released under the [MIT No-AI License](LICENSE): the MIT terms plus one restriction.
You may use, copy, change and share this project, but you may not train AI models on it or feed its code to AI tools.
Because of that restriction it is not the standard MIT License and not open source by the usual definition.

Versions released before this change stay under their earlier license (AGPL-3.0-or-later).

Parts adapted from [Smithay](https://github.com/Smithay/smithay) keep their MIT licence; see
[THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md).

Contributions are accepted under the same licence.
