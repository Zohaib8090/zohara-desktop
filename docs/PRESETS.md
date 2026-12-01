# Presets

A preset describes how the whole desktop looks and behaves. The owner authors the default ones; anyone can save their own, export them and import other people's.

## Files

- Single preset: `name.zpreset`, a ZIP archive with `preset.toml` and an optional `assets/` folder (wallpaper, icons for the menu button).
- Installed presets: `~/.local/share/zohara/presets/<id>/`. Defaults: `/usr/share/zohara/presets/<id>/` (read only; editing one makes a copy).
- Active setup: `~/.config/zohara/desktop.toml` (same schema). Undo journal beside it.

## Safety rules (never relax without the owner)

1. Data only. No code, scripts, shell commands, raw CSS, URLs to fetch, or paths outside the preset.
2. Every value is typed and range-checked. Styling is made from named tokens; we generate the CSS.
3. Parts are referred to by names built into the shell. An unknown part, key or schema version is rejected with a readable message; nothing is half-applied.
4. Import limits: archive at most 50 MB unpacked, at most 100 files, images only PNG, JPEG or SVG without scripts or external references; no links, no absolute or `..` paths.
5. A preset never installs software. If it names something missing (a font, an icon set, a tiling script), say so and use the fallback.
6. Settings that touch the desktop underneath (Plasma keys, shortcuts) come from an allow-list; old values are saved for undo.
7. Programs a preset pins are app ids only. Missing ones are skipped.

## Shape (version 1, T3 refines it in P1)

```toml
schema = 1
[meta]
id = "windows11-style"        # a-z, 0-9, dash
name = "Windows 11 style"
author = "Zohara"
description = "Centred taskbar and the new Start menu"

[look]
mode = "dark"                 # dark | light
accent = "#4c8dff"
font = { family = "Inter", size = 10 }
icons = "Fluent-dark"
wallpaper = "assets/wall.jpg" # optional
motion = 1.0                  # 0 (off) .. 2

[look.glass]
opacity = 0.58                # 0.2 .. 1.0
blur = true                   # strength is decided by the compositor
radius = 14                   # 0 .. 32

[windows]
buttons = "right"             # left | right
button_style = "round"
corner_radius = 10            # our compositor only; on Plasma: above 0 means "rounded"
open_animation = "scale"      # from a built-in list
minimize_animation = "squash"
tiling = "off"                # off | tiling
gap = 8                       # 0 .. 48

[[bar]]                       # repeat for every bar, dock or island
id = "taskbar"
screen = "all"                # all | primary
edge = "bottom"               # top | bottom | left | right
size = 48                     # 24 .. 128
length = "fill"               # fill | fit
align = "center"
floating = false
margin = 0
visibility = "always"         # always | auto-hide | dodge-windows

[[bar.part]]
type = "spacer"
[[bar.part]]
type = "launcher-button"
[[bar.part]]
type = "tasks"
pinned = ["org.kde.dolphin", "firefox"]
group = true
[[bar.part]]
type = "spacer"
[[bar.part]]
type = "tray"
[[bar.part]]
type = "clock"
show_date = true

[launcher]
style = "grid-with-folders"   # built-in launcher layouts
width = 720                   # 360 .. 1600
recommended = true
```

## Sizes: every part on its own

All optional; a part keeps its own size where nothing is set. Sizes are in points, so the interface scale enlarges them
all together; the wallpaper never changes size. The full list with its limits is `crates/ui-sizes`. A change to
`~/.config/zohara/desktop.toml` applies while everything runs; a value out of range or a misspelled name is reported
and nothing changes.

```toml
[bar.sizes]                   # inside a [[bar]]: this bar only
icon = 28                     # 12 .. 96, never larger than the room inside the bar
text = 13                     # 6 .. 48
spacing = 10                  # 0 .. 48, between parts
padding = 4                   # 0 .. 32, inside the bar's edges
radius = 18                   # 0 .. 64, corners of a floating bar

[bar.sizes.part.clock]        # one kind of part on this bar, by its `type` name: icon, text, padding
text = 16

[ui.menu]                     # the start menu; its width is launcher.width (320 .. 1600)
height = 600                  # 320 .. 1400, never taller than the screen has room for
icon = 40
text = 14
columns = 5                   # 2 .. 10 programs on one line
spacing = 12
radius = 20

[ui.cursor]                   # this and the ones below are read by the Zohara compositor
size = 32                     # 12 .. 128

[ui.titlebar]                 # windows framed by the compositor (not programs that draw their own title bar)
height = 36                   # 16 .. 64
text = 14                     # 6 .. 48

[ui.buttons]                  # minimise, maximise, close; their side is [windows] buttons
size = 24                     # 8 .. 48, never taller than the title bar
spacing = 10                  # 0 .. 32

[ui.border]
width = 2                     # 0 .. 16
```

Not sized yet: new windows' size, gaps between snapped windows, a notification panel (none exists).

## Parts (grows with the shell; each has typed options and a keyboard path)

launcher-button, tasks, pinned-apps, spacer, separator, clock, calendar, tray, quick-settings, volume, network, battery, media, notifications, workspaces, window-title, app-menu, show-desktop, search, island, dock-folder, weather, system-monitor.

## Stages

1. Settings pages with switches and sliders, and "Save as my preset".
2. Hand-editable files: documented schema, live reload, errors keep the last good setup.
3. Visual editor: click a part to change it, drag parts between bars, preview before saving.

## The four defaults

| Preset | Bars | Notes |
|---|---|---|
| Zohara signature | To be designed; propose it to the owner with pictures before building | Recognisably Zohara |
| macOS style | Top bar with app menu and status items; centred auto-hiding dock | Buttons left, genie-like minimise |
| Windows 11 style | One centred taskbar | Start menu with folders; first preset to build |
| Hyprland style | Floating pill-shaped bars and an island | Tiling with gaps |

Take the ideas of these styles; do not copy another product's icons, logos, wallpapers or name artwork.
