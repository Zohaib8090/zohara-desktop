# zohara-session: the compositor on a real screen

`zohara-session --drm` runs on the screen itself; `--nested` runs in a window on another desktop. The login screen entry is
`packaging/zohara.desktop`, which starts `packaging/zohara-session-start`. That script starts the commands in
`~/.config/zohara/autostart` (one per line), or else the shell and a terminal. If the compositor fails within 30 seconds of
starting (or has no screen or terminal), the script starts Plasma instead, so nobody is left without a desktop.

## Shortcuts

| Keys | What it does |
|---|---|
| Alt+Tab, Super+Tab | Next window; minimised windows come back first |
| Super+Up | Maximise, or back. A half of the screen becomes the upper quarter; a lower quarter the half |
| Super+Left, Super+Right | Left or right half of the screen; a quarter moves across and stays a quarter. Dragging to a side edge near the top or bottom also gives a quarter |
| Super+Down | Leave full screen or maximised; a half becomes the lower quarter; a normal window is minimised |
| Super+M | Minimise |
| Super+D | Show the desktop (minimise everything); again brings it back |
| Super+Shift+Left, Super+Shift+Right | Move the window to the next screen |
| Super+drag | Left button moves a window from anywhere on it; right button resizes it from the nearest corner |
| Super+1 to Super+4 | Go to that virtual desktop |
| Super+Ctrl+Left, Super+Ctrl+Right | The desktop before or after, going round |
| Super+Shift+1 to 4 | Send the window to that desktop and stay |
| Super+Ctrl+Shift+Left, Right | Take the window to the desktop before or after |
| Super+F | Full screen, or back |
| Volume, mute and microphone keys | Change the sound and show the level (`wpctl`), also on the lock screen |
| Brightness keys | Change the screen's light and show it (through `logind`), also on the lock screen |
| Super+Shift+S | Drag a rectangle, with the pointer or a finger, and only that part is saved and put on the clipboard. Escape or another button gives up |
| Alt+F4, Super+Q | Close the window |
| Alt+Space | The window menu (arrows, Enter, Escape) |
| Super+Enter | Terminal |
| Super+L | Starts the lock screen program (`zohara-lock`, or `swaylock` where that is not installed; `ZOHARA_LOCK` names another) |
| Print Screen | Saves a picture to `~/Pictures/Screenshots` (`grim` must be installed) and puts it on the clipboard (`wl-clipboard`). `ZOHARA_SCREENSHOT` names one program with its arguments instead (no shell); it alone gets the connection that may read the screen |
| Ctrl+Alt+F1 to F12 | Another console |
| Ctrl+Alt+Backspace | End the session at once |

## Start menu power entries

Sleep, restart and shut down ask the system (`systemctl`), Log out ends this login session, Lock starts `zohara-lock`.
Tested in the VM; after a suspend the VM's own graphics driver does not bring the picture back, so that part is not
tested.

## Taskbar corner

The status button (`quick-settings` part) shows network, sound and battery; a click opens quick settings: Wi-Fi with the
list of networks and their passwords, Bluetooth, power mode, do not disturb, the sound output, volume, screen light. A click on the clock shows the month.
The shell warns at 15 and 5 per cent battery. It asks `nmcli`, `pactl`, `wpctl`, `busctl` (Bluetooth, brightness) and `powerprofilesctl`; what is not there is not shown. A
`desktop.toml` of your own shows the button only if it lists the part. Tested in the VM with pretend Wi-Fi radios; no
Bluetooth, real battery or real screen light there.

## Windows

* Windows may use the part of the screen that bars leave free (layer-shell exclusive zones). A full-screen window covers the
  bars; only overlay surfaces are drawn above it.
* A window cannot be dropped where its title bar can no longer be reached.
* Dragging a maximised or snapped window's title bar gives it its old size back.
* Dragging a window to the left or right edge snaps it to that half; dragging it to the top maximises it. With a finger
  the edge is wider. While the window is held at such an edge, an outline shows where it will land.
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
  spacing`, `[ui.border] width`; `[windows] buttons = "left"` moves the buttons;
* Which buttons there are: `[ui.buttons] left = ["close"]`, `right = ["snap-left", "fullscreen", "maximise"]`, from
  `close`, `maximise`, `minimise`, `fullscreen`, `snap-left`, `snap-right`; `[look] mode = "light"` gives a light
  bar. See `docs/PRESETS.md`.

Framed windows have round corners, and windows, menus and panels fade and move as they come and go. In
`compositor.toml`:

```toml
[appearance]
corner_radius = 8              # 0 to 24 points; 0 is square. Maximised and snapped windows are always square
animations = true
```

Programs that draw their own title bar round their own corners. Closing a window has no animation yet.

### Window menu

A right click or a held finger on a title bar the compositor draws, or Alt+Space for the window in use (also one that
draws its own title bar), opens a menu: minimise, maximise or restore, full screen or back, snap left, snap right,
close. Arrows and Enter work it; Escape, a click or tap elsewhere, any shortcut, or the window losing the keyboard
closes it. It takes no grab: while it is open programs get no pointer and no keys except modifiers. A click elsewhere
also counts as a normal click there. Sizes: `[ui.window_menu] width` (140 to 480, usually 200), `row` (20 to 64,
usually 32), `text`, `radius` in `desktop.toml`.

## Screens

Screens may be plugged and unplugged while running. Without anything asked they stand side by side, left to right in
the order they appeared, each at its preferred mode. Each can be set in `compositor.toml`, by its name (the log says
it: `screen HDMI-A-1 1920x1080`):

```toml
[screens."HDMI-A-1"]        # every line is optional
enabled = true
mode = "1920x1080@60"       # one of the screen's own modes; the rate may be left out
position = [1920, 0]        # left out: to the right of the others
scale = 1.25                # 1 to 3 in steps of 0.25; left out: [display] scale
```

Screen programs (`wlr-randr`, `kanshi`; `wlr-output-management` version 4) can do the same while running. Like reading
the screen this is not open to every program: set `ZOHARA_SCREEN_PROGRAM="kanshi"` before the session starts (that
program alone may arrange the screens, and nothing else), or `ZOHARA_ALLOW_SCREEN_CONFIG=1` to open it to all. What
such a program asks holds until the `[screens]` of the settings file change or the session ends.

Refused, leaving the screens as they are: every screen off; screens lying over one another; a screen not touching the
others along an edge; a mode the screen does not have; a scale that is not a quarter step; turning a screen (not there
yet); adaptive sync. When a program changes a size or switches a screen off without moving anything, the others close
up. After unplugging, what no longer fits is given up (places first), so that one screen is always lit. Positions are
shifted so that the arrangement starts at 0, 0. Windows move with their screen; those of a screen that went move to
another. Bars and menus of a screen that went are closed.

Not tested: real monitors. A screen that is off stays off only as long as the rules say so and another is there.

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

[window_rules]                 # how a program's new windows start, by its exact app_id; dialogs are left alone
"org.kde.dolphin" = "maximised"    # or "left", "right"

[shortcuts]                    # replaces the usual keys of that action only
terminal = "Super+T"
close = ["Alt+F4", "Super+W"]
```

Actions: `terminal`, `close`, `maximise`, `lower`, `minimise`, `fullscreen`, `next-window`, `screenshot`, `snap-left`, `snap-right`, `lock`, `window-menu`, `volume-up`, `volume-down`, `volume-mute`, `mic-mute`, `brightness-up`, `brightness-down`.
Ctrl+Alt+Backspace and the console keys cannot be changed. The touchpad settings are not tested (the VM has no touchpad).

### Sizes from the preset

The pointer's size is `[ui.cursor] size` in `~/.config/zohara/desktop.toml` (see `docs/PRESETS.md`, "Sizes"). It applies
at once; programs started afterwards are told the same size. Without it, `XCURSOR_SIZE` decides.

## When nobody is there

After `screen_off_after` seconds without a key, movement or touch the screens go off; any of those wakes them. A visible
program can keep them on (`idle-inhibit`, as video players do).

## Suspend

The compositor talks to `logind` over D-Bus (only as the session on the real screen).

```toml
[power]
suspend_after = 0                # on mains: seconds without input, then suspend; 0 never
suspend_after_on_battery = 900   # the same on battery; 0 never
suspend_on_lid_close = true
```

* Times are 0 or 10 to 86400 seconds. A wrong value keeps the settings in use, as for the whole file.
* "On battery": the machine's own battery is discharging and no charger is in (`/sys/class/power_supply`).
* Not suspended for idleness: while a visible program keeps the screen on, while `logind` has a `sleep` or `idle` block
  (`systemd-inhibit`), or while another console is in front. A refused suspend is asked again a minute later.
* Lid: asked only with one screen (with a second one the laptop is taken to be docked). `logind` has its own lid setting
  (`HandleLidSwitch` in `logind.conf`, usually `suspend`), which acts whatever is set here.
* **Before any sleep the screen is locked**, also one asked from elsewhere. The compositor holds a "delay" inhibitor,
  starts the lock program and lets go once the lock is on every screen. If the program has not managed after 3 seconds,
  the compositor locks by itself (black screens), lets the system sleep and starts the program again; only that one can
  take over, as when a lock program dies. If it cannot run, Ctrl+Alt+Backspace ends the session.
* `logind` waits 5 seconds by default (`InhibitDelayMaxSec`); set shorter than 4, the system may sleep before a slow
  lock program is done.
* If `logind` cannot be reached, the log says so: then there is no suspend from here and no lock before a sleep.

`ZOHARA_LOGIND_BUS` (a D-Bus address) is for tests: a stand-in `logind` on a private bus. Not tested: a real suspend and
resume, a real lid, a real battery.

## Input methods and on-screen keyboards

Programs with text boxes speak `text-input-v3`; an input method (`fcitx5`, say) speaks `input-method-v2` and
`virtual-keyboard-v1`. The last two let a program read and write everything typed, so they are not offered to every
program: set `ZOHARA_INPUT_METHOD="fcitx5"` before the session starts (one program with arguments, started by the
compositor on a connection of its own; not restarted if it ends), or `ZOHARA_ALLOW_INPUT_METHOD=1` to open them to all.
Neither can be set in the settings file.

* While the screen is locked it can do nothing: it is told of no text box (also not the lock program's), its hold on
  the keyboard is undone before a key is read, and its virtual keys are dropped. So no input method can be used to type
  the password.
* Keys from a virtual keyboard go to the program in use; they never work the compositor's shortcuts.
* The input method's list of words is shown under the text cursor. It is not yet kept on the screen near an edge.
* Not tested: `fcitx5`, `ibus` or an on-screen keyboard themselves (only our test input method). `ibus` and `fcitx5` may
  need settings of their own (`XMODIFIERS`, `GTK_IM_MODULE`), which the session does not set.

## X11 programs

With `xwayland-satellite` installed (version 0.8 or later; it brings Xwayland), the session starts it on the first free
display number and gives the programs it starts that `DISPLAY`. Their windows are ordinary windows. If it dies it is
started again, at most 5 times in 10 minutes; the X programs that were open are closed by that. It ends with the
session. Without it everything else works as before. `ZOHARA_X11=0` switches it off, `ZOHARA_X11_SATELLITE` names another
program (environment only, not the settings file). It needs `xdg_wm_base` and `wp_viewporter` from the compositor.

**What X programs can see.** They share one X server, so each can read the others' windows and typing, type into them and
read what they copy. Do not run a program you do not trust next to one with secrets in it (that is X11 itself). Towards
Wayland programs they are one program:

* the clipboard and middle-click selection pass both ways only while an X window has the keyboard;
* the satellite's connection (a socket of its own, `<socket>-x11`) is never offered screen capture, input method or
  virtual keyboard, screen arrangement, session lock, clipboard-tool access, layer surfaces or the window list, whatever
  the `ZOHARA_ALLOW_...` variables say;
* while the screen is locked no X window is shown or given the keyboard, the pointer or a finger.

This is no sandbox: an X program is an ordinary program of yours and can open the ordinary Wayland socket itself. Who may
connect to the X server is left to Xwayland's default (not checked here beyond VM test 40).

Not there: drag and drop between X and Wayland programs, scaling settings for X programs, X input methods (`XIM`).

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
screen by itself (it is locked before a sleep, see Suspend).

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

Turning a screen, battery handling beyond the idle suspend time, and any test on real hardware.

**Known limit:** an old X program such as `xterm` offers copied text only under X11 type names (`UTF8_STRING`), which `xwayland-satellite` passes on as they are, so GTK programs on Wayland cannot paste it. Programs that also offer `text/plain` paste normally (`tests/40`).

**Known limit:** the input method is started on its own connection without `DISPLAY`, so it does not serve X11 programs.
