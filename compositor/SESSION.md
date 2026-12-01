# zohara-session: the compositor on a real screen

`zohara-session --drm` runs on the screen itself; `--nested` runs in a window on another desktop. The login screen entry is
`packaging/zohara.desktop`, which starts `packaging/zohara-session-start`. That script starts the commands in
`~/.config/zohara/autostart` (one per line), or else the shell and a terminal. If the compositor fails within 30 seconds of
starting (or has no screen or terminal), the script starts Plasma instead, so nobody is left without a desktop.

## Shortcuts

| Keys | What it does |
|---|---|
| Alt+Tab, Super+Tab | Next window; minimised windows come back first |
| Super+Up | Maximise, or back |
| Super+Left, Super+Right | Left or right half of the screen |
| Super+Down | Leave full screen or maximised; a normal window is minimised |
| Super+M | Minimise |
| Super+F | Full screen, or back |
| Alt+F4, Super+Q | Close the window |
| Super+Enter | Terminal |
| Super+L | Starts the lock screen program (`zohara-lock`, or `swaylock` where that is not installed; `ZOHARA_LOCK` names another) |
| Print Screen | Saves a picture to `~/Pictures/Screenshots` (`grim` must be installed). `ZOHARA_SCREENSHOT` names one program with its arguments instead (no shell); it alone gets the connection that may read the screen |
| Ctrl+Alt+F1 to F12 | Another console |
| Ctrl+Alt+Backspace | End the session at once |

## Windows

* Windows may use the part of the screen that bars leave free (layer-shell exclusive zones). A full-screen window covers the
  bars; only overlay surfaces are drawn above it.
* A window cannot be dropped where its title bar can no longer be reached.
* Dragging a maximised or snapped window's title bar gives it its old size back.
* Dragging a window to the left or right edge snaps it to that half; dragging it to the top maximises it. With a finger
  the edge is wider.
* Until a bar lists the windows, a click or tap on empty ground with every window minimised brings the last one back.
* Move and resize work with the pointer and with a finger.

### Window frames

A program that leaves its frame to the compositor (`xdg-decoration`: terminals such as `foot`, KDE and Qt programs and
others) gets a title bar with the title and the minimise, maximise and close buttons, and a thin border. Programs that
draw their own title bar (GTK and libadwaita programs, and any that ask to) keep it; the preset cannot change those.

* Drag the title bar to move the window; double-click it to maximise or restore. The edges and corners resize.
* Moving, resizing and the buttons also work with a finger (resizing and double-tapping by finger are not tested).
* A maximised or snapped window has the title bar only; a full-screen window has no frame.
* Sizes, each on its own, from `~/.config/zohara/desktop.toml`: `[ui.titlebar] height, text`, `[ui.buttons] size,
  spacing`, `[ui.border] width`; `[windows] buttons = "left"` moves the buttons; `[look] mode = "light"` gives a light
  bar. See `docs/PRESETS.md`.

## Settings

`~/.config/zohara/compositor.toml` is read at the start and again within a second of being changed. Everything in it is
optional. A file with a mistake is reported in the log and the settings in use stay.

```toml
[display]
scale = 1.25                   # 1 to 3 in steps of 0.25

[appearance]
wallpaper = "/home/me/Pictures/sea.jpg"   # PNG, JPEG or a Plasma wallpaper folder

[keyboard]
layout = "us,ur"
variant = ""
options = "grp:alt_shift_toggle"
repeat_rate = 25
repeat_delay = 200

[touchpad]                     # [mouse] takes natural_scroll and speed too
tap = true
natural_scroll = false
speed = 0.0                    # -1 to 1

[power]
screen_off_after = 600        # seconds without input; 0 never

[programs]
terminal = "foot"

[shortcuts]                    # replaces the usual keys of that action only
terminal = "Super+T"
close = ["Alt+F4", "Super+W"]
```

Actions: `terminal`, `close`, `maximise`, `lower`, `minimise`, `fullscreen`, `next-window`, `screenshot`, `snap-left`, `snap-right`.
Ctrl+Alt+Backspace and the console keys cannot be changed. The touchpad settings are not tested (the VM has no touchpad).

### Sizes from the preset

The pointer's size is `[ui.cursor] size` in `~/.config/zohara/desktop.toml` (see `docs/PRESETS.md`, "Sizes"). It applies
at once; programs started afterwards are told the same size. Without it, `XCURSOR_SIZE` decides.

## When nobody is there

After `screen_off_after` seconds without a key, movement or touch the screens go off; any of those wakes them. A visible
program can keep them on (`idle-inhibit`, as video players do). Nothing suspends the machine.

## Taken over from Plasma

The login script gives the session Plasma's wallpaper (of the first desktop), keyboard layouts and the size of its first screen (used when the settings
file names none), its pointer theme and, for programs and file dialogs, its colours.

## Lock

A lock program (`ext-session-lock`) covers every screen; only it gets keys, pointer and touch, and every shortcut but
the console keys is off. Any program may ask to lock, as on other compositors. If the lock program dies, the screens
stay locked and black; the compositor starts the lock program again and only that one may take over (no other program
can). If it cannot be started, Ctrl+Alt+Backspace ends the session. The lock program is `zohara-lock` (else
`swaylock`), or what
`ZOHARA_LOCK` names (one program with arguments; it cannot be set in the settings file). Going idle does not lock the
screen by itself.

## zohara-lock

Our own lock screen (`compositor/lock`): time, date, name and the password field on every screen. The password is
checked by the system's login service (PAM, `/etc/pam.d/zohara-lock`, which uses `system-auth`, so too many wrong tries
lock the account for a while as anywhere else). Without that file it refuses to lock rather than lock for ever.
Escape or Ctrl+U empties the field. Its memory is closed to other programs and it leaves no core dump. Not there: an on-screen keyboard (a touch-only machine cannot unlock), a
fingerprint reader, your lock screen picture from Plasma.

## For programs and bars

* Copy and paste, middle-click paste, drag and drop and clipboard tools work.
* Programs set the pointer shape; the theme comes from `XCURSOR_THEME` (the login script takes it from Plasma's setting).
* Games can lock or confine the pointer; this ends when the keyboard moves to another program.
* Only the Print Screen command may read the screen. `ZOHARA_ALLOW_CAPTURE=1` opens it to every program.
* Bars get the list of windows (`wlr-foreign-toplevel-management`, `ext-foreign-toplevel-list`). As on other
  compositors with these protocols, every program may use them and the clipboard tools' protocols.

## Not there yet

The start menu's power buttons (they do nothing yet), a window menu on the title bar, rounded window corners, X11 programs, a size of its own for each screen, input methods, suspend and battery handling, a second graphics card, and any test on real hardware.
