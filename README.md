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

Zohara Desktop is free software under the **GNU Affero General Public License, version 3 or later** (see
[LICENSE](LICENSE)). In short: you may use, study and change it. If you give a changed version to others, or let others
use it over a network, you must offer them its complete source code under the same licence.

Parts adapted from [Smithay](https://github.com/Smithay/smithay) keep their MIT licence; see
[THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md).

Contributions are accepted under the same licence.
