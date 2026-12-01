# Roadmap

Two sessions work in one folder (START-HERE.md section 4). Work in order inside your own part. A milestone is done only when `tools/check.sh <ID>` passes on the saved code; it fills the `Done` cell here and ticks memory.md. "Needs X" means X is ticked, whoever built it. Take the first of your milestones that can start, in any phase. Time estimates are guesses; do not cut checks to meet them.

## Rules for every check

- `tests/lib/guard.sh` first: VM checks; a temporary `HOME`, `XDG_RUNTIME_DIR`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_STATE_HOME`, `XDG_CACHE_HOME`; a private D-Bus session; `WAYLAND_DISPLAY` unset, or a socket inside the temporary runtime folder.
- Checks run against a **private** test host (F4), never the VM desktop you are working in. A test that must touch the VM's real Plasma session is run only when the owner allows it, one at a time, after a snapshot.
- A check must measure; it may not pass on values typed into a file.

| Phase | Result | Exit gate |
|---|---|---|
| 0 Foundation | Guard, workspace, interfaces, test host | F1–F4 pass and are reviewed |
| 1 Presets you can try | Our bar from parts on KWin; preset save/export/import/undo; Windows 11 style; safe restore. Compositor core in parallel | P1–P5, S1–S7, A1–A4, A6, A7, F5, C0–C3 |
| 2 Basic desktop | Every **basic** row in FEATURES.md owned by T1–T4 | Those rows ticked; C4–C10, C16–C20; A5, A8–A12 |
| 3 Everyday desktop | Every **daily** row; four default presets; editable preset files | Those rows ticked; C11–C13 |
| 4 Advanced | **Advanced** rows; visual preset editor; tiling modes | Owner picks the order |
| 5 Default desktop | The Zohara session becomes the default; Plasma stays selectable | "Takeover gate" below |

## Phase 0: foundation (session 1 alone)

| ID | Build | Check proves | Done |
|---|---|---|---|
| F1 | `tests/lib/guard.sh` as described above; it keeps `CARGO_HOME`, `RUSTUP_HOME` and `GIT_CONFIG_GLOBAL` pointing at the real locations (set before `HOME` is replaced) | A self-test calls the guard's check function with a missing marker path and bad display values and sees it fail; the script used by checks has the marker path fixed | 2026-11-30 |
| F2 | Two Cargo workspaces as stubs: the root one (every crate and binary in ARCHITECTURE.md) and `compositor/` with its own lock file; licence; dependency and unsafe lists for each | fmt, clippy `-D warnings`, tests pass; `cargo deny check licenses` passes | 2026-11-30 |
| F3 | `shell-model` (preset and part types covering the **whole** version 1 shape in PRESETS.md: part names and typed options) and `shell-adapter` traits with fakes: the compositor adapter, the services (apps, tray, notifications, audio, network, power) and `DesktopSettings` (allow-listed apply and restore) | Unit tests drive windows, workspaces and screens through the fake adapter, including reconnect | 2026-11-30 |
| F4 | `tests/gate.sh <ID>` (formats, lints and tests the workspaces the milestone touches; `compositor/` for C ids, the root for P, S and A); test host in `tests/lib`: start a private KWin (try `dbus-run-session` + `kwin_wayland --virtual`; unproven) and a private headless compositor, take screenshots, inject pointer and keys (KWin fake-input needs `KWIN_WAYLAND_NO_PERMISSION_CHECKS=1`, private test host only) | Gate fails on a planted warning; the host shows a test window, a screenshot has its colour, an injected click reaches it. If one method does not work, report which and propose another before Phase 1 | 2026-11-30 |

### Later foundation work (T0)

| ID | Build | Needs | Check proves | Done |
|---|---|---|---|---|
| F5 | `packaging/`: systemd user unit for the shell with a restart limit and restore on repeated failure; desktop files | A1, A3 | A shell that keeps crashing stops restarting and the restore command runs | |
| F6 | Zohara login session entry and session start-up (environment, portals configuration), Arch package, default presets installed | C4, S7 | In the VM: install the package, log into the session, upgrade it, roll back; Plasma still logs in. Required before the takeover gate | |

## Phase 1: presets you can try

### Presets (T3), format in PRESETS.md

| ID | Build | Needs | Check proves | Done |
|---|---|---|---|---|
| P1 | Parser, validation, versioning over the `shell-model` types | F3 | Valid samples load; unknown keys, out-of-range values, paths, commands and oversize files are rejected with a readable reason | 2026-11-30 |
| P2 | Save current setup; apply; undo | P1 | apply then undo restores an identical model; a failure half way restores too | 2026-11-30 |
| P3 | Export and import one file with images | P1 | Round trip is byte-stable; hostile archives (path escape, links, huge or fake images) are rejected | |
| P4 | Chooser in `preset-ui`: list, preview, use, undo, save mine, import, export | P2, P3, F4 | Driven in the test host with keys and clicks; screenshots | |
| P5 | "Windows 11 style" default preset | P1, S7, A7 | Fixture: 1920x1200 at 125 %, a fixed wallpaper, app list and clock. The shell's dumped geometry matches the preset: full-width bar, centred items, menu above it, sections in order; positions within 4 logical pixels. A screenshot goes to the owner for approval | |

### Shell (T2)

| ID | Build | Needs | Check proves | Done |
|---|---|---|---|---|
| S1 | Prototype: a layer-shell bar with CSS blur on the private KWin | F4 | Contrast of a checkerboard behind the bar drops inside it and not outside. If GTK cannot do this: stop and ask | 2026-11-30 |
| S2 | Surfaces from the model: any number of bars on any edge, per screen, floating, reserved space, auto-hide | S1 | A maximised test window shrinks by exactly the reserved space; injected pointer reveals and hides | 2026-11-30 |
| S3 | Part registry and layout: clock, launcher button, task list (fake adapter), spacer, tray placeholder | S2 | Changing the model moves parts without restart | 2026-11-30 |
| S4 | Start menu part (behaviour in START-HERE.md section 6) | S3, A6 | Open, search, launch, pin, folder, power list (actions mocked), closes on outside click | 2026-11-30 |
| S5 | Bar and menu move as one | S4 | The shell's timestamped event log shows: bar revealed before menu starts opening; menu gone before bar starts hiding | 2026-11-30 |
| S6 | Island and dock prototypes with popups on two virtual screens | S3 | The check itself measures memory, frame times and idle wake-ups on two screens, writes `docs/PERFORMANCE.md` from the output and asserts the sample counts. Propose limits to the owner | 2026-12-01 |
| S7 | **Joining it up:** the binary picks the real adapter, loads the active preset and reloads it on apply and undo; a test mode fixes the app list and clock and dumps the geometry | P2, S4, A1, A6 | On the private KWin with real test windows: apply a preset, the bars change and list the windows; undo brings the old ones back | 2026-12-01 |

### Adapters and services (T4)

| ID | Build | Needs | Check proves | Done |
|---|---|---|---|---|
| A1 | KWin window list and actions, with the permission desktop file | F4 | Two test windows are listed, activated, minimised, closed; KWin agrees | 2026-11-30 |
| A2 | Virtual desktops and screens | F4 | Switch, add, remove, unplug a virtual screen; model follows | 2026-11-30 |
| A3 | Takeover and `zohara-shell-restore`, with service control behind an interface | A1 | In a private Plasma session: after takeover, and after `kill -9` of a test shell, restore returns the previous panel layout and shortcuts. A run on the VM's real session is an owner-allowed extra | |
| A4 | Windows key | A3 | An injected key press raises the launcher event (a stub listens); disabling restores the old binding. The physical key is the owner's test. If a bare Windows key cannot be bound, report and propose | |
| A6 | Apps service: installed programs, icons, launch, changes while running (keep plain copies) | F3 | Add, rewrite and remove a program's menu file: the list follows and launching works | 2026-11-30 |
| A7 | `DesktopSettings` on Plasma: window buttons, rounded corners, wallpaper, colours, shortcuts, tiling keys from an allow-list, old values saved | A1 | apply then restore returns every old value; a key outside the list is refused | 2026-11-30 |

### Compositor (T1), start from Smithay's small example

Choose one Smithay git revision, pin it in `compositor/Cargo.toml` and record it.

| ID | Build | Needs | Check proves | Done |
|---|---|---|---|---|
| C0 | Skeleton, **our own** headless backend (Smithay had none), test-only control interface compiled out of release | F2 | Headless start and clean exit; refuses a display socket outside its temporary folder | 2026-11-30 |
| C1 | A client is visible (headless, then nested window); screenshots through our backend | C0 | Screenshot pixel is the client's colour; frame callback arrives | |
| C2 | Input and windows: focus, move, resize, maximise, minimise, popups, 125 % scale | C1 | Injected input reaches only the focused client; geometry dump matches | |
| C3 | Conformance with `wlcs`: build it yourself from a pinned commit in your cache folder; write our integration plugin (Smithay's example plugin, MIT, is the reference) | C2 | A listed set covering surfaces, xdg-shell and pointer/keyboard passes; the passing list is kept in `compositor/wlcs-passing.txt` and compared with the list at the commit of the last tick: no test may disappear | |

## Phase 2: basic desktop

All four tracks take the **basic** rows of FEATURES.md that they own, one row or small group per milestone, with checks named `S-F123`, `P-F123`, `A-F123`, `C-F123` by track. Settings-app and existing-program rows are listed by T0 for the owner and are not part of the gate.

| ID | Track | Build | Needs | Check proves | Done |
|---|---|---|---|---|---|
| A5 | T4 | `adapter-standard`: windows and workspaces through standard protocols (first against another compositor installed in the VM or a fake server) | A1 | Same tests as A1/A2 pass through it | |
| C4 | T1 | Layer-shell with reserved space; our shell runs on it | S4 | Shell loads, menu opens, geometry and screenshot checks pass, no errors | |
| C5 | T1 | Window list protocol for taskbars | C4, A5 | Our task list lists, activates, minimises, closes | |
| C6 | T1 | Workspaces (`ext-workspace`) | A5 | Switcher and compositor dump agree | |
| C7 | T1 | Blur (we draw it) | C4 | Checkerboard contrast drops inside the region only | |
| C8 | T1 | Session lock | C2 | Only the lock surface shows; no input reaches others; screen stays locked after killing the locker. **Owner review** | |
| C9 | T1 | X11 programs (`xwayland-satellite` first) | C2 | An X client appears in the list; clipboard both ways; killing the helper keeps the session | |
| C10 | T1 | Keyboard layouts and input methods | C2 | Layout switch changes typed text; a test input method commits text | |
| C16 | T1 | Clipboard protocols, including data control | C2 | Copy survives the source closing, using a test clipboard keeper | |
| C17 | T1 | Idle notification and screen power off and on | C2 | A test client is told of idle; the virtual screen turns off and wakes on input | |
| C18 | T1 | Output management and hotplug | C2 | Change resolution, scale and arrangement; unplug and replug; windows return | |
| C19 | T1 | Screen capture protocol for screenshots and sharing | C2 | A test client captures a screen and a window with correct pixels | |
| C20 | T1 | Keyboard access needed by a screen reader | C4 | A screen reader run in the VM receives its keys and reads our shell | |
| A8 | T4 | System tray service | A6 | A test tray program appears, is activated, shows its menu | |
| A9 | T4 | Notifications: coexist with Plasma, then own the service | A6 | A test notification arrives with actions; never two servers at once | |
| A10 | T4 | Audio and media control | F3 | Volume, device and player controls against a test sound server | |
| A11 | T4 | Network and Bluetooth | F3 | Against mock services, with dummy secrets | |
| A12 | T4 | Power, battery, brightness, removable drives | F3 | Against mock services | |

Rows in FEATURES.md owned by T2 that need one of these services come after the matching A milestone.

## Phase 3: everyday desktop

- All **daily** rows. Four default presets finished: Zohara signature (design proposal goes to the owner first), macOS style, Windows 11 style, Hyprland style.
- Preset stage 2: the preset file is documented, editable by hand, reloads live; errors keep the last good setup.
- **C11** live configuration and presets (assert values and screenshot; a bad file keeps the last good one).
- **C12** real display path in the VM (boot to a session on the virtual graphics card, hotplug, return to console; needs the owner to allow it, one session at a time).
- **C13** the portal pieces the compositor must answer (screen sharing choice, global shortcuts). The administrator password prompt is T4+T2 work, not the compositor's.
- Built-in tiling and snapping layouts.

## Phase 4: advanced

Advanced rows; preset stage 3 (visual editor on a live preview); scrolling and master layouts; cube, dynamic desktops, live wallpaper; Android windows as first-class windows; HDR, colour management, variable refresh.

## Takeover gate (Phase 5)

All of these before Zohara may be offered on a real machine, and before it may become the default:

1. Every basic and daily row ticked, **and its check run again on the Zohara compositor** (a pass on Plasma alone does not count). The owner's list of Settings and existing-program rows checked. F6 passes.
2. **C14** two graphics cards: logic tested with two virtual cards in the VM, then an **owner-started** test on the real Intel + NVIDIA laptop (external screen, suspend and resume, NVIDIA sleeps when unused). A VM cannot prove NVIDIA behaviour.
3. **C15** robustness: protocol fuzzing, long client churn with a memory limit, no panics for a week of VM soak.
4. A separate login entry. Plasma stays installed and selectable.
5. After the owner approves: Zohara is the default session, and Zohara Settings has a switch to choose Zohara or Plasma. Switching must work both ways and never leave a person without a usable desktop. (The Settings app is outside this repository: write what it needs under "Requests". The owner will give further details.)
