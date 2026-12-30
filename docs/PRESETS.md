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
4. What a preset file may contain (checked when it is loaded, by `crates/preset`): `accent` is `#` and 6 or 8 hex digits;
   `icons`, `button_style`, the animations and `launcher.style` are 1 to 64 bytes of letters, digits and `- _ .`
   (`font.family` may also have spaces); no control characters in any text; at most 16 bars, at most 4 on one edge, at
   most 64 parts a bar, lists of apps at most 64 entries of 128 bytes, other part texts at most 512 bytes; the wallpaper
   path starts with `assets/` and has no `..`, `:`, `\` or empty parts.
5. Import limits: archive at most 50 MB unpacked, at most 100 files, images only PNG, JPEG or SVG without scripts or external references; no links, no absolute or `..` paths.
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
open_animation = "scale"      # a short name: letters, digits, - _ . (checked for shape, not against a list)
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
pinned = ["org.kde.dolphin", "firefox"]   # also changed by Pin and Unpin in a taskbar button's menu
group = true
[[bar.part]]
type = "spacer"
[[bar.part]]
type = "tray"
[[bar.part]]
type = "clock"
show_date = true

[launcher]
style = "grid-with-folders"   # a short name, like the animations; the shell ignores one it does not know
width = 720                   # 320 .. 1600
recommended = true            # false: no Recommended row
rank_by_use = true            # the default: programs started often come first in search and "Recommended"; false records nothing
emoji = true                  # the default: emoji matching what is typed are offered under the results
web_search = "duckduckgo"     # offered when nothing matches: duckduckgo (default), google, bing, brave, startpage, off
links = ["yt=https://www.youtube.com/results?search_query={q}"]   # your own words; web addresses only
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
# which buttons, left to right, at each end; without these two lines [windows] buttons decides
left = ["close"]
right = ["snap-left", "snap-right", "fullscreen", "minimise", "maximise"]
                              # a name nothing provides shows no button; at most 8 a side; names only, nothing is run

[ui.border]
width = 2                     # 0 .. 16

[ui.window_menu]              # the menu of a window's title bar (Zohara compositor)
width = 200                   # 140 .. 480
row = 32                      # 20 .. 64, the height of one entry
text = 13                     # 6 .. 48
radius = 10                   # 0 .. 64

[ui.window]                   # windows in the Zohara compositor
width = 900                   # 200 .. 3840, what a new window is asked to be; a program may answer otherwise
height = 600                  # 120 .. 2160, never more than the screen has room for; dialogs keep their own size
gap = 8                       # 0 .. 64, around snapped windows and between the halves
```

```toml
[ui.notifications]            # popups and the list of notifications (zohara-shell)
width = 360                   # 240 .. 640, never wider than the screen
icon = 40                     # 12 .. 96
text = 13                     # 6 .. 48
spacing = 8                   # 0 .. 48
padding = 12                  # 0 .. 32
radius = 12                   # 0 .. 64; the look's radius when unset (12 if that is 0)
```

The shell answers `org.freedesktop.Notifications`. Where another program already does (Plasma), the shell leaves it
alone. The list opens from the `notifications` part of a bar. It keeps the newest 50, in memory only. Text is cut off at
a limit and nothing from it is run. Of markup only bold, italic and `http`/`https` links are read, in the body; a link is
opened only by a click.

```toml
[notifications]               # how they are shown
popup_seconds = 5             # 1 .. 60: how long a pop-up stays when its program does not say
hide_when_locked = true       # only the program's name while the screen is locked
quiet_fullscreen = true       # do not disturb while the window in use is full screen
quiet_sharing = true          # do not disturb while the screen, or a part of it, is shared (a call, a recording)
```

**The window of sizes** ("Desktop sizes" in the start menu, `settings` on the shell's control pipe, or
`zohara-shell --settings`) changes every size above, a bar's `size` and `margin`, and `launcher.width`, with sliders.
It edits `desktop.toml` in place (comments and other settings stay), has Undo, Reset per size and Reset all, and will
not write over a file it cannot read without keeping a copy (`desktop.toml.broken`). Button lists are not edited there.
The list it offers comes from `crates/ui-sizes`.

## Graphics card per app (laptops with an Intel and an NVIDIA card)

```toml
[gpu.apps]                    # app id = the .desktop file's name without ".desktop"
"org.kde.dolphin" = "intel"   # auto (or hybrid) | intel | nvidia
steam = "nvidia"
```

An app not listed gets no preference (the system decides). The shell turns each choice into environment variables of
a fixed table for programs it starts (`crates/shell-services/src/gpu.rs`): NVIDIA gets `__NV_PRIME_RENDER_OFFLOAD`,
`__GLX_VENDOR_LIBRARY_NAME=nvidia`, `__VK_LAYER_NV_optimus=NVIDIA_only` and the NVIDIA EGL file; Intel gets the Mesa
equivalents and the Intel Vulkan file. **This is a preference, not a lock:** it works for programs whose OpenGL, EGL
and Vulkan libraries read these variables, and a program can still open the other card itself. A preset never holds a
command or a variable name, only these choices (at most 256 apps; ids of letters, digits and `. _ + -`). Choices apply
to programs started from the shell's menu and bars, not to ones started elsewhere. Not here yet: a choice for the
whole session, a card per monitor, and the Settings page with the switches.

## Parts (grows with the shell; each has typed options and a keyboard path)

launcher-button, tasks, pinned-apps, spacer, separator, clock, calendar, tray, quick-settings, volume, network, battery, media, notifications, workspaces, window-title, app-menu, show-desktop, keyboard-layout, search, island, dock, dock-folder, weather, system-monitor, drives, task-view, screen-share, recording. The last four are put on a
bar by themselves when a preset places none; `screen-share` and `recording` take no room while nothing is shared or
recorded.

`window-title` (`max_chars`, 40) is the title of the window in use, `search` (`placeholder`, "Search") opens the start menu, `calendar`
(`show_week_numbers`) is the date and opens the month, `media` is what plays with pause and next and is not there while nothing does,
`system-monitor` (`show_cpu`, `show_memory`) shows both in percent every two seconds. Still empty names on the bar: `pinned-apps`
(`pinned` of `tasks` does it), `app-menu`, `dock-folder` and `weather`.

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

## Taskbar, clock and volume card

What the parts do, apart from how large they are. Every key can be left out; a change applies while the shell runs.

```toml
[taskbar]
middle_click = "new-window"   # or "close", "nothing"
active_click = "minimise"     # a click on the window in use; or "keep"
wheel = "windows"             # over the buttons: next window; "volume": over the whole bar; or "nothing"
labels = "title"              # or "program", "none"
show_after_ms = 0             # a hiding bar: the wait at the edge, and after the pointer left (0 to 3000)
hide_after_ms = 250

[clock]                       # a bar at the top or bottom; strftime words, empty for the clock's own
format = "%H:%M"
second_line = "%d/%m/%Y"

[osd]                         # the card of a volume or light key
place = "bottom"              # or "top", "center"
shown_ms = 1500

[notifications]
corner = "auto"               # beside the bar; or "top-left", "top-right", "bottom-left", "bottom-right"
most = 4                      # pop-ups at once, 1 to 8
```

`zohara-shell --print-settings` writes the settings in use as a whole file, and `--check-settings FILE` says whether a file
would be taken. The package has the settings it starts with in `/usr/share/zohara/desktop.toml`.
