# zohara-session: the compositor on a real screen

`zohara-session --drm` runs on the screen itself; `--nested` runs in a window on another desktop. The login screen entry is
`packaging/zohara.desktop`, which starts `packaging/zohara-session-start`. That script starts the commands in
`~/.config/zohara/autostart` (one per line), or else the shell and a terminal; the programs of the usual autostart
folders follow (see "Autostart folders"). If the compositor fails within 30 seconds of
starting (or has no screen or terminal), the script starts Plasma instead, so nobody is left without a desktop.

## Shortcuts

| Keys | What it does |
|---|---|
| Super pressed and let go alone | Opens or closes the start menu (`zohara-shell --toggle start-menu`). Not when a key, a click or a scroll came while Super was held; not on the lock screen. Not a setting |
| Alt+Tab, Super+Tab | Held: the window switcher panel (see below). Tapped quickly: the most recently used other window, minimised ones included |
| Alt+` (grave), Alt+Shift+` | As Alt+Tab, but only the windows of the program in use (Shift goes backwards); with one window of it nothing happens (`[shortcuts] next-program-window` moves it) |
| Alt+Shift+Tab, Super+Shift+Tab | As Alt+Tab, but starts one step back |
| Tab, Shift+Tab, Right, Left, Up, Down, Escape (while the switcher panel is open) | Next or previous window; Up and Down move a row of the thumbnails; Escape gives up |
| Super+Up | Maximise, or back. A half of the screen becomes the upper quarter; a lower quarter the half |
| Super+Left, Super+Right | Left or right half of the screen; a quarter moves across and stays a quarter. Dragging to a side edge near the top or bottom also gives a quarter |
| Super+Down | Leave full screen or maximised; a half becomes the lower quarter; a normal window is minimised |
| Super+M | Minimise |
| Super+A | Opens or closes quick settings in the corner (`zohara-shell --toggle quick-settings`); a shortcut you can move with `quick-settings` |
| Super+Ctrl+A | Opens the accessibility page of quick settings, or closes it when that page is up (`zohara-shell --toggle accessibility`); a shortcut you can move with `accessibility` (see "Accessibility page") |
| Super+W | Opens or closes the overview: the windows of this desktop, on each screen, as a grid of live pictures under a strip of the desktops (`overview` in `[shortcuts]`); see "Overview" |
| Super+plus, Super+minus, Super+0 | The magnifier: larger, smaller, off (see "Accessibility: magnifier"); `magnify-in`, `magnify-out`, `magnify-reset` in `[shortcuts]` |
| Super+Alt+C | The next colour filter of the whole screen; `colour-filter` in `[shortcuts]` |
| Super+Ctrl+O | Shows or hides the on-screen keyboard along the bottom of the screen (`zohara-shell --toggle keyboard`; a tile in quick settings does the same); `on-screen-keyboard` in `[shortcuts]`; see "On-screen keyboard" |
| Super+Shift+Escape | Force close: the pointer becomes a cross; a click on a window ends it as Force quit does (asked to stop, killed if it stays); Escape or a right click gives up; `force-close` in `[shortcuts]`; see "Window feel" |
| Super+X | Opens or closes the power menu by the bar (`zohara-shell --toggle power-menu`); a shortcut you can move with `power-menu` |
| Super+O | Keeps the turn the built-in screen has, or lets it follow the laptop again (`rotation-lock` in `[shortcuts]`); only with a sensor |
| Power button | What `[power] power_button` says (`power-button` in `[shortcuts]`); also on the lock screen, where only sleep acts |
| Caps Lock, Num Lock | When one changes, a short notice says "Caps Lock on" or "Num Lock off" (`zohara-shell --notice`). Not on the lock screen |
| Keyboard layout (more than one) | When the layout changes, a notice says "Keyboard: English (US)" and the like. With one layout nothing is said. Not on the lock screen |
| Super+Shift+N | Opens or closes the list of notifications (`zohara-shell --toggle notifications`); Super+N stays night light |
| Super+V | Opens or closes the clipboard history (`zohara-shell --toggle clipboard`); a shortcut you can move with `clipboard` |
| Super+period | Opens or closes the emoji picker (`zohara-shell --toggle emoji`); a shortcut you can move with `emoji` |
| Super+/, Super+F1 | Opens or closes the list of the shortcuts, as they are now (`shortcuts` in `[shortcuts]`); see "Shortcut list" |
| Super+P | Opens or closes the displays panel: This screen only, Mirror, Extend, Second screen only (see "Displays panel"); a shortcut you can move with `displays` |
| Super+E | Your home folder, in the file manager |
| Super+R | A box to type a command in (Enter runs it, Escape closes) |
| Super+Space | The next keyboard layout, going round (the layouts of `[keyboard] layout`); nothing with one layout. Also on the lock screen. An xkb option that also takes Super+Space (`grp:win_space_toggle`) would switch twice |
| Super+D | Show the desktop (minimise everything); again brings it back |
| Super+Shift+Left, Super+Shift+Right | Move the window to the next screen |
| Super+drag | Left button moves a window from anywhere on it; right button resizes it from the nearest corner |
| Super+1 to Super+4 | Go to desktop 1 to 4 (the others: the bar, the overview, or going round with Super+Ctrl+Left and Right) |
| Super+Alt+1 to Super+Alt+9 | The taskbar's Nth program: shown, or started when it is pinned and not running (`taskbar-1` to `taskbar-9` in `[shortcuts]`); see "Super+Alt+1 to 9" |
| Super+Ctrl+Left, Super+Ctrl+Right | The desktop before or after, going round |
| Super+Ctrl+D | A new desktop, and the screens go to it (`new-desktop`); with `dynamic`, to the empty one at the end. Nothing at 16 |
| Ctrl+Alt+Tab | The window switcher that stays open when the keys are let go (`sticky-switcher`): arrows or Tab choose, Enter or a click switches, Escape closes. Opens with one window too; another shortcut (and any with Super) closes it and acts; it also closes for the password dialog, or when its screen goes |
| Super+Ctrl+F4 | Closes the desktop shown (`close-desktop`): its windows go to the one on the left (from the first, the second one's join it); no window is closed. Nothing with one desktop |
| Super+BackSpace | The desktop shown before the one now (`last-desktop` in `[shortcuts]`); again goes back to the other one. Nothing before the first change |
| Super+Alt+Up | A normal window becomes as tall as its screen (`maximise-vertical`); again gives back its old size. Not on a maximised, snapped or full-screen window |
| Super+Alt+Right | A normal window becomes as wide as its screen (`maximise-horizontal`); again gives back its old size |
| Super+Shift+1 to 4 | Send the window to that desktop and stay |
| Super+Ctrl+Shift+Left, Right | Take the window to the desktop before or after |
| Super+F | Full screen, or back |
| Super+Z | Opens or closes the snap layouts panel for the window in use (`snap-layouts` in `[shortcuts]`); see "Snap layouts" |
| Volume, mute and microphone keys | Change the sound and show the level (`wpctl`), also on the lock screen |
| Play, pause, next, previous and stop keys | The player that plays (MPRIS) does it, and a notice says its title and state; no title on the lock screen (`media-play-pause`, `media-pause`, `media-next`, `media-previous`, `media-stop` in `[shortcuts]`). Programs no longer see these keys |
| Keyboard light keys | A third up or down, or off and on, with the level shown (`keyboard-light-up`, `-down`, `-toggle`), on a keyboard whose light the system offers |
| Touchpad key | The touchpad off or on until the session ends, with a notice (`touchpad-toggle`, `touchpad-on`, `touchpad-off`); nothing without a touchpad |
| Brightness keys | Change the screen's light and show it (through `logind`), also on the lock screen |
| Super+Shift+S | The chooser (see "The chooser" under Screenshots): a toolbar at the top of the screen. Drag an area and Enter or a double click saves that part; or a window or a whole screen under the pointer. Escape goes back; Cancel or another button gives up |
| Super+Shift+R | Screen recording: the chooser opens for a video; while a recording runs, it stops it (`record`; see "Screen recording and instant replay") |
| Super+Alt+R | The screen under the pointer is recorded at once, or the recording stops (`record-screen`) |
| Super+Alt+G | Instant replay's last seconds are saved (`replay-save`; `replay-toggle` switches it, no key by default) |
| Alt+F4, Super+Q | Close the window |
| Alt+Space | The window menu (arrows, Enter, Escape) |
| Super+Enter | Terminal |
| Super+L | Starts the lock screen program (`zohara-lock`, or `swaylock` where that is not installed; `ZOHARA_LOCK` names another: a whole path, or a name in `/usr/bin` or `/usr/local/bin`) |
| Print Screen | Saves a picture to `Screenshots` in the pictures folder (`grim` must be installed), puts it on the clipboard (`wl-clipboard`) and shows a card with it; see "Screenshots". `ZOHARA_SCREENSHOT` names one program with its arguments instead (no shell; a whole path, or a name in `/usr/bin` or `/usr/local/bin`); it alone gets the connection that may read the screen |
| Super+Shift+C | The colour picker: a round magnifier at the pointer; a click or Enter copies the colour, Escape gives up (`pick-colour`; see "Colour picker") |
| Alt+Print | The window in use alone (`screenshot-window`): its content, without the title bar the desktop draws. Needs `grim` 1.5 or later |
| Ctrl+Alt+F1 to F12 | Another console |
| Ctrl+Alt+Backspace | End the session at once |

### Fine steps, and keys that wait

- Shift with a volume or brightness key steps by 1% instead of 5% (the software light: by 1 instead of 10). The actions
  are `volume-up-fine`, `volume-down-fine`, `brightness-up-fine` and `brightness-down-fine`. Programs no longer get
  Shift with these keys, unless the person has given them to something else in `[shortcuts]`.
- A media key is for a player that plays; with none playing, for the one the last media key controlled
  (`$XDG_RUNTIME_DIR/zohara-media-last-DISPLAY`); else as before. A pause clicked inside a player is not remembered.
- Any shortcut may be written `"Release:Super+X"` (acts when the key is let go) or `"Hold:Super+X"` (acts after 600 ms).
  There are none by default. Another key in between cancels. A plain shortcut of the same keys then acts on a short press,
  when they are let go. An action written only this way loses its usual keys, as with any key of your own. Not for
  `XF86PowerOff`, `lock` or the two window switchers. Nothing fires on a locked screen (unless the action works there), while a
  program has the shortcuts, or once the overview, switcher, displays panel or a chooser has opened.

### Double-click time, finger marks and hold as right click

- `[mouse] double_click_ms` (100 to 2000): the time between two clicks of a double click on our title bars and in the
  screenshot chooser; the shell also sets the GNOME key `org.gnome.desktop.peripherals.mouse double-click` from it, for
  GTK programs, and resets the key when the setting is removed (only if it set it). Left out: 500 ms on title bars, 400 ms
  in the chooser, and the key is not touched. Qt, KDE and X11 programs are not told.
- `[touchscreen] show_touches` draws a ring under each finger (at most ten).
- `[touchscreen] hold_right_click` lists programs by `app_id` (`*` and `?` allowed; at most 64 patterns). In those, one
  finger held still (within 12 points) for 600 ms on a window becomes a right click: the program's touch is cancelled
  first. Not on a title bar, a menu, a bar or a panel. Empty by default: GTK programs handle a long press themselves and
  would show two menus.

## Screenshots

```toml
[screenshots]
folder = "~/Pictures/Screenshots"  # a whole path, or starting with ~, $HOME, $XDG_PICTURES_DIR (or another of
                                   # user-dirs.dirs); left out: Screenshots in the pictures folder
copy = true                        # the picture is on the clipboard at once
card = true                        # the card below
```

A folder that is not one, or cannot be made or written to, gives the usual folder and the card says so. When no picture
can be saved (full disk, no folder, no `grim`) the card says why, also with `card = false` or do not disturb.

* **The card** (compositor's or a hand-started shell) is in the corner by the bar, opposite the notifications: the
  picture small, **Copy** (stays on the clipboard after the card is gone, `wl-copy` serves it), **Open** (`xdg-open`),
  **Show in folder** (`org.freedesktop.FileManager1`, else the folder is opened), **Delete** (`gio trash`, never erased).
  It goes after 8 seconds, stays while the pointer is on it, closes with its cross, another panel or the lock. It never
  takes the keyboard. By keyboard: the same buttons are on its entry in the notification list (Super+Shift+N).
* **Edit** (card and list, between Copy and Open) opens the picture editor, a shell window (`shot_edit.rs`), not the card's
  layer: Pen, Highlight, Arrow, Box, Text, Blur, Crop as toggles; six colours; Thin, Medium, Thick; Undo and Redo (also
  Ctrl+Z, Ctrl+Y, Ctrl+Shift+Z). Copy puts the edited picture on the clipboard. **Save** (Ctrl+S) asks "Replace the
  screenshot?" and writes over the file, only if the file is still the one the screenshot wrote. **Save as new file**
  writes `<name> (edited).png` beside it (a number when taken; no file that is there is written into) and does not ask.
  **Close** asks when there are changes. Save writes a new file whole and then gives it the name, so a full disk leaves
  the old picture. The blur is real pixelation (blocks of 12 pixels or a hundredth of the longer side, averaged; a thin
  drag is widened to a block, and no sliver is left at its edge) on the full picture; a mark is drawn over what is under
  it when it was made. A click without a drag leaves no shape and no crop. The window copy is at most 1000 pixels on its
  longest side and fits the first screen; the full picture is made only for Copy and Save. Not done: text is drawn with
  cairo's simple text, so scripts that join their letters (Urdu, Hindi) are not shaped. Only the file the editor was opened on is read. The window is hidden while the screen is locked and
  shows again after. Known limit: after Save over the file, the list entry's Copy, Open and Delete say the file changed
  and do nothing (its Written identity is from the screenshot); the editor's own saved file is current.
* **Do not disturb**: no card and no popup for a saved picture; the entry is in the list. A failure is still shown.
* **Lock**: no card over it, no picture behind it, and a delayed picture that was waiting is given up.
* The card and the count are not in pictures: the compositor leaves out the `zohara-screenshot` surfaces of the shell it
  started itself, and of nothing else. Any program can give its surface that name, so with no shell of the compositor's
  own nothing is left out, and the card of a hand-started shell is in the next picture.
* The shell takes the word of a saved or failed picture from the compositor's process alone (the kernel names the
  sender of each datagram): the screenshot script answers the compositor on a pipe, and the compositor passes it on. Any
  other program's line is refused (`shot:refused` in the event log), so none can put up a card whose Delete names a file
  of its choice. The line says which file was written (disk, number, size, time): Copy, Open, Delete and the small
  picture leave alone a file that has taken its name since.
* Two pictures in the same second get two names (`... (2).png`); a name that is taken, also by a link, is never written
  to.
* **Quick settings' camera button** (only in the shell the compositor started): Area, Now, In 3 s, In 10 s, and under
  them Record, Replay on or off, and Save while the replay runs. A count is on the screen while it waits. The request is `screenshot 0|3|10` on the control socket and is taken from that shell's
  process alone, as the kernel names the sender: any program can write to the socket, and could read the picture.
  A hand-started shell's button starts the area pick at once, as before.
* A window with `hide_from_capture` is dark in pictures of the screen or a part; Alt+Print on it takes nothing and says so.
* **The chooser** (Super+Shift+S, and quick settings' Area): a toolbar of eight boxes at the top of the screen under the
  pointer: Area, Window, Screen, Now, 3 s, 10 s, Pointer on/off, Cancel; under it the switch Picture / Video (for Video see
  "Screen recording and instant replay"). The choice of source, delay and pointer stays
  while it is open. Area: drag with the pointer or a finger; the area then has eight handles (drag one to change a side or
  corner, drag inside to move it; a press reaches a handle a few points outside its square too) and shows its size in
  the screen's pixels above it. A release keeps the area. Arrow keys move it by 10 points, Ctrl+arrow by 1 (a point is more than one pixel where the
  interface size is above 100 percent); Shift+arrow grows or shrinks
  the side the arrow points at (one reading of "Shift for one direction"). Enter or a double click on the area takes it.
  Window: the window under the pointer is lit and a click (or Enter) takes it alone, without what covers it; a window kept
  out of captures says so. Screen: the screen under the pointer, taken as its own part. A delay (3 s or 10 s) counts on
  the screen from the choice. While it counts there is no shade and the programs have the keys, the pointer and the
  fingers again (open a menu, hover something), except Escape; the window of the Window source is the one chosen at the
  start, the area or screen is taken as it looks at the end. The count and the toolbar are never in the picture.
  Escape: while counting, stops the count; with an area, takes the area away; otherwise closes the chooser. Locking ends it.
  Nothing of the chooser is drawn in a capture except the shade, as before. The pointer option is grim's `-c`; a program
  named by `ZOHARA_SCREENSHOT` finds it in `ZOHARA_POINTER=1`. There is a toolbar on every screen, so a finger on
  another screen than the pointer finds it. Not done: keyboard focus on the toolbar.
* A card entry is only as good as its file: moved, renamed or changed, its buttons say that nothing was done.

## Colour picker

* Opened by Super+Shift+C, by `zohara-shell --pick-colour`, or by the "Colour picker" tile of quick settings (hidden until
  ticked on the Edit page). A round magnifier follows the pointer (above a finger): the pixels round it enlarged, the one
  in the middle framed, its `#RRGGBB` under it. A left click, a lifted finger or Enter takes that colour; Escape, another
  button, the lock or Super+Shift+S closes it. No program gets the keys, the pointer or a finger meanwhile.
* The compositor reads its own picture as a capture has it (`colour_picker.rs`): without the night light, the colour
  filters, the magnifier, the pointer and the picker itself; a window kept out of captures and the password dialog are
  not in it. It sends the running shell `colour R G B FORM`; the shell takes it from the compositor alone, puts the text on
  the clipboard (`wl-copy`) and shows "Copied ...".
* `[colour_pick] form = "rgb"` copies `rgb(r, g, b)` instead of `#RRGGBB` (`hex`, the usual).
* Real screens only: inside a window on another desktop it does not open. Without a running shell the colour is not
  copied. Arrow keys do not nudge the point.

## Start menu power entries

Sleep, restart and shut down ask the system (`systemctl`), Log out ends this login session, Lock starts `zohara-lock`.
Hibernate and "Restart to firmware settings" (press it twice) are there when `logind` offers them (D125).
Tested in the VM; after a suspend the VM's own graphics driver does not bring the picture back, so that part is not
tested.

## Power menu (Super+X)

A small panel by the bar, in the start menu's look: Settings, Terminal, Files, Task manager, Run..., Lock, Sleep,
Hibernate, Sign out, Restart to firmware settings (asks first), Restart, Shut down. Hibernate and the firmware entry are
there only when `logind` offers them (D125). An entry for a program that is not installed is left out (Settings: `zohara-settings`; Terminal:
`ZOHARA_TERMINAL` or the first of foot, kitty, alacritty, konsole, xterm; Files: `xdg-open`; Task manager: the first of
plasma-systemmonitor, gnome-system-monitor, missioncenter, xfce4-taskmanager; Lock: `zohara-lock`). Sign out, Restart and
Shut down ask first with Cancel focused. Escape or a click outside closes it. The power entries use the same commands as
the start menu's. The confirming button does nothing for the first 0.6 seconds, so a double click cannot confirm.
Terminal does not read `[programs] terminal` of `compositor.toml` (Super+Enter does), so the two can
differ. VM test 68 (opening and closing) passes; the look, place, entries and questions are not
tested.

## Taskbar corner

The status button (`quick-settings` part) shows network, sound and battery; a click opens quick settings: Wi-Fi with the
Wi-Fi page (networks and passwords), Bluetooth, power mode, do not disturb, the sound output, volume, screen light, and a
second row with two tiles:

* **Night light**: the same state as Super+N. The shell asks the compositor over `$XDG_RUNTIME_DIR/zohara-control-$WAYLAND_DISPLAY`
  (one line a datagram: `night-light on`, `off` or `toggle`; nothing else is accepted). The compositor writes the state
  back to `$XDG_RUNTIME_DIR/zohara-night-light-$WAYLAND_DISPLAY` (`on` or `off`), which the tile reads. The tile is shown only when that file
  is there. VM test 69 (the socket) passes; the tile click is not tested.
* **Night light by the clock** (`[night_light]`): `schedule = "off"` (the default), `"custom"` (`from` and `to` as
  `"HH:MM"`, the window may run past midnight) or `"sunset"` (sunset to sunrise at `latitude` and `longitude`, both or
  neither; with neither it is 19:00 to 07:00). A scheduled change fades over a minute; Super+N, the tile and the socket
  fade in a second. The hand choice holds until the next scheduled change (also one slept through), and a change to the
  night light settings clears it.
  The schedule is read every 5 s; the local time comes from `/etc/localtime` (no location service, no time-zone crate).
  VM test 84 checks the file's state only: the VM's card has no colour table, so the colours and the fade are not seen.
* **Text size** (a slider, `Aa`, under the screen light; 80% to 200% in steps of 5%): the same size as `text_scale`. The shell
  sends `text-scale 1.25` over the control socket (only 0.8 to 2 are accepted); the compositor keeps the choice in
  `$XDG_STATE_HOME/zohara/text-size.toml` (else `~/.local/state`) and holds it until `text_scale` in the settings file
  changes. The slider's place is the compositor's state file (below). No display page exists yet, so it sits on the main page.
* **Airplane**: Wi-Fi off with `nmcli radio all off`, and Bluetooth off. Turning it off brings back what was on when it
  began. Mobile broadband (WWAN) is turned off with the rest but is not turned back on. The record is kept by the shell in
  memory: if the shell restarts in airplane mode, Wi-Fi and Bluetooth both come back on. The tile is
  hidden when there is no radio at all, and it is on when every radio there is off. Not tested: the click (the VM has
  pretend Wi-Fi radios, test 43, and no Bluetooth).

* **Bluetooth** opens a page, not a switch: the switch is at the top of the page (On or Off). Each paired device has its
  battery when BlueZ gives one (`Battery1`), a Connect or Disconnect button and a Forget button (it asks first). The
  devices come from `busctl tree org.bluez`; a device is connected or disconnected with `Device1.Connect` or `Disconnect`.
  "Add a device" (left of the switch) opens the pairing page, see D79 below. Not tested: the page on a real screen (the VM
  has no Bluetooth).
* **Sound input**: the microphones are listed when there are two or more, as the outputs are. A microphone slider
  appears only while a program records (`pactl list short source-outputs`) and moves the default source. Monitors are
  not listed.
* **Keyboard light**: a slider where the keyboard has a light (a folder under `/sys/class/leds` named `*kbd_backlight*`
  or `*kbdlight*`). It is written through logind as the person who is signed in (`SetBrightness`, subsystem `leds`),
  never as root, and it can go to off. `ZOHARA_LEDS_DIR` names a stand-in for tests.
* **Screenshot** (the camera button in the bottom row): see "Screenshots". "Area" closes the panel and sends
  `screenshot-area` over the control socket; the compositor starts the same area pick as Super+Shift+S. The word takes
  nothing after it.
* **Media card**: shown when a player on the session bus is playing or paused (MPRIS, read with `busctl --user`): its
  title, its time, previous, play or pause, next. The seek bar is there only when the player says `CanSeek`; a seek
  sends `SetPosition` for the track's id. While the panel is open the position moves every second without a redraw; a
  new track or a new player redraws the panel. Not tested: the card with a real player (the VM has none).

A click on the clock shows the month. Its tooltip gives the full date and the time in each extra zone the preset names
(`zones = ["Europe/Berlin"]` on the `clock` part; a name is accepted only when it is a file in `/usr/share/zoneinfo`;
the first 8 names are used, in the clock's 12 or 24 hour form).

The corner's pictures (`status.rs`), added in the taskbar-corner feature:
* **Wi-Fi** shows the strength of the network in use (none, weak, ok, good, excellent; `nmcli` `SIGNAL` from the last scan),
  and the tooltip gives the percentage. Wired is still the cable picture.
* **VPN** (`network-vpn-symbolic`) when a VPN or WireGuard connection is up (`nmcli connection show --active`).
* **Airplane** (`airplane-mode-symbolic`) while the shell's own airplane record is kept (the tile's state).
* **Moon** (`weather-clear-night-symbolic`) while do not disturb is on, "auto" beside it when it came on by itself, and the number of kept notifications
  (only when there are some). Read every two seconds, like the other pictures.
* **Sound**: a scroll over the sound picture changes the volume by one step (`wpctl`), a middle click mutes it. Both run
  off the main thread and the picture follows on the next two-second tick. A wheel notch is one step; a touchpad
  scrolls 30 pixels for a step.
VM test 85 passes. It finds the sound picture by trying middle clicks.

The keyboard layout button (`keyboard-layout` part, D72, in the default preset just before the clock): two letters of
the layout in use, by its code in `[keyboard] layout` (us and gb show EN, pk UR, de DE, fr FR, ara AR and so on; a code
not in the table shows the first two letters of the layout's name), the full name in the
tooltip. It is hidden with one layout or with no compositor. A click sends `layout next` on the control socket, which
does what Super+Space does. The compositor writes `$XDG_RUNTIME_DIR/zohara-layout-$WAYLAND_DISPLAY` each round when it
changes, three lines: the number of layouts, the mark, the full name. The shell reads it every half second and again
120 ms after a click. No new shortcut or setting: Super+Space and `[keyboard] layout` are as before.
VM test 92 (`compositor/vm/tests/92-keyboard-layout-bar.py`) passes (9/9). Not checked: that it is
hidden with one layout.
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
* `[windows] drag_to_desktop = true` (default off): a dragged window held at the left or right edge for 0.7 s goes to the
  desktop on that side, still in hand; its dialogs go too. It happens once per visit to the edge, only at an outer edge
  of the screens and never round from the last desktop to the first. Let go sooner and it snaps to the half as always
  (also after the change, if let go while still at the edge). `desktops.rs` (`flip_side`, `EdgeWatch`, `edge_flip`).
* Until a bar lists the windows, a click or tap on empty ground with every window minimised brings the last one back.
* Shaking a dragged title bar (three turns of at least 60 points, within 0.9 s) minimises the other windows of the
  desktop (dialogs of the shaken window stay); shaking again brings them back. `[windows] shake = false` turns it off.
* `[windows] focus = "follows-mouse"` (`"hover"` is still read): the window the pointer rests on takes the keyboard after
  `focus_delay` milliseconds (150). It is not raised unless `raise_delay` is set. See "Window feel" below. The default is
  `"click"`.
* `[windows] placement = "center"` (also written `place`): a new window (not a dialog) opens in the middle of its screen.
  The default, `"cascade"`, is as before: a little further down and across for each new window, kept on the usable part
  of the screen with its title bar on it (`settle`).
* Stretch: a middle click on a maximise button of a frame we draw makes its normal window as tall as its screen, and a
  right click as wide (the shortcuts above do the same). Asked again, it goes back to its old size and place; the other
  way from a stretch changes the axis and keeps the old size. Moving or resizing by hand (the edges, the keyboard move)
  ends a stretch and keeps the size it has; a drag by the title bar gives the old size back, as for a maximised window.
  A window that is maximised, snapped or full screen is left as it is. Logged as `stretch: Vertical WxH`, `stretch: back to`.
* `[windows] remember = true` (default off): a program's window opens at the size and place it was last closed at, kept
  per app id in `$XDG_STATE_HOME/zohara/windows.toml` (else `~/.local/state/zohara/windows.toml`). A window that closes
  maximised, snapped or full screen is kept at the size it had before. Dialogs, windows with a parent and windows with no
  app id are never kept. Its place is kept on its screen and its size no bigger than the screen. A second window of the
  same program is moved 32 points down and right when it would sit exactly over the first. A window rule
  (`[window_rules]`) for the program wins, and so does a `[windows]` place of `"center"` for a remembered one (the
  remembered place wins). The file holds the newest 64 programs; a damaged, too big (over 256 KiB) or hostile entry is
  ignored; it is written whole. Logged as `remembered: placed at X,Y WxH`. Not tested on a real screen.
* Window rules, table form (`[window_rules]`, in `window_rule.rs`): an entry is a place (`"left"`) as before, or a table.
  `app_id` and `title` are patterns (`*` any text, `?` one character, no regular expressions); `app_id` is the entry's key
  unless given, so a rule for any program with some title is written `"*" = { title = "*bank*", hide_from_capture = true }`
  (an invented name there matches no program, and nothing warns of it). An exact app id is looked at before a pattern, one with a title first, else in key order; the first rule
  that matches is used. The keys:
  - `start` (`maximised`, `left`, `right`), or `size = [w, h]`, `position = [x, y]` (from the usable area's top left),
    `center = true`; a size alone centres. Never off the screen or bigger than it.
  - `desktop` (1 to 16; a number past the last desktop goes to the last one), `screen` (a connector, or "make model serial"), `above`, `below` (not together with `above` or `pip`), `on_all_desktops` (wins over `desktop`).
  - `opacity` (0.2 to 1; not while full screen), `pip = true` (opens small in a corner, see "Small windows"),
    `animation = false` (no arriving, leaving or stretching pictures),
    `corner_radius` (0 to 24; only frames the compositor draws). `shadow = false` leaves out the shadow of a frame
    the compositor draws, `shadow = true` draws it also when the settings switch shadows off. `blur = false` is accepted
    and does nothing: the compositor draws none.
  - `idle_inhibit = "fullscreen"`: the screen stays on while the window is full screen on the desktop shown.
  - `hide_from_capture = true`: screenshots, recordings and image-copy-capture show a plain dark area instead of the
    window, its title bar, menus, popups and dialogs, also while it closes, is minimised or is in the overview; the
    switcher leaves its title empty; the program's drag and pointer pictures are left out. You still see it. Any matching
    rule that says so hides the window, not only the first. Not covered: the title where another program writes it (the
    taskbar gets the list of titles), and a program's own panels or bars that are not windows.
  A bad entry is logged as `window_rules."KEY" left out: WHY` and skipped. A changed file applies to new windows. For open
  windows the only change is that newly matching ones are hidden from captures at once; a window once hidden stays hidden
  until it closes, whatever its title or the file says later. A title set after a window first appears can hide it but
  changes nothing else. Test 96 (`vm/tests/96-window-rules.py`) passes.
* Attention: a program that asks for attention through xdg-activation without the right to take the keyboard (the right is
  given only to a token made while the program in use has the keyboard) does not get focus; its window is noted in
  `attention:` in the log and kept in `protocols.attention` until the person goes to it. The taskbar shows it: the compositor writes the list to `zohara-attention-$WAYLAND_DISPLAY`, and the button is marked
  (see "Taskbar badges, progress and attention").
* Move and resize work with the pointer and with a finger.
* Minimise and restore go to and from the window's button when the bar has sent its place with
  `zwlr_foreign_toplevel_handle_v1.set_rectangle`: the window shrinks to the button as it fades, and grows out of it when
  it comes back. Without a rectangle it fades in place, as before. The rectangle is relative to the bar's layer surface
  when the surface sent is one; any other surface gives it in screen points. Zero size takes the rectangle away.
  Zohara's shell reports every button's place; from a taskbar that does not, the animation is the fade.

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
snap_assist = true             # after a window is snapped to a half, the other windows are offered for the free half
text_scale = 1.25              # 0.8 to 2 for all text; left out: 1 (see "One text size" below)
shadow = true                  # framed windows throw a shadow
shadow_size = 24               # how far it reaches, 0 to 64 points
shadow_strength = 0.35         # how dark, 0 to 1
shadow_colour = "#000000"
```

The shadow (`render/shadow.rs`) lies a little below the window and only outside it, so nothing darkens a see-through
window from behind. Maximised, snapped and full-screen windows have none. Programs that draw their own title bar draw
their own shadow. A unit test draws it with OpenGL in software and compares every pixel; VM test 155
(`vm/tests/155-window-shadow.py`) passes.

Programs that draw their own title bar round their own corners. A closed window fades out where it was. Maximising and restoring stretch the old picture to the new place as it fades.

### Desktop buttons

The bar numbers the desktops and marks the one shown; a click goes there. The list is given by `ext-workspace-v1`, so
other taskbars can use it. A saved bar layout shows them once it has a `workspaces` part.

Desktops: `[desktops] count = 1` to `16` (4 when absent), `names = ["Work", "Home"]` (in order; each at most 24
characters; control characters are taken out and the ends trimmed; an empty one, or none, is "Desktop 2" and so on) and
`dynamic = true` (empty desktops go when left, and one empty desktop is kept at the end; no plus and no crosses). A count
changed while it runs moves the windows of the desktops that go to the last one left; no window is lost. A name or count
changed by hand in the overview is kept in `$XDG_STATE_HOME/zohara/desktops.toml` (else `~/.local/state`), written whole
and read only while the `[desktops]` settings are the same as when it was written: a changed settings file wins. The
settings file is never written. The name is the `ext-workspace-v1` name of the desktop; on any change the taskbar gets
new handles (the old ones are `removed` first). When the desktop changes, the shell shows the name for a moment in the usual
notice look (`zohara-shell --notice desktop NAME`, logged as `notice desktop NAME`). Code: `desktops.rs` (`Layout`,
`kept`, `settle_desktops`, `set_layout`, `add_desktop`, `remove_desktop`, `name_desktop`), `desktop_memory.rs` (the state
file), `workspaces.rs` (`sync_workspaces_layout`).

### Outer corners

`[corners]` in the settings file: `top_left`, `top_right`, `bottom_left` and `bottom_right`, each `"none"` (the default),
`"show-desktop"`, `"start-menu"`, `"quick-settings"`, `"overview"` or `"lock"`. Pushing the pointer into a corner does its action once; the
pointer must leave the corner before it counts again. Only the outer corners of the whole arrangement count: a corner that is
not the corner of a screen (where two screens meet, or the corner of the bounding box that no screen has) does nothing. The
corner is the pixel of the arrangement's corner, reached by pushing against the edges.

Nothing happens in a corner while the screen is locked, while a pointer button is held, while a grab moves a window (a drag)
or while a program is full screen. A program that holds the pointer (a pointer lock) gets no corner either. Code: `corners.rs` (the geometry and the once-per-visit watch), `input.rs` `corner_motion`, `config.rs` `Corners`.

## Overview (Super+W, or a corner set to "overview")

Every window of this desktop that is on a screen, shrunk into a grid of live pictures with its title (the picture is the
window itself drawn at its new size, not a copy). The grid has as many columns as make the pictures largest, keeps each
picture in its proportions and never shows one larger than it is; a short last row is centred. Each screen has its own
grid, on the part bars leave free. A strip at the top of each screen shows the desktops by name, and a plus at its end adds one (not with `dynamic`, at most 16); the current one is
lit. The overview is drawn over the windows and the wallpaper, under the bars and notices.

| Keys and clicks | What it does |
|---|---|
| Super+W again, Escape | Leaves it; nothing changes |
| Tab, Shift+Tab, arrows | Move the mark (arrows: within the screen; Up and Down by a row). A frame shows the marked picture |
| Return, Enter, click on a picture | Goes to that window and leaves the overview |
| Delete, middle click, click on the cross of a picture | Asks that window to close; it leaves the overview, the rest stay |
| Drag a picture onto a desktop of the strip | The window moves to that desktop and leaves the overview; the rest stay |
| Click on a desktop of the strip | Goes to that desktop and leaves the overview, after 0.35 s (the wait is for a second click) |
| Drag a desktop of the strip onto another | It takes that place, with its name and windows (not with a finger) |
| Click on a desktop's name twice quickly | Renames it: the letters typed (up to 24) replace the name, Enter keeps it, an empty name gives the number back, Escape gives the rename up; the overview stays open |
| Click the plus at the end of the strip | A new desktop at the end (not with `dynamic`, at most 16) |
| Click the small cross on an empty desktop that is not the one shown | Removes it; the desktops after it come down one (not with `dynamic`) |
| Click on nothing | Leaves it |

* Nothing typed reaches a program while it is open: every key is taken, except the console keys and Ctrl+Alt+Backspace.
  A shortcut that is an action leaves the overview and does its action (the volume, screen and Print Screen keys do not
  leave it).
* It does not open on the lock screen, while a screen part or a displays panel is being chosen, or while a button is held.
  Over a full-screen window it does open: that window stays full screen under it and is a picture in the grid like the
  others, and it is still full screen when the overview is left. It leaves when the screen locks, when a window goes full
  screen after it was opened, when a screen goes away (the windows go on to the screens that are left), and when the last
  window leaves it.
* Leaving with Escape, Super+W, a corner or a click on nothing puts each picture back on its window first, over the
  animation time (`overview: leaving`); it ends after that (`overview: closed`). Keys and clicks are taken and ignored in
  that time. With `[appearance] animations = false`, or a choice of a window, it ends at once.
* A minimised window of this desktop is a card in the grid, with the word "minimised" and no picture, under its title. A
  click or Enter on it brings the window back (it is restored, not shown on the strip). A card's title is dark in a capture
  when the window is kept out of captures, as a picture's is.
* Each window's program icon is drawn at the left of its title: its own `xdg-toplevel-icon-v1` picture (its largest buffer,
  drawn as a texture from the program's buffer, `toplevel_icon::icon_of`). A window with no icon of its own gets its first
  letter on a disc of a colour made from its title. The Alt+Tab switcher shows the same mark on each row, and the labels
  move right to make room. A program's icon name is not looked up in the icon themes.
* With `[appearance] animations = false` the pictures are placed at once, with no movement.
* The strip shows each desktop small, with its windows where they are, and its name. A new window joins the grid. A tap
  with a finger does what a click does (dragging by finger is not built).
* It also leaves when a launcher or a shell question takes the keyboard. Print Screen takes a picture of it and leaves it
  open. Leaving it has no animation.
* Not in it: the rounded corners and frames of the windows, and the desktop-entry icons (only a program's own icon is shown).
* Logged as `overview: opened with N windows on M screens`, `overview: tile I at x y w h`, `overview: desktop D at x y w h`,
  `overview: chose tile I`, `closed tile I`, `moved tile I to desktop D`, `went to desktop D`, `overview: closed`, and
  `overview: desktop added, N in all`, `overview: desktop D removed, N left`, `overview: desktop moved D to E` and
  `overview: leaving`; the keys and the edge log `desktops: closed D, N left` and `desktops: window carried to D`.
* Code: `frame/overview.rs` (the grid, the strip and the mark are pure functions with unit tests; the rest is the State's
  methods), `render/desktop.rs` draws it, `input.rs` takes the keys and clicks, `Action::Overview` in `config.rs`.
  Test 98 (`vm/tests/98-overview.py`) and test 103 (`vm/tests/103-overview-more.py`, minimised cards, the full-screen opening,
  the leaving animation) are written; 103 passes in the VM.

## Snap layouts (Super+Z, the maximise button, a drag to the top)

Five layouts: two halves; two thirds and one third; one third and two thirds; three columns; four quarters. Each zone is a
small picture in a panel by the window's maximise button (or at its top left corner, from Super+Z). A zone is offered only
where the window fits it: its least size and its frame must fit, and the columns only where a third of the screen is at
least 320 points wide. The zones are on the part of the screen the bars leave free, with the gap the halves use.

* Resting the pointer on a maximise button for 0.4 s opens the panel by it (title bars this desktop draws; GTK programs draw
  their own). It takes no key: typing goes on in the window in use and closes the panel, and so does moving away. Super+Z opens it for the window in use, with
  its first zone marked. Moving the pointer over a zone marks it.
* Enter, or a click on a zone, puts the window there. Tab and the arrows move the mark (round at the ends). Escape, a click
  elsewhere, or Super+Z again closes it. Any other key closes it and goes on as usual. The panel goes when the screen
  locks, or when its window is no longer in use.
* After a window goes into a zone, snap assist offers the other windows for the first free zone of that layout, as it does
  for halves; after each choice it offers the next free zone.
* Dragging a window to the top of the screen (the top 96 points) shows the layouts as a bar; a drop on one of its zones
  places the window there. A drop at the very top edge, not on the bar, still maximises.
* A window in columns is maximised by Super+Up and given its old size by Super+Down, as a half or quarter is.
* `[windows] snap_layouts = false` turns all of it off (the panel, the bar and the hover). On unless set to `false`.
* Touch: a tap on the panel chooses a zone. There is no hover, so a finger does not open the panel by a maximise button.

VM test 97 (`compositor/vm/tests/97-snap-layouts.py`) passes.

## Small windows, opacity and dimming

* **Picture-in-picture.** A small window is a quarter of the screen wide (at least 240 points, its own proportions, at
  most half the height), above the others, on all desktops, also over a full-screen window, in a corner of its screen. It
  comes by the window menu's "Small, in the corner" ("Normal size" ends it), by a window rule `pip = true`, or for a
  window no bigger than half the screen whose title is exactly "Picture-in-Picture" (Firefox) or "Picture in picture"
  (Chromium) when it opens. A browser that writes the title in another language is not recognised.
* Dragged by its title bar (or Super and the button) and let go, it goes to the nearest corner; flicked (faster than 900
  points a second) to the corner that way; pushed more than a quarter past the left or right side of the screens, it
  stays half out. It never snaps or maximises by dragging. Maximise, snap, stretch or full screen make it an ordinary
  window again (it goes back to its old size afterwards). Its small size is not remembered as the program's.
* **Opacity.** Super+Ctrl and the wheel over a window: a tenth a notch, never under 20 percent. The window rule
  `opacity` sets it at the start; "Full opacity" in the window menu makes it solid. Not for a full-screen window.
* **Dimming.** `[appearance] dim_inactive = true` (off unless set) darkens every window but the one in use (the one with
  the keyboard, or the last one while a panel has it). Small windows are not dimmed.
* VM test 128 (`compositor/vm/tests/128-pick-pip.py`): written, not yet run.

## Window menu

A right click or a held finger on a title bar the compositor draws, or Alt+Space for the window in use (also one that
draws its own title bar), opens a menu: minimise, maximise or restore, full screen or back, snap left, snap right,
move, resize, keep above others, keep below others, on all desktops, small in the corner, close (and "Full opacity" above
Close while the window is seen through). Arrows and Enter work it; Escape, a click or tap elsewhere, any shortcut, or the window losing the keyboard
closes it. It takes no grab: while it is open programs get no pointer and no keys except modifiers. A click elsewhere
also counts as a normal click there. Sizes: `[ui.window_menu] width` (140 to 480, usually 200), `row` (20 to 64,
usually 32), `text`, `radius` in `desktop.toml`.

**Force quit** is in the menu, before Close, only while the window is not responding (see below).

**Not responding.** The compositor pings a window when it is given the keyboard or asked to close. No pong within 5
seconds marks it not responding: the log says `window not responding`, and a title bar the compositor draws says
"(not responding)" before the title. X11 programs are not caught: the bridge answers for them. Programs that draw their own title bar show nothing there (only the log). Force quit
sends SIGTERM to the program's process and SIGKILL 3 seconds later if that same process (same start time) is still
there. It is never offered, and never sent, for: X11 windows behind `xwayland-satellite` (they share its process), another
user's programs, the session, the shell, `zohara-lock`, `swaylock` or init. The log says `force quit: TERM to` and
`force quit: KILL to`. Not tested: a real program that hangs; VM test 67 (a program stopped with SIGSTOP) passes.

**Move** and **Resize** hand the window to the arrow keys: a step each (16 pixels), one pixel with Ctrl; Enter, a click
or a touch keeps the result, Escape puts it back. A maximised or snapped window is made normal first. A window **kept
above** stays before the others until a full-screen window covers it. A window **kept
below** stays behind the others, also when it is clicked or in use; its dialogs come before it as usual, and while it is
full screen it covers its screen. Above and below switch each other off. A window **on all desktops** follows you from one
to the next. The five also take shortcuts in `compositor.toml` (`move-window`, `resize-window`, `keep-above`,
`keep-below`, `all-desktops`); none has one by default. VM test 154 (`vm/tests/154-keep-below.py`) is written and has not
been run.

## Wallpaper

* **Slideshow.** `[appearance] slideshow = "/full/path/to/a/folder"` makes the folder's PNG and JPEG pictures take turns
  as the wallpaper of every screen: every `slideshow_every` seconds (5 to 86400, half an hour when not said), in the
  order of their names, or in no order with `slideshow_shuffle = true`. The folder is read again at each turn. A screen
  with a picture of its own in `[wallpapers]` keeps it, and so does a picture chosen by hand in the wallpaper window
  until the settings say something else about the wallpaper. VM test 207.

`wallpaper_fit` is `fill` (covers the screen, the edges cut away), `fit` (all of it, a colour beside it), `stretch`,
`center` (its own size) or `tile`. `[wallpapers."SCREEN"]` says it for one screen. A picture that cannot be used leaves
the old one on that screen. One chosen by hand that cannot be read is also taken back (the choice before it stays, and the
window says so); one that is gone at a later start is passed over for the next in line.

"Change wallpaper" in the desktop's menu (see "Desktop menu and the lock screen's eye") (`zohara-shell --wallpaper`) chooses the picture, the placement and the screen by
hand. The choice is kept in `~/.local/state/zohara/wallpaper.toml` until the wallpaper part of the settings file changes,
which then wins; the settings file is never written. On the control socket: `wallpaper SCREEN|* FIT|- PATH` (`-`: as it
is) and `wallpaper reset`. What each screen shows is in `$XDG_RUNTIME_DIR/zohara-wallpaper-$WAYLAND_DISPLAY`. VM tests 161, 162
(its second screen needs `ZVM_GPUS=2`) and 166 pass.

## Autostart folders

`zohara-session --autostart` (given by `zohara-session-start`) starts the entries of `~/.config/autostart` and of `autostart`
in each folder of `XDG_CONFIG_DIRS` (`/etc/xdg`), once, 3 seconds after the session's own programs. The person's file takes
the place of the system's of the same name. `Hidden`, `X-GNOME-Autostart-enabled`, `OnlyShowIn`, `NotShowIn`, `TryExec`,
`Path` and `Terminal` are read. Five entries of the system are left out though they name no
desktop, because this one does the same itself or they set up Plasma (`NOT_HERE` in `autostart.rs`: `nm-applet`,
`xapp-sn-watcher`, and Zohara's start button, privacy and desktop set-up helpers); the person's own file of that name is started. A program that is also in `~/.config/zohara/autostart` starts twice: keep it in one of them.
VM test 163 passes.

## Shortcut list

Super+/ or Super+F1 shows every shortcut in groups, with the keys as the settings file has them now
(`zohara-shell --toggle shortcuts`; the compositor writes `zohara-shortcuts-$WAYLAND_DISPLAY`). The box to find one has the
keyboard; the arrows and Page Up and Page Down move the list under it. A new action with usual keys
needs its line in `shortcut_sheet.rs`; a unit test names the one that is missing. VM test 164 passes.

## Settings file notice

When `compositor.toml` cannot be used, or entries were left out, or the shell's `desktop.toml` cannot be used, a
notification says which file and why, with "Open the file". It goes by itself once the file is right. The compositor writes
`zohara-settings-notice-$WAYLAND_DISPLAY`. VM test 165 passes.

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
rotate = 90                 # 0, 90, 180 or 270 degrees; the screen is turned as a phone is
flipped = true              # mirrored left to right (with rotate: flipped, then turned, as wl_output names it)
mirror = "DP-1"             # shows that screen's picture; takes no place of its own (see below)
```

Screen programs (`wlr-randr`, `kanshi`; `wlr-output-management` version 4) can do the same while running. Like reading
the screen this is not open to every program: set `ZOHARA_SCREEN_PROGRAM="kanshi"` before the session starts (that
program alone may arrange the screens, and nothing else), or `ZOHARA_ALLOW_SCREEN_CONFIG=1` to open it to all. What
such a program asks holds until the `[screens]` of the settings file change or the session ends.

Turning: a turned screen is as wide as its panel is tall on the desktop, so windows, snapping, the lock screen, the
wallpaper, the pointer and screenshots all follow the turn. The panel is drawn turned by the DRM compositor (smithay's
output transform). `wlr-output-management` `set_transform` sets the same turn (all eight transforms); a program asking
for a turn gets it, and the head reports the turn it has. The log says it: `zohara-session: screen NAME turn _90`.

Mirroring (the settings file, or Mirror in the displays panel): `mirror = "NAME"` lights the screen with the picture of screen NAME. The mirror takes
that screen's mode, scale and turn and no place of its own (it is wherever that screen is, and is not in the desktop
for windows, snapping or the pointer). It needs a mode of the same size on its own panel: a mirror of a 1280x800 screen
on a screen that has no 1280x800 mode is refused. A mirror that gives its own mode, scale, turn or place is refused.
A screen program has no mirror (`wlr-output-management` has no such request), so only the settings file and
the displays panel (Super+P) make one. Any other layout chosen there ends it.
A mirror is not announced to programs as a screen (no `wl_output`): no bar, wallpaper or lock surface is put on it, and a
screenshot program cannot name it (take the screen it shows). A screen program that asks a mirror for another mode,
scale, turn or place is refused. The lock waits for a mirror's locked picture too.

Refused, leaving the screens as they are: every screen off; screens lying over one another; a screen not touching the
others along an edge; a mode the screen does not have; a scale that is not a quarter step; a rotate that is not 0, 90,
180 or 270; a mirror that cannot be shown (see above); adaptive sync. When a program changes a size or switches a screen off without moving anything, the others close
up. After unplugging, what no longer fits is given up (places first), so that one screen is always lit. Positions are
shifted so that the arrangement starts at 0, 0. Windows move with their screen; those of a screen that went move to
another. Bars and menus of a screen that went are closed.

A screen is also known by its make, model and serial, read from its EDID: `[screens."DEL U2719D CN0ABC"]` (make, model
and serial are separated by single spaces; a screen without a name or serial text uses its product code and number). The
text is logged when the screen is plugged: `zohara-session: screen HDMI-A-2 is "DEL U2719D CN0ABC"`. When a connector and
a make, model and serial both have a wish, the connector's wins. A screen with no EDID is known by its connector only.

A window on a screen that goes away is kept with its place on that screen, also when it is minimised or on another
desktop. When the screen comes back (under either name; when two plugged screens have the same make, model and serial,
under its connector only) the window goes back to that place, if the person has not moved it since the system put it on
another screen; a move, a snap or a resize counts. A window that is closed is forgotten. When a different screen is
plugged into a connector, what a screen program or Super+P asked of that connector is dropped.

Not tested: real monitors, and their EDID. A screen that is off stays off only as long as the rules say so and another is
there. A maximised window that returns to a screen smaller than the one it was moved to may be fitted to the other screen.

## Displays panel (Super+P)

Super+P opens a panel in the middle of the screen the pointer is on, in the look of the window switcher, with four rows:
This screen only, Mirror, Extend, Second screen only. Tab, Right, Down choose the next row and Shift+Tab, Left, Up the one before;
Return chooses; Mirror says "(no picture size in common)" when the screens share none;
Escape gives up; a second Super+P gives up too; a click on a row chooses it, and a click elsewhere gives up
and reaches no program. Nothing is shown while the screen is locked. With one screen only This screen only can be chosen:
the other rows say "(needs a second screen)" and Return on them does nothing.

- This screen only: the screen under the pointer when the panel opened stays lit, the others go dark.
- Mirror: the same picture on every screen, that of the screen under the pointer. It keeps its size if all the others have it
  too; if not, the largest size they all have is used.
- Extend: every screen lit, as arranged. After a mirror: as the settings file says, or each at its own best size.
- Second screen only: the first other screen, in the order of the arrangement, stays lit; the rest go dark. With two
  screens that is the other one.

A layout that turns a screen off or changes its size or picture shows "Keep these screens? going back in 15 s" on the screen that is lit, with Keep and
Go back. Go back is the highlighted answer. Keep (Return on it, or Left then Return) keeps the layout; Go back, Escape, no
answer in 15 seconds, a lock, or a screen plugged or unplugged while the question is up brings the screens back as they
were, with the windows that were on them. If the settings file or a screen program asks something new while the question is
up, the question closes and the new arrangement stays. Extend asks nothing unless it ends a mirror. A layout never leaves every screen dark.
A layout is not written to the settings file: it holds until the settings file's `[screens]` change or the session ends.
A layout kept here (Keep answered, or one that needed no question) is also remembered for the set of screens plugged; see
"Remembered layouts" below.

Not there: mirrors of different sizes (a mirror is only the same picture, not scaled). Not tested: real monitors (the VM
has two virtual screens at most).

### Remembered layouts

The layout of each set of screens is kept in `$XDG_STATE_HOME/zohara/screens.toml` (else `~/.local/state/zohara/screens.toml`).
A set is the screens plugged, each known by its make, model and serial, or by its connector where two are alike or it has
none. When that set is plugged again the layout kept for it is used, also in a later session, if it lights a screen. What
`[screens]` of the settings file says wins when that file changes afterwards. Only the newest 8 sets are kept, at most 16
screens each; a file that is damaged, too big (over 64 KiB) or has names that are too long or hold control characters is
ignored, never fatal. The file is written whole (a temporary file, then a rename). Nothing is written when nothing would be lit.
The file also keeps what `[screens]` said then, so a `[screens]` that has not changed since does not take the place of a
remembered layout at the start of a session.
Not tested: a set plugged in after the session starts (the VM has no hot plug).

### The laptop's own panel and the lid

With another screen lit (also one that mirrors the panel: it shows its own picture meanwhile), closing the lid turns the laptop's own panel off (an eDP, LVDS or DSI connector) and its windows move
to the other screens; opening the lid lights it again with the wish it had. With no other screen lit the lid does what it
did before (suspend, see Suspend). The lid is followed for as long as it is shut: a screen plugged in turns the panel
off then; the last other screen unplugged gives the panel back, and after 5 seconds without one the machine suspends
(when `suspend_on_lid_close` is on); a changed `[screens]` darkens the panel again. A layout chosen on the displays panel
(Super+P) under the shut lid stays when the lid is opened. Opening the lid, or closing it, takes back an unanswered "Keep
these screens?". Coming back to the console or from a sleep, `logind`'s `LidClosed` is asked, and the panel is lit when
the lid is open. VM test 95 passes (5/5, two screens, a pretended lid); plugging and unplugging under a shut lid are tested nowhere. The
panel is named for tests by `ZOHARA_TEST_PANEL` (for example `Virtual-1` in the virtual machine), read once when the session starts.

## Settings

`~/.config/zohara/compositor.toml` is read at the start and again within a second of being changed. Everything in it is
optional. A file with a mistake is reported in the log and on the screen, and the settings in use stay (see "Settings file notice").

```toml
[display]
scale = 1.25                   # 1 to 3 in steps of 0.25

[appearance]
wallpaper = "/home/me/Pictures/sea.jpg"   # PNG, JPEG or a Plasma wallpaper folder
wallpaper_fit = "fill"         # or "fit", "stretch", "center", "tile"
wallpaper_colour = "#102030"   # where the picture does not reach

[wallpapers."HDMI-A-1"]        # for one screen, by connector or "Make Model Serial"; what is left out is as above
picture = "/home/me/Pictures/hills.png"
fit = "fit"
colour = "#000000"

[keyboard]
layout = "us,pk"
variant = ""
options = "grp:alt_shift_toggle"
repeat_rate = 25
repeat_delay = 200
num_lock = true                # Num Lock when the session starts; left out: as it is
on_screen = "auto"             # the on-screen keyboard by itself: auto (a touch screen and a finger), always, or never
per_window = false             # each window keeps the layout it was left with (a panel or bar changes nothing); a new one starts with the first

[touchpad]                     # [mouse] takes natural_scroll, speed, acceleration, left_handed, scroll_speed, hide_after and hide_while_typing too; the rest are touchpad only
tap = true
disable_while_typing = true    # the touchpad ignores touches while keys are typed
off_with_mouse = false         # on: the touchpad is off while a mouse is plugged in (if the touchpad can do it)
secondary_click = "corner"  # a press in the bottom-right corner, or "two_fingers" (if the touchpad can do it); a two-finger tap always works
acceleration = "adaptive"      # or "flat"; left out: the device's own choice (mouse and touchpad)
left_handed = false             # the left button is the main one (mouse and touchpad)
scroll_speed = 1.0              # 0.1 to 10: the scroll amount programs get (mouse and touchpad)
natural_scroll = false
speed = 0.0                    # -1 to 1
# each of these left out is the device's own choice; all but middle_emulation are [touchpad] only
tap_drag = true                # tap, then slide: drags
drag_lock = "timeout"          # "off", "timeout" (a lifted finger may come back) or "sticky" (held until a tap)
tap_buttons = "left-right-middle"   # or "left-middle-right": what one, two and three finger taps press
scroll_method = "two-finger"   # or "edge" or "none"
disable_while_trackpointing = true
middle_emulation = false       # left and right pressed together are the middle button (also under [mouse])
three_finger_drag = false      # three fingers drag; libinput then gives no three-finger swipes: use four

[trackpoint]                   # a pointing stick (udev ID_INPUT_POINTINGSTICK); a value left out is the one under [mouse]
speed = 0.0                    # -1 to 1
acceleration = "flat"          # or "adaptive"
natural_scroll = false
middle_emulation = false

[touchscreen]                  # also `enabled` (the touch screen itself on or off)
show_touches = false           # a soft ring under each finger (not in captures, not while locked)
hold_right_click = []          # app_id patterns ("*": every program) where a finger held still is a right click

[power]
screen_off_after = 600        # seconds without input; 0 never

[programs]
terminal = "foot"

[window_rules]                 # how a program's new windows start, by its app_id (patterns allowed, see below); dialogs are left alone
"org.kde.dolphin" = "maximised"    # or "left", "right"

[windows]
shake = true                   # shaking a dragged title bar minimises the others; again brings them back
focus = "click"                # or "follows-mouse": the window under the pointer takes the keyboard after a rest
focus_delay = 150              # follows-mouse: milliseconds the pointer rests first
raise_delay = 300              # follows-mouse: milliseconds of rest before the window is raised; left out: never
show_size = true               # the size in points is shown while a window is resized
show_size_moving = false       # and while it is moved
placement = "cascade"          # or "center" for new windows (also written place)
remember = false               # true: a program's window opens where it was last closed (per app id)

[desktops]
count = 4                      # 1 to 16 desktops
names = ["Work", "Home"]       # in order; shown on the taskbar and in the notice on a change
dynamic = false                # true: empty desktops go when left, and one empty one is kept at the end

[corners]                      # outer corners of the screens: "none", "show-desktop", "start-menu", "quick-settings", "lock"
top_left = "show-desktop"
top_right = "quick-settings"
bottom_left = "none"
bottom_right = "none"

[shortcuts]                    # replaces the usual keys of that action only
terminal = "Super+T"
close = ["Alt+F4", "Super+Q"]
```

Actions: `pick-colour` (Super+Shift+C), `terminal`, `close`, `maximise`, `lower`, `minimise`, `fullscreen`, `next-window`, `next-program-window` (Alt+`), `screenshot`, `snap-left`, `snap-right`, `lock`, `window-menu`, `keep-above`, `keep-below`, `next-layout`, `volume-up`, `volume-down`, `volume-mute`, `mic-mute`, `brightness-up`, `brightness-down`, `quick-settings`, `notifications`, `clipboard`, `emoji`, `power-menu`, `last-desktop` (Super+BackSpace), `maximise-vertical` (Super+Alt+Up), `maximise-horizontal` (Super+Alt+Right), `snap-layouts` (Super+Z), `new-desktop` (Super+Ctrl+D), `close-desktop` (Super+Ctrl+F4), `sticky-switcher` (Ctrl+Alt+Tab), `shortcuts` (Super+/, Super+F1), `wallpaper` (no key of its own).
Hiding the pointer is a `[mouse]` setting only (`touchpad` refuses it): `hide_after = 30` hides it after that many seconds
without a movement (1 to 86400; 0, the default, never), `hide_while_typing = true` hides it while keys are pressed. It comes
back at the first movement, click or scroll; a touch does not bring it back. Hiding only changes the drawing: the pointer
keeps its place, its focus and what is under it. A changed setting shows it at once. Screenshots with the pointer leave it
out while it is hidden. Not tested: real mice; the VM test is `vm/tests/62-hide-pointer.py`.

Num Lock is set once, when the session starts, and its light follows it. A keymap change (a new layout) keeps Num Lock as it is; a change of `num_lock` in the file waits for the next start.
Ctrl+Alt+Backspace and the console keys cannot be changed. The pointer settings are read and refused in the VM (`vm/tests/60-pointer-settings.py`); what they do on a touchpad or with a wheel is not tested (the VM has no touchpad).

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
lid_close = "sleep"              # "sleep", "lock" or "nothing"
sleep_mode = "sleep"             # or "sleep-then-hibernate" (D125)
```

* Times are 0 or 10 to 86400 seconds. A wrong value keeps the settings in use, as for the whole file.
* "On battery": the machine's own battery is discharging and no charger is in (`/sys/class/power_supply`).
* Not suspended for idleness: while a visible program keeps the screen on, while `logind` has a `sleep` or `idle` block
  (`systemd-inhibit`), or while another console is in front. A refused suspend is asked again a minute later.
* Lid: asked only with no other screen lit (with one, a mirror too, the laptop is taken to be docked; its own panel goes
  dark, see Screens).
  `logind` has its own lid setting (`HandleLidSwitch` in `logind.conf`, usually `suspend`). With `lid_close` "lock" or
  "nothing" the compositor holds it off (a "block" inhibitor) while its console is in front.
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

## Zohara Extensions

Controls of an extension (buttons on the touch screen, say) may press keys. The program that runs them, `zohara-extensions`,
gets the virtual keyboard only when the compositor started it (`ClientState.extensions`, `session/extensions.rs`). Started any
other way (the autostart folder, Settings), it sends `extensions start` to the control socket and ends once the one the
compositor starts from the system's folders runs. That one gets nothing else that other programs do not have: no input
method, no pictures of the screen. Its keys follow the rules above: to the program in use, never the compositor's own
shortcuts, and none while the screen is locked. It is started at most four times a minute, and without the variables that can
load code into it.

It gets a mouse too, for a trackpad and click buttons on the touch screen: `wlr-virtual-pointer`
(`session/virtual_pointer.rs`), which no other program sees. It does what a real mouse does, also in a game that holds the
pointer. Behind the lock it does nothing, and it cannot press while the password dialog or the picker of a screen share is
open. A button still down is let go when the program goes or the screen locks. `motion_absolute` is ignored.

Tested with the real `zohara-extensions` in a nested session (its repository, `tests/on-desktop.sh zohara`). Not tested: a
real touch screen, the DRM session.

## On-screen keyboard (step 1)

The keyboard is five rows of keys along the bottom of the screen, above a bar that is there, in our shell
(`crates/shell-surface/src/osk.rs`). It is shown and hidden by Super+Ctrl+O, by the Keyboard tile in quick settings (off
the panel until it is shown on the Edit page), and by `zohara-shell --toggle keyboard`; showing it closes no panel. Two
pages of typing keys: letters (with the keys right of them, where German and Urdu have letters, and comma and full stop),
and numbers and signs. On both: Shift, Backspace, Esc, Tab, Ctrl, Alt, Super, the arrows, Space, Enter, a Layout key that
takes the next keyboard layout, the Shape key and Hide. Backspace and the arrows repeat while held, after half a second.

* **Keys reach only the program in use**, and never work the compositor's own shortcuts. They go through the virtual
  keyboard protocol on a connection of its own. The compositor gives that protocol only to the shell's keys connection
  (`ClientState.keys`, the shell's standard output, `--keys-on-stdout`) and to an input method it started; the keys are
  dropped while the screen is locked.
* **The compositor's own keymap.** The keyboard sends no keymap ("no keymap" in the protocol), so a key types what the same
  key of the real keyboard types, with the settings' layouts, variants, options and Caps Lock as they are.
* **Labels come from xkb.** The compositor writes the code and variant of the layout in use
  (`$XDG_RUNTIME_DIR/zohara-layout-code-$WAYLAND_DISPLAY`, e.g. `pk` or `us dvorak`) and the shell labels each key with its
  first or shifted symbol. With no code (the system's own default) it uses the system's default keymap.
* **The keyboard never takes the keyboard focus.** Its layer surface has no keyboard interactivity.
* **Sticky keys.** Shift holds for one key; a second tap locks it, a third lets it go. Ctrl, Alt and Super hold for one
  key; a second tap lets go. A modifier is pressed only together with the key it changes, so a program never has one held
  between two taps. Hiding the keyboard turns them off.
* **Room for windows.** A wide or split keyboard takes an exclusive zone of its height, so a maximised window stops above
  it. The window in use, when it is not maximised, snapped or full screen, moves up by the part under the keyboard and goes back
  when the keyboard goes or another window is used; one that the person moves meanwhile stays where they put it
  (`keyboard_room.rs`). Only a surface named `zohara-keyboard` from our shell counts.
* **Menus.** A finger on the keyboard does not close an open menu, so a text field in one can be typed into. A mouse click
  on the keyboard still closes the menu.
* **Locked.** It is not shown while the screen is locked, and it is hidden when the lock starts.
* Not there: AltGr (so the third symbols of a layout cannot be typed), a long press, more than one key repeating at a time
  (a second one held stops the first), and the lock screen's keyboard (that one is in `zohara-lock`). A full-screen window is not moved or made
  smaller: the keyboard lies over its bottom.
* Not tested: nothing has been run in the VM yet. `tests/116-screen-keyboard.py` checks show, hide, focus kept, typing
  with a finger, Shift, Backspace held, and the lock.

## On-screen keyboard (step 2)

The keyboard comes by itself when a text field has the focus and the last input was a finger, and goes when the field loses
the focus or a key is typed on a real keyboard. `[keyboard] on_screen`: `auto` (the default: only when a touch screen is
there), `always` (a finger is enough), `never` (only Super+Ctrl+O and quick settings show it). Super+Ctrl+O and the quick
settings tile work with all three.

* **What the compositor says.** It writes `$XDG_RUNTIME_DIR/zohara-text-input-<display>` (`text_field.rs`): the setting,
  whether a touch screen is plugged in, the last input (`finger`, `key` or `pointer`), and the text field in focus as a
  number and `normal` or `secret`. A field is what a program has enabled with `text-input-v3`; the compositor stands in as
  the input method (`set_compositor_input_method`) so that programs say so without one. A field whose window lost the
  keyboard is forgotten. A password or PIN purpose, or a hidden or sensitive content hint, is `secret`. Only the number goes out, never what is typed. The shell
  reads the file every 300 ms (`shell-model/src/osk_auto.rs`).
* **A key counts** when it reaches a program from a real keyboard: not a modifier alone, not a shortcut, not the on-screen
  keyboard's own.
* **Closed for a field.** A person who closes it (Hide, or Super+Ctrl+O while it shows) does not get it back while that
  field stays enabled; another field, or leaving and coming back, starts again. A key that takes it away does not count as
  closing it.
* **Secret fields.** The keys show no press, so no screenshot or recording of the screen has one, and nothing about the
  keys is logged (the debug line of where a finger lands is left out too). The keys themselves can be seen, as any
  keyboard can. A program that changes a field to a password while it is in focus, without enabling it again, is not
  noticed: Smithay does not pass that on.
* **The lock screen** has a keyboard of its own, in `zohara-lock` (see Lock screen, step 2). The shell's keyboard stays
  off there, and the compositor still passes no virtual keys and no text field while locked.
* **Shapes.** The Shape key goes round wide (the whole width), floating (a small one at the bottom-right corner, two fifths
  of the screen between 480 and 640 pixels, which lies over the windows and takes no room) and split (two halves with a gap
  in the middle, for the thumbs). The choice is kept in `$XDG_STATE_HOME/zohara/keyboard-shape.txt`
  (`shell-services/src/osk_shape.rs`). The floating keyboard is dragged by the handle along its top, with a finger or the
  pointer; its place (from the right and bottom edges, kept on the screen) is in `keyboard-place.txt` beside the shape.
* **AltGr.** Where the layout's right Alt is AltGr (`ISO_Level3_Shift`, as in German or French) the row of modifiers has an
  AltGr key, for one key at a time; the labels show the third level while it is held. US English has none.
* Not tested: nothing run in the VM. `tests/117-screen-keyboard-auto.py` checks the finger in the field, the press picture,
  a real key taking it away, a tap bringing it back, the closed field, and a password field. Not checked by it: `never` and
  `always`, and the shapes.

## On-screen keyboard themes

The keyboard can wear a theme: colours for a dark and for a light desktop, the corners, gap and edge of the keys, the kind of letter, a pattern behind the
keys, and what a pressed key does besides changing its colour. Themes come as Zohara Extensions (packages `zohara-extension-keyboard-...`), and are chosen in
Settings > Apps > Extensions > Keyboard theme. Without one the keyboard looks as before.

* **Only data.** A theme is a JSON file of numbers, `#rrggbb` colours and fixed words (`shell-model/src/keyboard_theme.rs`). The shell makes the CSS from it
  (`shell-model/src/osk_theme.rs`); no text of the theme's author gets into the CSS, and nothing of a theme runs. Letters need a contrast of 4.5 to 1 on
  every kind of key, in dark and in light.
* **There is always a keyboard.** A theme that is missing, damaged, too long or refused, a missing or damaged `extensions.json`, and the main switch of
  Extensions being off all give the normal look. The reason goes to the shell's log.
* **Read by the shell itself**, from `~/.config/zohara/extensions.json` and `/usr/share/zohara/extensions/<id>/` (`shell-services/src/osk_theme.rs`): when
  the keyboard is shown, and while it shows, when the choice was written again. The program that runs extensions has no part in it.
* **The same size.** The keyboard takes 300 pixels with every theme, so nothing changes for the windows above it.
* **Password fields** show no press with a theme either: it is the keyboard that leaves the press out, not the look.
* **Not the lock screen.** Its keyboard is in `zohara-lock` and has no themes.
* `keyboard_theme.rs` is the same file in the repository `zohara-extensions`, whose workflow "Keyboard themes" shows every theme on this keyboard, types on
  it and takes pictures, in a window without a screen.
* A changed look (dark to light) makes the bars anew, and the keyboard went under them when it was showing. It is put up again after them now.
* Not tested: a real touch screen, and a finger (the test uses the mouse).

## Lock screen, settings and step 1

Settings of `zohara-lock` in `compositor.toml`:

```
[lock]
message = ""              # a line of your own; only its first 120 characters are shown, as one line
media = "controls"        # a playing program's buttons: "controls", "full" (with title and artist) or "off"
notifications = "count"   # "count" (how many came in while locked), "programs" (their names with counts) or "off"
power = true              # the power button; false takes it off the screen
```

The compositor writes them, with whether animations are on and which wallpaper is chosen, to
`$XDG_RUNTIME_DIR/zohara-lock-settings-<display>` (`session/lock_settings.rs`, read by both sides), so a lock program
started by anyone (Super+L, before a sleep, the shell's Lock entry) reads the same. It is read as the lock starts: a
change shows at the next lock. A lock program that the compositor starts gets no `WAYLAND_DISPLAY`; the display's name
for these files is in `ZOHARA_LOCK_DISPLAY`.

* **Wallpaper.** The desktop's (`[appearance] wallpaper`, else `ZOHARA_WALLPAPER`; a Plasma folder too), made small,
  blurred and darkened to 45 per cent. It is read with the desktop's own limits (`session/picture.rs`) in a thread after
  the screen was asked to lock; until then, and for a missing, huge or broken picture, the plain background.
* **Corner** (top right): "Network: connected" or "not connected" (a real device with a link in `/sys/class/net`; no name
  of a network is read) and the battery with "charging", read every 5 seconds in a thread. The keyboard layout's name is
  there too; with more than one layout it is a button, and a click or a tap takes the next one. Super+Space (or your
  `next-layout` key) works on the lock screen as well. It asks the compositor through `zohara-control-<display>`.
* **Caps Lock** is named under the field. **A wrong password** shakes the field for under half a second, not when
  animations are off.
* **Your line** is above the clock; on a short screen, or with the keyboard open, in the top-left corner.
* **Media** (MPRIS): Previous, Play or Pause, Next at the bottom, only while a program plays or pauses. A thread of its
  own asks the session bus with a limit of half a second a call; presses that a hung player does not take are dropped.
  `full` adds title and artist (not while the keyboard is open, or where there is no room). Any program of yours can offer
  itself as a player, and anyone at the locked screen can press the buttons: `off` takes them away.
* Not there: right-to-left text is not shaped or turned round (your line and titles in Urdu or Arabic read wrong), and
  nothing shows the battery or network with a picture. VM test `119-lock-extras.py` passes; the
  shake and the real MPRIS players are not covered by it.

## Lock screen, step 2

Three more things, all on the lock screen only.

* **Notifications.** The shell counts the notifications of programs that come in while the screen is locked (a new one,
  not an update of one) and writes the count, or the names with their counts, to `$XDG_RUNTIME_DIR/zohara-lock-notes-<display>`
  (mode 0600, put in place whole). The file holds no text of any notification. A name is cleaned of control characters
  and cut at 40 characters; at most 8 names are kept. The compositor writes the mode to `zohara-lock-notifications-<display>`
  each round it changes, and the shell reads it at each count. The shell clears the count at the unlock (not at the lock,
  so that a notification that comes in the lock's first second is kept). `zohara-lock` reads the file each second and shows
  a line under the status: "3 notifications while locked", or "3 while locked: Mail 2, Chat 1". Notifications that replace
  one of their own (a progress bar) are not counted. Shell-made notifications (the screenshot card) are not counted.
* **Keyboard.** A button in the bottom-left corner (Keyboard) shows and hides it. A finger on the password field shows it
  too; a mouse click on the field does not. Keys: the letters page, the numbers and signs page (ABC and 123), Shift (one
  key, a second tap locks it, a third lets it go), Backspace, Space, Enter and Hide. Letters are those of the layout in
  use (the compositor's keymap, read by the lock program), shifted by Shift and Caps Lock; a dead key types its own sign. No key shows a press, and nothing about the keys is
  logged. The keys go straight into the password entry: Enter checks the password as the real Enter does. Escape,
  Tab, the arrows, Ctrl, Alt, Super, the layout and the shape keys are not on it. Backspace does not repeat when held.
* **Power.** A Power button in the bottom-right corner opens Sleep, Restart and Shut down. Sleep goes at once; Restart
  and Shut down ask again (Cancel leaves them; the confirming button is well away from where the choice was). They run `systemctl suspend`, `reboot` and `poweroff`, the commands
  fixed in `compositor/lock/src/power.rs`; nothing else starts from the lock screen. With `[lock] power = false` the
  button is not drawn.
* **One layout** (`layout.rs`): the picture and a touch use the same places. With the keyboard open the block of clock and
  field moves up above it. Touches and mouse presses are in points and are multiplied by the screen's buffer scale.
* **Sticky keys and the magnifier** (D92) work on the lock screen by reading the code: the accessibility filters run before
  the keys reach the lock program (`input.rs`), and the magnifier's shortcuts are allowed while locked. Not checked in a VM
  by test 120. **Mouse keys** are the exception to be aware of: they are on the lock screen too (by design, so the pointer
  can reach the keys), so with `[accessibility] mouse_keys` on, the number pad moves the pointer there and does not type
  the password. Type it on the row of digits, or turn mouse keys off.
* **AltGr** is there (for one key) where the layout in use has a third level; the key `<` is on the page of signs.
* **Not there:** keys for Esc, Tab, the arrows and the other modifiers, Backspace repeating when held, a keyboard that
  can be dragged. Unit tests: `compositor/lock` (layout, keys, power, notes, draw), `shell-model`
  (`lock_notes`), `notifications`, `shell-services`. VM test 120 (`compositor/vm/tests/120-lock-keyboard.py`) passes;
  it does not run Sleep, Restart or Shut down.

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
`ZOHARA_LOCK` names (one program with arguments; it cannot be set in the settings file). The screen also locks
by itself after the screens went off by idle time (see "Dimming, idle lock and software light") and before a sleep (see
Suspend).

## zohara-lock

Our own lock screen (`compositor/lock`): time, date, name and the password field on every screen. The password is
checked by the system's login service (PAM, `/etc/pam.d/zohara-lock`, which uses `system-auth`, so too many wrong tries
lock the account for a while as anywhere else). Without that file it refuses to lock rather than lock for ever.
Escape or Ctrl+U empties the field. Its memory is closed to other programs and it leaves no core dump. Not there: a
fingerprint reader, your lock screen picture from Plasma. The extras are in step 1 and step 2 below.

## One text size (D82)

`[appearance] text_scale` (0.8 to 2, 1 when absent) sets the size of all text. The compositor's own text follows it at once,
with no restart: window titles (`titlebar.text` times the factor, and the bar grows to keep the text whole: at least 1.6 times
the text), the window menu, the switcher and the displays panel (they use the menu's sizes, the width and the rows grow too),
and the overview (the title band, the strip of desktops, its names and the widest desktop grow; the overview is laid out
again while it is open). Code: `compositor/src/session/text_size.rs` (the choice and its file, the factor in use),
`frame.rs` (`Metrics::at_text`, `Frames::set_text_size`), `frame/menu.rs` (`MenuMetrics::at_text`), `frame/overview.rs`
(`Band`, the overview's sizes at a factor). Unit tests cover the sizes at 1 and 2, the choice file and the band.

The compositor writes `$XDG_RUNTIME_DIR/zohara-text-size-$WAYLAND_DISPLAY` each round: the factor (two decimals), then `set`
(a person chose it, in the settings or the slider) or `default`. The shell reads it once a second
(`shell-parts/src/text_size.rs`) and, when a person chose a size, sets the GNOME key `org.gnome.desktop.interface
text-scaling-factor` through GIO. The schema is looked up first and the key is left alone where the schema is not installed.
When the choice goes the key is put back to 1, but only if the shell set it (noted in
`$XDG_STATE_HOME/zohara/text-size.shell`, so also after a new start). The shell's own CSS gives its font sizes in points,
which GTK scales (it does not scale px sizes), and its bars grow thicker above 1. GTK 4 reads that key; Qt programs follow KDE's own font settings and X11 programs follow XSETTINGS, so neither follows this.
Not tested: the shell's own text at 2 on a real screen, the look of the bar, the panels, the title
bar and the overview at 2, the slider's clicks. VM test 105 is written (`compositor/vm/tests/105-text-size.py`) and passes.

## Taskbar: this desktop only, and the attention sign (D120)

- `[windows] taskbar_this_desktop = true` (default off): the taskbar lists the windows of the desktop shown and those on
  all desktops. The compositor writes the others (minimised ones too, at most 64) to `zohara-elsewhere-DISPLAY` in the
  runtime directory, one `app id<TAB>title` line each, and the file is empty while the setting is off (`control.rs`,
  `sync_elsewhere_file`). The shell takes out one button for each line (`shell_model::marks::drop_elsewhere`); only the
  drawing is filtered. Titles go to no log.
- Two windows with the same program and title on different desktops: the button of the window in use is never the one
  hidden, but of two not in use the wrong one may be. A pinned program running only on another desktop shows as not
  running. Super+Alt+1 to 9 still counts the programs of every desktop.
- A window that asked for attention and was not gone to has an orange dot in the window switcher: at the right of its
  title in the thumbnails, at the right end of its row in the list.

## Window switcher

Alt+Tab or Super+Tab, with the key held, opens a panel in the middle of the screen under the pointer. It lists the windows
of this desktop, minimised ones included, most recently used first, each with its title, and marks the chosen one. Tab
or Right goes to the next, Shift+Tab or Left to the one before (Up and Down too in the list), Escape gives up and changes nothing, and
letting the held key go switches to the chosen window (a minimised one comes back). A click on a row chooses it; a click
elsewhere gives up, and that click reaches no program. The panel shows only when the key is still held after 150 ms, so a
quick tap switches without it. With one window on the desktop nothing is shown and the plain switch happens. A window that
closes while the panel is open leaves the list; locking the screen closes it. While it is open no program gets the keys
(except modifiers and the console keys) or the pointer. A tap chooses as a click does. By default the panel is a grid of live thumbnails
(see "Window switcher thumbnails"); what follows about rows is `switcher = "list"`. Its rows use the window menu's row height, text and corner size.
Delete closes the chosen window and takes it out of the panel (the panel closes when none is left; before the panel
shows, Delete does nothing). Snap assist does not
close windows: Delete there goes to the program as before.

Alt+` opens the same panel with only the windows of the program in use: those with the focused window's `app_id`, or,
for a window without one, of the same client. Pressing ` again steps on.

### Snap assist

After a window is snapped to a half (Super+Left or Super+Right, or dropped at a side edge), the other half of the screen
is offered: a panel in the middle of the free half lists the other shown windows of this screen, most recently used
first. Return or a click on a row snaps the chosen window into that half; Tab and the arrows choose; Escape or a click
elsewhere gives up (the click or tap reaches the program under it). It also goes when the keyboard moves to something else
(a launcher, a program coming forward) or the screens change, and a window rule's `left` or `right` offers nothing. Any other key or shortcut closes it and goes on as it
would without the panel. A new window, locking and a change of desktop close it. It is not offered when the other half
holds a snapped window, or a maximised or full-screen window covers the screen, when no other window is shown on that
screen, while the lock is on, or while a window is dragged. Minimised windows are not in the list. Quarters offer nothing.
Setting: `[appearance] snap_assist`, on unless it is `false`.

## Clipboard history

Super+V opens a card by the taskbar's corner, like quick settings, with the last copies, newest first, at most 25. Text
over 256 KiB and pictures (PNG) over 8 MiB or 40 million
pixels are not kept. Up and Down move along the list, Enter or a click puts the copy
on the clipboard again and closes the card, Delete or the row's button removes one, "Clear all" empties the list, and
Escape or a click outside closes it. Copying the same text again moves it to the top.

* Kept in the shell's memory only: nothing is written to disk or to a log.
* A copy whose offer carries a password manager's mark (`x-kde-passwordManagerHint`, `org.nspasteboard.ConcealedType`,
  `TransientType`, `AutoGeneratedType`) is never read or kept.
* The shell reads copies with the data control protocol on its own thread. The compositor offers that protocol to every
  program that is not an X program (`x11::may_use`); the shell is not one, so it needs no change to that filter.
  Each read has two seconds and the size cap, and at most two reads run at once. A copy that is late, too big or not
  text is dropped. A picture is put back with the bytes it was copied as.
* Locked screen: the compositor does not send the key while locked (`works_locked` is false), and it sends
  `zohara-shell --toggle close-pickers` when the lock starts, which closes the card. The shell does not know the lock
  state itself, so a copy made while locked would still be kept.

## Emoji picker

Super+period opens a card in the middle of the screen: a search field and a grid of emoji. Typing narrows the grid by
English words in the name (every word must match; "thumbs up" finds the thumbs up). Enter chooses the first emoji shown,
a click chooses that one. The chosen emoji goes to the clipboard, the card closes and an OSD says "Copied". Escape or a
click outside closes it. With no search, the emoji used in this session come first, newest first (at most 16), then the
rest in table order. The table is built in (`shell-model/src/emoji.rs`, about 150 emoji with English names); GTK's own
emoji chooser is not used because it keeps its recent list on disk. Nothing of the picker is written anywhere.

## Screen sharing

A call, a recorder or OBS asks to show the screen; a picker comes up, and the program gets what is chosen: a whole screen,
**a part of one**, or one window (with small pictures of the windows). Nothing is chosen beforehand, Share works a moment
after the picker shows, and Escape, Cancel, a click beside it or two minutes without an answer is a no. It asks every time.

* **A part of the screen:** the picker closes and the screenshot chooser comes with "Share this area" and "Cancel". Drag,
  adjust with the handles or arrow keys, press Enter. An orange frame just outside the part stays on the screen while it
  is shared (it is not in the picture). A drawing over two screens is cut to the screen it is mostly on.
* **The sign:** while anything is shared the taskbar says what ("Sharing screen", "Sharing part of screen", "Sharing a
  window"), which program receives it (from PipeWire), and has **Stop**. Over a full-screen window, with another program's
  surface over the taskbar, or with no bar that always shows, the same sign stands at the top of the screen, over every
  other program's surface; it is not in the shared picture. It is put before the tray
  or the status button by itself; a preset may place it (`screen-share` part).
* **Stop** ends every share at once: the program gets one black picture and nothing after it, and the sharing program is
  ended and started afresh. The program that was receiving is **not told** the share ended (the portal program cannot):
  press its own stop button too.
* **Notifications** stay quiet while a screen or a part of one is shared: only critical ones pop up, programs with priority
  do not. Do not disturb switches itself on, and can be switched off by hand. `[notifications] quiet_sharing = false` in the
  desktop settings turns this off. Sharing one window keeps nothing quiet.
* **Path:** program, `xdg-desktop-portal` (D-Bus), `xdg-desktop-portal-wlr`, compositor (`ext-image-copy-capture`), and the
  pictures go to the program through PipeWire. The compositor starts `xdg-desktop-portal-wlr` itself (`--sharing`, given by
  `zohara-session-start` when the compositor starts the shell), on a connection of its own, with the settings in
  `/usr/share/zohara/share-portal.conf`; the person's own settings file for it is not read. It is started again if it
  stops.
* **Who decides:** that program runs `zohara-session --choose-share`, which asks the compositor (`share-pick` on the control
  socket, taken only from a chooser the portal program started); the shell shows the picker and answers (`share-answer`).
  The answer is taken from the shell the compositor started alone, only for what was offered, and is good for one share
  of the request it was asked in, within ten seconds. Only that shell may stop a share (`share-stop`). A program that asked
  for windows only is offered no screen. A program that brings back the portal's "remember" token, or that talks to
  `xdg-desktop-portal-wlr` directly and names a screen itself, gets the picker all the same and a black stream until the
  yes. While the picker is up, no other program's surface lies over it.
* **Whose request:** `xdg-desktop-portal-wlr` does not say which request a capture is for, and any program may call it.
  So it is on the session bus through a relay in the compositor (`portal_relay.rs`): `SelectSources` and `Start` go to it
  one at a time, the choice belongs to the `SelectSources` in hand and is taken only by the `Start` of the same session
  from the same sender, and only the program that made a session may choose, start or close it. The programs it runs
  (the chooser among them) come from `/usr/bin`, never from the person's PATH.
* **What this does not stop:** every program of the person may read a running share's stream from PipeWire by itself
  (as on other desktops), and may call the portal and get the picker at a moment of its choosing; the picker does not
  say who asks. The sign names who receives (by the name the program gives PipeWire).
* **What is sent:** at most 30 pictures a second, when something changed, and twice a second when nothing did. A share
  waits while the screen is dark or another console is in front. **Behind the lock it is plain black** (not the lock screen:
  a password shown with the eye would be in it). A window is shared alone, also when covered, minimised or on another
  desktop. A share keeps the size it started with: a larger window is shown smaller, a smaller one in the middle with black
  round it (share again for full sharpness). When the window closes or the screen goes, one black picture and no more.
* Windows with `hide_from_capture` are not offered and are dark on a shared screen; the picker, the screenshot card, the
  password dialog and the full-screen sharing sign are left out of it.
* `zohara-session.target` is up while the session runs: the portal service (1.21 and later) starts only in a graphical
  session, file dialogs of the portals included.
* **Faults of `xdg-desktop-portal-wlr` 0.8.4 that shape the code** (`share.rs`, `sharer_capture.rs`, gotcha.md): it asks for
  a new picture before the last is answered (the compositor speaks the capture protocol to it itself and forgets the older
  request); it crashes when told a share ended, and now and then when a program closes its own share (other shares end with
  it); it cannot change a stream's size safely.
* **Chromium asks twice** for a window or a screen: once for its own preview and once after its "Share" button. Both are
  answered in our picker.
* Code: `compositor/src/session/share.rs`, `share_draw.rs`, `sharer_capture.rs`, `region.rs`; `shell-model/src/share.rs`,
  `shell-surface/src/share.rs` (picker), `share_sign.rs`, `shell-parts/src/sharing.rs` (the sign).
* Tests: unit tests in those files and `portal_relay.rs`; VM tests 180 to 187, 194 (whose share it is) and 195 (the signs
  cannot be hidden or forged) (`compositor/vm/sharing.py`). They need `xdg-desktop-portal-wlr`,
  `gst-plugin-pipewire`, `gst-python` and `chromium` in the VM.
* Not there (recording to a file is its own thing, see the next section): pictures without a copy
  through memory (dma-buf), several things in one share, the pointer as a picture of its own, remote control, sound.
  Not tried: a real call service, OBS, Firefox, a graphics card, two screens, a turned or scaled screen, real hardware.

## Screen recording and instant replay

```toml
[recording]
folder = "~/Videos/Screen recordings" # as for screenshots ($XDG_VIDEOS_DIR may be used); left out: that one
fps = 30                  # 30 or 60
computer_sound = true     # what the computer plays
microphone = false        # off unless chosen; the sign says when it is on
pointer = true
clicks = false            # a ring where each click or touch was
countdown = 3             # 0 to 10 seconds
encoder = "auto"          # "auto": the graphics card when a trial says it can; "software": the processor
card = true               # the card after a recording
replay = false            # instant replay
replay_seconds = 30       # 10 to 120
min_free_mb = 500         # 100 to 100000: with less free, a recording does not start, and a running one stops
```

* **Starting:** Super+Shift+R, or quick settings' camera button and Record, opens the screenshot chooser in **Video**:
  Area, Window, Screen; Sound, Mic, Pointer, Clicks, 30 or 60 fps (each a switch); Cancel; and **Record**. Draw an area
  and press Record or Enter, click a window, or click a screen. Super+Alt+R records the screen under the pointer at once
  with the last choices. The toolbar's choices stay until the session ends, or `[recording]` is changed in the file.
  A large count shows where the recording will be (not in the file); Escape gives it up.
* **While it runs:** the taskbar shows a red sign with the time, a microphone picture when it is on, and **Stop**. The
  same key stops it too. Over a full-screen window, or with no bar that always shows, the sign stands at the top of the
  screen and is not in the recording; also when another program's surface lies over the taskbar. The screens do not go dark
  and nothing suspends by idle time.
* **Afterwards:** a card with the first picture, **Open**, **Show in folder** and **Delete** (to the trash), and the same
  in the notification list. Do not disturb and a full-screen window keep the card away (not the list entry).
* **The file:** `Videos/Screen recordings/Screen recording YYYY-MM-DD HH-MM-SS.mp4`, H.264 (yuv420p, even sides) and AAC.
  It is written as a fragmented MP4, which plays also when it is cut off (a crash, a full disk, the power); at a proper
  end it is rewritten with its index at the front when there is room. An area's odd side loses one row; a window's gains
  a black one. A recording keeps the size it began with: a window that grows is shown smaller.
* **What is never in it:** windows with `hide_from_capture` (dark, and they cannot be chosen), the password dialog, the
  screenshot and recording cards, the sharing picker, the sign over a full screen, the count, and the lock screen.
* **What ends it**, each with a file that plays: Stop or the key, the lock (so also before a sleep), another console in
  front, the recorded window closing or being hidden from captures, the recorded screen going or changing its size or
  scale, the disk filling, the recorder or ffmpeg dying, and the end of the session.
* **Instant replay** (off unless chosen: `replay`, or quick settings): the last `replay_seconds` of the screen the pointer
  was on are always kept, in pieces of a second in memory (`$XDG_RUNTIME_DIR`), with a sign on the taskbar (**Save**,
  **Off**). Super+Alt+G or Save makes a file `Replay YYYY-MM-DD HH-MM-SS.mp4` (it takes about two seconds, and may be a
  second longer than set). The lock and another console throw the pieces away; it starts again, empty, afterwards. A
  recording can run beside it. If it fails (no ffmpeg, its memory folder full), it says why once and stays off until it
  is switched on again or `[recording]` changes. It records what `[recording]` says, not what the last toolbar chose (a
  microphone switched on for one recording stays off in it). Note that the settings file, which every program of the
  person can write, can switch it on, and that the pieces in the runtime folder can be read by them; its sign shows it.
* **Who decides:** only the person. The keys, the chooser, and the shell the compositor started (`record-pick`,
  `record-stop`, `replay-save`, `replay on|off` on the control socket, taken from that shell's process alone). No program
  can ask for a recording; the shell takes the word of a finished one from the compositor alone. What is shared and
  recorded reaches the compositor's shell on a private line (a socket pair, `shell_proc.rs`), which no other program can
  write to; its requests go back on the same line. When the shell cannot be kept running, every share and recording ends
  and none starts.
* **How it is made:** the compositor draws the pictures as for a screen share and gives them over a pipe to
  `zohara-record` (`compositor/record`), which feeds them at a steady rate to **ffmpeg**, a program of its own with its
  arguments one by one (no shell). `zohara-record` is taken from `/usr/bin` (or `/usr/local/bin`), ffmpeg and pactl from
  `/usr/bin`: never from the PATH. The graphics card encodes (VA-API, then NVENC) only when a trial of a few pictures
  works; else libx264, on half the processor's threads at a lower priority, and a picture over 1920x1200 is made smaller
  (60 a second only for a small picture or eight threads). A picture the encoder cannot take is dropped: the desktop never
  waits. Sounds come from PipeWire's PulseAudio side (`@DEFAULT_MONITOR@`, `@DEFAULT_SOURCE@`; with no microphone, the
  usual source is a speaker's monitor and is not used).
* **Needs:** `ffmpeg` and `pipewire-pulse` (in the package's dependencies); for the graphics card, its VA driver.
* Code: `compositor/record/`, `compositor/src/session/record.rs`, `share_draw.rs`, `region.rs`, `render/count.rs`;
  `shell-model/src/record.rs`, `shell-parts/src/recording.rs` (the sign, a `recording` part of the bar),
  `shell-surface/src/shot_card.rs`, `share_sign.rs`, `quick.rs`.
* Tests: unit tests in those files; VM tests 188 to 193 and 196 (`compositor/vm/recording.py`): they check the files with ffprobe
  and by decoding pictures and sound.
* Not tried: a graphics card's encoder (VA-API, NVENC), real hardware, a real microphone, two screens or a turned one, a
  screen being unplugged, a long recording, how far picture and sound are apart, the Settings app (there is no page: the
  file only).

## For programs and bars

* Copy and paste, middle-click paste, drag and drop and clipboard tools work.
* Programs set the pointer shape; the theme comes from `XCURSOR_THEME` (the login script takes it from Plasma's setting).
* Games can lock or confine the pointer; this ends when the keyboard moves to another program.
* The programs the desktop gives the screen, the keyboard or the lock to (grim, the screenshot script's tools, the
  portal program, the recorder and ffmpeg, the lock program, the shell) are run from the system's folders, never found
  through the PATH, which often starts with a folder any program of the person can write to. The same holds for a bare
  name in `ZOHARA_SCREENSHOT`, `ZOHARA_LOCK`, `ZOHARA_INPUT_METHOD` and `ZOHARA_SCREEN_PROGRAM`.
* Only the screenshot command (the keys above and the shell's delayed picture) may read the screen, and a program the person shares it with (see "Screen sharing"). `ZOHARA_ALLOW_CAPTURE=1` opens it to every program. The shell alone may read a window's picture for its taskbar thumbnails (see "Taskbar thumbnails").
* Bars get the list of windows (`wlr-foreign-toplevel-management`, `ext-foreign-toplevel-list`). As on other
  compositors with these protocols, every program may use them and the clipboard tools' protocols.
* Small protocols (Smithay's own modules): `xdg-foreign` v2 (a portal dialog is placed over its parent),
  `single-pixel-buffer`, `pointer-gestures` (pinches, holds and the swipes that are not the compositor's go to the
  pointer's program; see "Gestures"), `content-type` and `alpha-modifier` (the alpha is applied by Smithay's renderer), and
  `xdg-dialog` (the modal hint is accepted and recorded, but the parent does not yet stop taking the keyboard).
* `keyboard-shortcuts-inhibit`: a program may switch the shortcuts off, but only while it has the keyboard, only if
  `x11::may_use` allows it, and never on the lock screen. Ctrl+Alt (quit and console keys) and the lock shortcut
  (Super+L, or whatever `lock` is) still work, and Super alone does not open the start menu. While one of the
  compositor's own panels takes keys (window menu, switcher, keyboard move, area choice) the program does not get them.
  Super+Escape always gives the shortcuts back (`shortcuts: back` in the log), and they stay until the keyboard goes to
  another program; asking again does not help.

## Not there yet

Battery handling beyond the idle suspend time, and any test on real hardware.

**Turned screens:** test 81 (`vm/tests/81-screen-turn.py`) passes (13/13, two screens). Not checked on a real panel. A
touch screen's points are taken onto one screen, through its turn: the screen the device names (udev `WL_OUTPUT`), else the
one of its physical size, else the built-in panel (`screens::touch_screen`); not tried on real hardware. When none of
these tells, it covers the whole desktop, turned only when every screen is turned alike. Tablets have no input in this
compositor, so nothing needs converting there. A screenshot is the panel's picture with the screen's
turn reported to the client; which way a client rotates it is not checked (grim-style tools should; not seen).

**Screen layout confirmation (not built):** a new screen layout is not undone after 15 seconds. The screen programs'
path (`wlr-output-management`, `configure_screens` from `output_management.rs`) has no confirm request: `apply` and `test`
only, so there is nothing to wait for. Zohara's own path is the settings file (`[screens]`, applied by `settings_screens`),
which has no confirmation either. To build it, the compositor needs: a remembered previous set of rules, a timer of 15
seconds that restores them, a confirm message (for example a control socket command from the Settings app or the shell),
and a countdown dialog in the shell that sends it. The shell and the Settings app are outside the compositor work.

The Super key alone is not a setting: it cannot be moved to another key.

**Known limit:** an old X program such as `xterm` offers copied text only under X11 type names (`UTF8_STRING`), which `xwayland-satellite` passes on as they are, so GTK programs on Wayland cannot paste it. Programs that also offer `text/plain` paste normally (`tests/40`).

**Known limit:** the input method is started on its own connection without `DISPLAY`, so it does not serve X11 programs.

## Task list: grouped windows

When the bar has no room for a button for each window, the windows of one program share one button with a count (the
icon and the number). A click opens a small list of those windows: each title button activates its window, and the close
button closes it (`WindowAction::Close`). When the windows fit again, each has its own button. The rule is pure
(`shell-parts/src/task_plan.rs`, tested). The room is the bar's length less the other parts and the gaps between them
(`room_beside`), and is looked at again when the bar or another part changes size. `group = false` in the preset's
`tasks` part turns grouping off. A program with one window is never grouped; windows whose program is unknown are never
grouped. When even the grouped buttons do not fit, the list scrolls. The shell logs `tasks:groups:N` when the number of
grouped buttons changes. The list is tested in real GTK, without a compositor, by
`shell-parts/tests/task_groups_gtk.rs` (in the container: `GDK_BACKEND=x11 xvfb-run cargo test -p shell-parts -- --ignored`).
VM test 72 (`compositor/vm/tests/72-task-groups.py`) passes. Not tested: the list on a real
layer-shell bar (also an auto-hiding one) and how the group button looks.

## Start menu: All apps

The start menu's "All Apps" heading has an "A to Z" button. It opens every program in one list, sorted by name, with a
heading for each letter ("#" first for names that do not start with a letter). A row of letter buttons above the list
jumps to a heading. "← Back" is the first button of the view and returns to the start menu; the keyboard is on it when
the view opens. The shell logs `all-apps:open` and `all-apps:closed`. The FIFO command for the test runner is `all-apps`.
The look and the preset's sizes are the same as the rest of the menu. The keyboard way to reach "A to Z" (Tab to it and
Enter) is not tested. The shell's control pipe takes `all-apps` too. VM test 73
(`compositor/vm/tests/73-all-apps.py`) passes; its button positions were measured in GTK under
Xvfb, not in the VM.

## Start menu: pins and Recommended

* **Pins** are kept in `~/.local/state/zohara/start-pins.txt`, one program id on a line in the order they were pinned,
  which is also the order on the menu. They outlast the shell and a change of preset. A program that is not installed keeps
  its line. A file that cannot be read is left alone. Code: `crates/shell-services/src/start_pins.rs` (tested).
* **Recommended** is one row (as many programs as the menu has columns, 4 usually): the programs started from the menu
  most and lately, then those added to the computer last, without the ones pinned above. It reads the record that also
  orders the search (`app-use.tsv`, see "Start menu search"): a program's count, halved for every week since it was last
  started (`app_use::ranked`, tested). With `rank_by_use = false` nothing is recorded and only the newly added stand
  there; "Forget what I use" empties it the same way. Starts from the taskbar, a key, a terminal or the Run box are not
  recorded. `recommended = false` in the preset takes the row away. Recent documents are not shown.
* VM tests 156 (pins) and 159 (Recommended) pass.

## Notification sounds

A notification plays a short sound from the freedesktop sound theme. The sound is the `sound-file` hint when it names a
regular local file of at most 5 MiB (an absolute path; after following links, not under gvfs or `/run/user`), else the
`sound-name` hint when it is a plain name, else `message-new-instant` (`dialog-warning` for a critical one).
`suppress-sound` is silent, and so is a new value of a progress bar already shown (a replacement with a `value` hint).
Do not disturb (the Quiet tile) is silent. At most one sound a second; the rest are dropped, not queued. The program is
`canberra-gtk-play` (`--id` for a name, `--file` for a file); without it, `pw-play` or `paplay` play a file, and a name is
looked up in `/usr/share/sounds/freedesktop/stereo`. With none installed nothing plays. The file is looked at and the
program run on a thread of their own.

The switch is the preset's `[sounds]` table: `notifications = false` turns the sounds off (default on). A preset applied
while the shell runs changes it at once. Code: the sound rules in `crates/notifications/src/sound.rs` (tested), the player
in `bins/zohara-shell/src/sound_player.rs`. VM test 74 (`compositor/vm/tests/74-notification-sounds.py`) is written but
passes; it installs a stand-in `canberra-gtk-play` in `/usr/local/bin` for its run and removes it. Not tested: a
real sound, pw-play and paplay.

## Notification text, times and snooze

* **Markup:** `<b>`, `<i>` and `<a href="...">` are read (the shell says `body-markup` and `body-hyperlinks`). Other HTML
  tags are dropped and their words stay (`<br>` is a new line, `<img alt>` its alt text); anything else in `<>` is
  shown as written. The title is always plain text. A link is kept only for `http://` and `https://`; a click on it opens
  it with `xdg-open`, and is not also a click on the card. Its tooltip is the address.
* **Click:** a click on the card does the program's default action.
* **Long ones:** a body of more than four lines (or a title of more than two) has **More** and **Less**. An opened popup
  stays until it is closed again or dealt with; one is open at a time.
* **Times:** "now", "5 min ago", "2 h ago", "1 day ago", moving on by themselves.
* **Snooze:** puts it away for an hour (by the clock, also across sleep), then it pops up again. "Clear all" leaves the
  snoozed ones; the list says how many there are. A program's update of a snoozed one stays away and makes no sound,
  unless it has become critical. A restart of the shell forgets them, as it forgets the whole list.
* **Settings** (the preset): `[notifications] popup_seconds = 5` (1 to 60: how long a pop-up stays when its program does
  not say; critical and never-ending ones stay as before) and `hide_when_locked = true` (while the screen is locked a
  notification says only which program sent it). The compositor draws nothing of the shell over the lock in any case;
  the setting is a second guard. The shell learns of the lock from `$XDG_RUNTIME_DIR/zohara-locked-$WAYLAND_DISPLAY`,
  which the compositor writes; under another compositor there is no such file.

VM tests 87 and 88 pass. `ZOHARA_SNOOZE_SECONDS` shortens the hour for them.

### Smarter notifications

* **Groups:** the list puts a program's notifications under one heading (icon and name once), newest first, with Show or
  Hide and Clear. At most three pop-ups of one program are on the screen and four in all; a button "N more" opens the
  list.
* **Settings for each program:** the gear on a card, or a right click on it: Pop-ups, Sound, Priority (comes through do not disturb). Kept in `$XDG_STATE_HOME/zohara/notification-programs.txt`
  (or `~/.local/state/zohara/`): `name<TAB>flags`, four `1`/`0` in that order. At most 192 KiB and 500 programs, written
  whole, a bad line ignored. A program chooses its own name, so these settings are no security boundary between programs.
* **The lock screen:** nothing of the shell is drawn while it is locked. `zohara-lock` shows counts or program names as
  `[lock] notifications` says, never text (see Lock screen, step 2). The file's lock screen flag (no switch for it yet) and `hide_when_locked` decide what the shell draws meanwhile, so that no text is
  there should that change.
* **Do not disturb by itself:** while the window in use is full screen, and by the schedule. In the preset:
  `[notifications] quiet_from = "22:00"`, `quiet_to = "07:00"` (both or neither), `quiet_fullscreen = true` (default).
  Critical ones and priority programs come through, with their sound. The taskbar moon then says "auto". Switched **on**
  by hand it stays on until it is switched off by hand. Switched **off** by hand during an automatic quiet time, it stays
  off until that time ends.
* **Progress:** the `value` hint (0 to 100) draws a bar. A replacement with a value keeps its place and pop-up time (a
  different `expire_timeout` is taken), makes no sound, and only the words and the bar change on the screen; one that has
  just become critical pops up again.
* **Reply:** the `inline-reply` action gives a text box (at most 500 characters) and sends `NotificationReplied(id, text)`
  to the sender. The pop-up takes the keyboard only when the box is clicked: the compositor does not focus our shell's
  surface named `zohara-notifications` as it appears, and the shell gives the keyboard back after a click elsewhere on
  a pop-up, after sending, and when the box goes. What is typed belongs to the sender that asked: a card taken over by
  another connection starts empty. A sender that leaves the bus takes its box with it (`notify-send` without waiting).
  Never on the lock screen. Escape gives the box up.
* **Also:** `action-icons` draws buttons as theme icons; `transient` ones that do not pop up are not kept; `replaces_id`
  works only for the same connection or the same program name.

VM test 111 (`compositor/vm/tests/111-notifications-more.py`) is written and has not been run.

## Keyboard on the bar, Super+X and flyouts

| Keys | What | `[shortcuts]` name |
|---|---|---|
| Super+T | The keyboard goes to the taskbar: Start, Task view, desktops and program buttons | `taskbar-keys` |
| Super+B | The keyboard goes to the status end: tray, drives, layout, status, notifications, clock | `tray-keys` |
| Super+S | Opens or closes the start menu (Super alone still does) | `start-menu` (naming it replaces Super+S, not the lone Super) |

* In the bar: arrows, Tab, Home and End move; Enter or Space presses; the Menu key or Shift+F10 opens a program
  button's menu; Esc, the same shortcut again or a click elsewhere gives the keyboard back. With a full-screen window
  nothing happens (the bar is hidden) and the request is dropped after a second. An auto-hidden bar comes up.
* A shortcut of your own on the same chord wins over these.
* Super+X also lists Apps, Display, Sound, Network, Bluetooth, Power and About (when `zohara-settings` is installed),
  above Settings. The first entry has the keyboard; a letter jumps to the next entry starting with it. On a low screen
  the rows close up so that all fit; only on a very low screen does the panel scroll.
* The notification list closes when the keyboard leaves it (a click elsewhere); the Run box closes on a click beside it (not one
  on a bar or a docked on-screen keyboard, which it does not cover).
* Code: `crates/shell-surface/src/bar_keys.rs`, `bar.rs`, `power.rs`, `run.rs`, `notifications.rs`. VM test 144: passes (2026-12-26).

## Taskbar by mouse

* The wheel over the task buttons goes to the next (down) or previous window in the bar's order. A list with more
  buttons than fit is scrolled instead, as before.
* Something dragged and held over a task button for half a second brings its window forward, so that it can be dropped
  there; on a group's button the window used last. An auto-hidden bar comes up for a drag too. A window on another
  desktop does not come while the drag is held (the desktops do not change during a grab).
* A right click on the Start button opens the Super+X menu.
* **End task**, below Close in a button's menu, ends the program: the first click changes it to "End now - unsaved work is
  lost", a second click after a moment does it. TERM first, KILL after the grace time, as Force quit. It ends the whole
  process (every window of it), and never the shell, the lock screen, X11 programs or another user's programs. A group's
  button means every window of that program. A window's button ends nothing when windows of two programs have the same
  program id and title (two terminals in one folder, say): which was meant cannot be told. No setting: the second click
  is the guard.
* Control socket: `end-task APP [TITLE]` (the title exactly, or its start when longer than the request holds), taken from
  the compositor's own shell only and never while locked. A shell started by hand can therefore not end a task.
* While a button's menu is open the card of its windows stays shut, and the keyboard is in the menu. The item Enter will
  press is ringed, also where the menu was opened by mouse (so the first item is ringed as the menu opens).
* VM test 143: passes (2026-12-26).

## Start menu search

* A typing slip still finds a program: from four letters one slip (a letter added, left out, changed, or two swapped),
  from eight letters two. Such finds come after every exact match.
* Among equally good matches the program started more often from the menu comes first, so what Enter starts can change.
  The record is `~/.local/state/zohara/app-use.tsv` (an id, a count and when it was last started; never what was typed;
  readable by you only; a record without the times is read as before).
  "Forget what I use" under the results removes it. `rank_by_use = false` under `[launcher]` in `desktop.toml` keeps the
  order by name and records nothing.
* `wifi`, `sound`, `display` and the like also list a "Settings: ..." row that opens that page (when `zohara-settings`
  is installed). Enter opens it when no program matches.
* Emoji whose name begins with what is typed (three letters or more: `rocket`, `thumbs up`) are listed under the
  results, at most eight; pressing one copies it and closes the menu, and Enter takes the first when nothing else
  matches. `emoji = false` under `[launcher]` leaves them out.
* `kill name` in the search box lists your own programs with those letters; a press or Enter asks them to end (they
  may still save). The desktop's own programs are never listed. `end_programs = false` under `[launcher]` turns it off.
* Quicklinks: `links = ["yt=https://…?q={q}"]` under `[launcher]`; typing `yt cats` lists that address first and Enter
  opens it. An address without `{q}` is opened by its word alone. Only `http` and `https` addresses are accepted.
* When no program, settings page or sum matches, "Search DuckDuckGo for …" is offered (`web_search`: duckduckgo,
  google, bing, brave, startpage or off). Nothing is sent before it is pressed. VM test 208.
* From the search box, Down moves into the results, the arrows move among them and Enter starts one.
* Code: `crates/shell-model/src/search.rs`, `settings_pages.rs`, `crates/shell-services/src/app_use.rs`. VM test 142:
  passes (2026-12-26).

## Sums in the start menu

Typing a sum in the start menu search shows its answer above the results: `2+3*(4-1)` gives `= 11`. Enter copies the
answer to the clipboard. Operators: `+ - * / ^ %` (`%` is the remainder, `^` binds tighter than `*` and goes right to
left, `-2^2` is -4), brackets, decimals with a point. A lone number, a word or a broken sum gives no answer, and Enter
then starts the first program found: the name itself, then names that start with the text, then a word that does. Limits: 64 characters, 32 levels of brackets or signs, results must be finite. Code:
`crates/shell-model/src/calc.rs` (no eval, no program run, unit tests). The line shows only when the text has an
operator. Answers from 1e21 up, or under 1e-9, are written as powers of ten (`1e300`). VM test 80 (`compositor/vm/tests/80-sums-and-show-desktop.py`) passes.

## Show desktop strip

The preset's `show-desktop` part is a thin strip (8 px across the bar) at the end of the bar where the preset puts it.
A click does what Super+D does: minimises every window, and a second click brings them back. The shell sends
`show-desktop toggle` on the compositor's control socket (`shell-services/src/control.rs`; the compositor reads it in
`compositor/src/session/control.rs`). Off unless a preset lists the part. VM test 80
(`compositor/vm/tests/80-sums-and-show-desktop.py`) sends the line itself and compares pixels; the click on the strip,
its place and its look are NOT tested. The test passes.

## Taskbar menu

A right click or a long press on a taskbar button (a window's button or a group's) opens a menu: the program's own
actions from its `.desktop` file (`[Desktop Action ...]` sections, in the order of `Actions=`; a section without a name
or a command is left out), New window, and Close: "Close window" for one window, "Close all windows" for several. A
middle click, or Shift+click, starts a new instance (the program's command again). A window's program is looked for by
its id, whatever the case, or by the last part of a dotted id; a program with no `.desktop` file gets only Close. Code: `crates/shell-parts/src/task_menu.rs`
(the labels and the new-instance rule are tested), the actions in `crates/shell-services/src/apps.rs` (tested), and
`AppsService::actions` / `launch_action` in `crates/shell-adapter`.

"Pin to taskbar" or "Unpin from taskbar" stands under New window, see "Pinned programs on the taskbar". With our compositor End task stands below
Close (see "Taskbar by mouse"). Not in the menu:
Force quit (the shell cannot tell a window has stopped answering; only the compositor's window menu knows, see "Force
quit" above). VM test 78 (`compositor/vm/tests/78-taskbar-menu.py`) passed before the pin item was added; it clicks no
item. Until 25 December 2026 the real shell showed no actions of the program in this menu: `WithSizes`
(`bins/zohara-shell/src/sizes_entry.rs`) did not pass them on. It does now (tested).

## Pinned programs on the taskbar

The Tasks part's `pinned` list (in the preset, `pinned = ["firefox", ...]` under the tasks part) is shown on the bar: a
pinned program that is not running has a button that starts it. The pinned programs stand first on the bar, in the
preset's order, each as that button or as its windows' buttons (no second one), then the other windows. A pin is matched
to a window like a `.desktop` file is, so `firefox` is the window `org.mozilla.firefox`. The button's menu is the same as a window's (see "Taskbar
menu"), with New window and no Close. Code: `build_task_list` and `pin_button` in `crates/shell-parts/src/lib.rs`.
The Dock part is still a prototype and is not used for this. Test: `crates/shell-parts/tests/pinned_gtk.rs` (GTK, under
Xvfb: run with `GDK_BACKEND=x11 GSK_RENDERER=cairo GTK_A11Y=none xvfb-run cargo test -p shell-parts --test pinned_gtk -- --ignored`,
passed in the container).

Pin and Unpin in a button's menu write the `pinned` list of every Tasks part in `~/.config/zohara/desktop.toml` and
nothing else in the file: comments, order and sizes stay (`preset::edit::pin`, tested). It is not a preset "apply": no
entry in the undo history, and loading another preset brings that preset's own pins. With no file yet the built-in preset
is written first, as the window of sizes does. A file that is not valid is left alone and the reason goes to the shell's
error output. The bars show the change at once, without being made again (`taskbar::with_changes`, tested). Only a
program with a `.desktop` file can be pinned; one that is pinned can always be unpinned. The shell logs
`taskbar:pinned:<id>` and `taskbar:unpinned:<id>`. Not done: dragging to pin or to change the order, and pinning to the
taskbar from the start menu. VM test 157 passes.

## A click on the window in use

A click on the taskbar button of the window in use (the one with the long pill, see "Taskbar: running marks") minimises
it, and the next click brings it back (`taskbar::click`, tested; `shell-parts/tests/task_pin_gtk.rs`). A row of a
group's list, a picture of the card and Super+Alt+N only ever show the window. VM test 158 passes. Tests 50 and 53
began with a click on the button of the window in use; they now go by way of the other window, and pass.

## Super+Alt+1 to 9: the taskbar's programs

Super+Alt+1 to Super+Alt+9 (`taskbar-1` to `taskbar-9` in `[shortcuts]`) work on the taskbar's programs. Super+1 to 4
stay the desktops, so the digits go with Alt. The order is the pinned programs first (the preset's order, `pinned` of the
tasks part), then the other running programs by their first window (`crates/shell-model/src/taskbar.rs`, tested). The Nth
is shown (its first window is activated) or, when it is pinned and not running, started. The compositor runs
`zohara-shell --taskbar N`, which sends `taskbar N` on the shell's socket; the shell logs `taskbar:N:show`,
`taskbar:N:launch` or `taskbar:N:none`. The numbers go in the order of the bar's buttons. VM test 79 (`compositor/vm/tests/79-taskbar-digits.py`) passes.

## Taskbar badges, progress and attention

* A program that sends the Unity launcher signals (`com.canonical.Unity.LauncherEntry.Update`: Firefox, Thunderbird,
  Telegram, file managers) gets its count in the corner of its taskbar button: 1 to 99, then `99+`. A count of 0 or less
  hides it, and so does `count-visible = false`. Without a visibility flag the count shows.
* A progress line (`progress`, 0 to 1, kept to that range) runs along the foot of the button; `progress-visible = false`
  hides it.
* `urgent = true` on the launcher entry marks the program's buttons (an accent line under the button) until the program
  sends `urgent = false`, or its bus name goes.
* A window that asks for attention through xdg-activation without the right to the keyboard is marked until it is shown.
  The compositor writes the list to `$XDG_RUNTIME_DIR/zohara-attention-$WAYLAND_DISPLAY`: a line each, the program id, a
  tab and the title, at most 16 windows. The shell watches the file and reads it when it changes.
* A program's badge, progress line and mark go when its bus name goes (`NameOwnerChanged` with no new owner). The shell
  subscribes to the signals on the session bus with gio, so a sender cannot be forged.
* A grouped button (several windows of one program) shows the program's badge; attention on any of its windows marks it.
* The shell logs each change of a button's marks as a word in the event log: `badge:99+`, `badge:7`, `badge:none`,
  `progress:40`, `progress:none`, `attention:on`, `attention:off`. The bar is redrawn only when a mark changes.
* Limits: 64 programs kept (the oldest goes, 4 names at most for one bus name), 16 values read of one update, names and titles 256 characters. Pinned buttons of programs
  that are not running have no badge. The badge is not in the tooltip.
* Any program may send an update under another program's launcher name. The effect is a wrong badge, never a command or
  a path.
* Test 94 (`compositor/vm/tests/94-taskbar-badges.py`, stand-in `guest/launcher-pretend.py`) passes (16/16): it reads
  the event log, so the badge text and the progress are checked, not the pixels (screenshot `94-badges`).

## System tray

The `tray` part (D74, in the default preset before quick settings) shows the programs' status icons
(`StatusNotifierItem`). `max_visible` in the preset sets how many stand on the bar (default 4, at most 32; 0 puts all
behind the arrow). The rest, and the passive ones, are behind a small arrow that opens a card. One that needs attention
(`NeedsAttention`) stands on the bar while it does, lined with the accent colour.

* A left click is `Activate` (a program without it, and one that says it is only a menu, shows its menu), a middle click
  is `SecondaryActivate`, a right click opens its `com.canonical.dbusmenu` menu, or asks the program for its own
  (`ContextMenu`) when it has none on the bus. No new shortcut. Scrolling over an icon does nothing.
* The shell is the `org.kde.StatusNotifierWatcher`. When another program is, its items are shown (not tested).
* Every call on the bus is asynchronous with a 3 s limit. A program that never answers is not shown; its changes are read
  at most four times a second. One that does not answer is asked again after 2, 5, 15 and 60 seconds.
* Limits: 32 icons shown, 4 registered by one bus connection, 32 more waiting for an answer (the oldest gives way); pixel icons at most 256 by 256 and exactly four bytes a pixel; icon names
  are never paths; a program's own icon folder is read for a PNG of at most 512 KiB and 256 by 256, off the main loop
  (SVG files there are not read); menus 128 entries and 4 levels; names and labels 128 characters.
* The shell logs `tray:bar:ID,ID`, `tray:behind:ID`, `tray:activate:ID`, `tray:menu:N:ID`, `tray:card:opened`.
* Tests: `shell_model::tray`, `shell-parts/tests/tray_gtk.rs` (real GTK and bus, run in the container), VM test 93
  (`vm/tests/93-tray.py`, stand-in `guest/tray-pretend.py`), passes (13/13).

## Taskbar thumbnails (D78)

Resting the pointer on a taskbar button for 350 ms opens a card above the bar: one picture and title for each window of
that program, a click on a picture shows the window, a cross closes it, and resting on a picture for 600 ms peeks at the
window (the others are drawn at a quarter of their colour, `thumbs::PEEK_ALPHA`) until the pointer leaves it. Pictures
are made again about once a second while the card is open. Nothing is asked of the compositor while it is closed.

* Who may ask: the compositor offers the foreign toplevel capture sources and the copy manager to the shell's own
  picture connection (`ClientState.shell`, set only for the connection the compositor makes for the shell it starts:
  see "The shell the compositor starts" below; no program's file or name counts) and to programs that may read the
  screen anyway (`may_capture`); never through the X11 satellite. The shell gets no screen source, so it can copy windows only.
* How a picture is made: the window's own surfaces (content and pop-ups, no title bar) are drawn alone
  (`drm.rs` `window_picture`), only when one is asked for. So a covered, minimised or other-desktop window shows itself,
  never what covers it. While the screen is locked every request fails.
* The shell's side is `shell-parts/src/thumbs_bus.rs`: its own Wayland connection and thread. It binds
  `ext-foreign-toplevel-list` itself (a capture source must come from the same connection as the list), pairs each window
  of the bar with a toplevel by program and title (`shell_model::thumbs::pair`): when two windows look alike, neither gets
  a picture, and the icon is shown instead. The pictures are read back from a memory file of the session, not mapped.
* Control: `peek <identifier>` and `peek off` on the compositor's control socket (`control.rs`; the shell sends them with
  `shell_services::control::peek`). A peek of a window that is minimised, locked or gone is not made. A peek also ends at
  any key, button or touch and at a lock, so a shell that dies cannot leave the windows see-through.
* **Media buttons**: under the windows, previous, play or pause, and next for a program whose MPRIS player is its own:
  the player's `DesktopEntry` is the window's program id (a plain name also matches the last part of a dotted one), or,
  only when it gives none, its process has that name (never `python3`, `electron` and the like). Only the buttons the
  player offers (`CanControl`, `CanGoPrevious`, `CanPlay` or `CanPause`, `CanGoNext`); no match, no buttons. Read with
  `busctl` off the thread that draws, again each second while the card is open. Works in any shell, KWin's too.
* Setting: `thumbnails = false` on the preset's `tasks` part turns the cards off (default on). With no picture source (no
  `ext-image-copy-capture` on the compositor) the cards are not made.
* The shell logs `thumbs:opened`, `thumbs:picture ID` (once per window and card), `thumbs:peek ID`, `thumbs:unpeek`,
  `thumbs:closed`.
* Tests: `shell_model::thumbs` (pairing, the BGRA conversion, fitting, the peek line, the refresh), compositor
  `thumbs` and `control` unit tests (the drawing itself has none), `preset` (`thumbnails` default and off). VM test 99
  (`vm/tests/99-taskbar-thumbnails.py`) passes.
  Not tested anywhere: the picture of a real window, the peek look, the card on a real layer-shell bar, a locked screen.

## The shell the compositor starts (D83)

`zohara-session --shell` (the packaged session start passes it) starts zohara-shell itself once there is a screen, and
again when it stops. `--shell-arg ARG` (repeatable) gives the shell its arguments. Code:
`compositor/src/session/shell_proc.rs` (the rules are tested; `State::start_shell` is the spawn), the shell's side
`shell-parts/src/guard.rs`, `shell-parts/src/thumbs_bus.rs` and `shell-services/src/child_env.rs`.

* The program is found once at start: `/usr/bin/zohara-shell` if it is there, else the first `zohara-shell` on the PATH
  that is an absolute path (a relative PATH entry is skipped). Nothing is searched later.
* It starts after the session's first programs (`--run`, among them the one that tells the services the display) and once
  the X server has its number, so that programs started from the taskbar have `DISPLAY`.
* Only the connection the compositor makes for it may ask for window pictures (`ClientState.shell`). It is a socket pair:
  the compositor's end is inserted as a client, the shell's end is the shell's **standard input**, and the argument
  `--pictures-on-stdin` says so. No name, secret or socket path is in the environment (`WAYLAND_SOCKET` is not set;
  `connect_to_env` would hand that connection to every other Wayland connection the shell makes, GTK's among them).
* The shell takes that connection first thing in `main` (`guard::keep_picture_connection`) and points its standard input at
  /dev/null, so no program the shell starts inherits the connection. Its other connections go through `WAYLAND_DISPLAY`.
* An `autostart` file replaces the default, so `--shell` is not passed then: a `zohara-shell` line in it gives a working
  shell without pictures (no thumbnail cards), is not started again when it stops, and there are never two. Without that
  line there is no shell, as before. A shell started by hand is the same.

### Its environment

The shell gets the person's whole environment except what can load code into it or change where it finds libraries,
modules, loaders, schemas or debug switches (`shell_proc::held`): `LD_*`, `GTK_MODULES`, `GTK_PATH`, `GTK_EXE_PREFIX`,
`GTK_DATA_PREFIX`, `GTK_MEDIA`, `GIO_*`, `GSETTINGS_*`, `GDK_PIXBUF_*`, `GLYCIN_*`, `GST_*`, `PANGO_*`, `VK_*`, `EGL_*`,
`__EGL_*`, `__GLX_*`, `__GL_*`, `__VK_*`, `LIBGL_*`, `MESA_*`, `GALLIUM_*`, `GBM_*`, `LIBVA_*`, `VDPAU_*`, `GNUTLS_*`,
`P11_KIT_*`, `OPENSSL_*`, `MALLOC_*`, what glibc and Xlib load from, and every `*_DEBUG`. `WAYLAND_SOCKET` is dropped.

* A held variable reaches the shell as `ZOHARA_HELD_<name>`, which no library reads. Every program the shell starts for
  the person (taskbar, start menu, a notification's link, Settings, the power menu's entries, sounds) gets it back under
  its own name (`child_env::restore`). Nothing is lost for them. `zohara-shell --run` (Super+R) is started by the
  compositor and has the person's environment anyway.
* The shell has `GDK_DISABLE=vulkan` (added to the person's) and `VK_LOADER_LAYERS_DISABLE=~implicit~`: the Vulkan loader
  takes layers and drivers, which are code, from `~/.local/share/vulkan`. GTK draws the shell with GL. Programs started
  from the shell do not get these two.

### What can still reach the shell

This stops the easy ways, not a determined program of the same person.

* The compositor has the whole login environment. An `LD_PRELOAD` set for the login (`environment.d`, a profile read by
  the sign-in screen) is loaded into the compositor, which can do everything the shell can.
* `PATH`: without `/usr/bin/zohara-shell` the first one on the PATH is started and gets the pictures. Helpers the shell
  runs by name (`nmcli`, `wpctl`, `xdg-open`) are separate programs without the connection.
* The person's files: `gtk.css`, `settings.ini`, fontconfig, icon themes and schemas are data. They can change or hide what
  the shell shows and are read by parsers, but load no code. `XDG_DATA_HOME` and `XDG_DATA_DIRS` can name picture loaders
  (glycin), which run as programs of their own, not inside the shell.
* Not closed: Mesa's shader cache in `~/.cache` holds compiled code the shell loads; GStreamer plugins in
  `~/.local/share/gstreamer-1.0` and PKCS#11 modules in `~/.config/pkcs11` would be loaded if the shell ever played media
  or used TLS (it does neither now).
* The shell started by the compositor is non-dumpable (`prctl(PR_SET_DUMPABLE, 0)` through rustix, no unsafe code). Another
  program of the same person then cannot attach to it, read its memory or take its descriptors. Root still can, and the
  moment until GTK has started is not covered (Yama's `ptrace_scope` 1 refuses there too, 0 does not).
* A shell without pictures stays dumpable: under Plasma, KWin knows the shell by `/proc/<pid>/exe` and would refuse it the
  window list.
* `xdg-desktop-portal` cannot look at a non-dumpable program and refuses it; light or dark, the icons and the text size then do not
  reach the shell. So the shell becomes non-dumpable only once GTK has started and asked (the portal remembers whom it
  accepted for as long as the connection lasts). If the portal itself starts again, the shell is refused until it is started again.

### Restarts and tests

* A shell that has stopped is started again after a second (a one-second timer, `watch_shell`, so an idle screen does not
  wait for input). At most 4 starts in any 60 seconds; after that the compositor stops trying for the session and logs it
  (`the shell stopped 4 times in 60 seconds; not starting it again`). Each start gets a new connection. A peek the old
  shell asked for ends.
* The short commands (`zohara-shell --toggle ...`, `--taskbar N`, `--run`, `--media`) are separate programs started by
  hand or by a key. They need no picture right and get none.
* VM tests 99 (taskbar thumbnails) and 102 (`compositor/vm/tests/102-shell-connection.py`) use the compositor's shell
  (`# shell: compositor` in the test file; `drive.session(shell=True)` makes the config and control pipe first, then
  starts the compositor with `--shell --shell-arg ...`). **Neither has been run in the VM yet.**
* Run headless in the build container (weston, then `zohara-session --nested --shell`, as user nobody): the shell starts
  and binds the capture globals, its `/proc` files are root's, a program started with `--taskbar 1` has the held variables
  back and no socket, a raw client and a shell started by hand are offered no capture globals, and the fourth kill in a
  minute ends the restarts. No window picture was made and no real screen was used.
* Known limit: the packaged start prefers `/usr/bin/zohara-shell`. The VM harness copies its shell to `/usr/local/bin`, so a
  VM with a packaged `/usr/bin/zohara-shell` runs that one instead (`package-test.sh` removes it again).

## Bluetooth pairing (D79)

* **Add a device** (Bluetooth page, left of the switch) opens the pairing page. Discovery starts with the page and stops
  when it is left, when the card closes and when the shell ends (`Bluez::shut_down` on the application's shutdown). The
  agent is registered with BlueZ only while the page is open. Devices are listed by name (a device without a name is not
  listed), one picture for each kind (`shell_model::bluez::kind_of`: headset, speaker, keyboard, mouse, phone and so on).
* **Pair** on a device: BlueZ is asked to pair; when it is paired the device is trusted and then connected. A failure
  gives a plain sentence on the page. A pairing that takes longer than 60 s is given up by the call's time limit.
* **Questions**: a number to compare (Yes or No), a code to type on the device (only shown, with Cancel), a PIN or a
  six-digit passkey typed on the page and handed to BlueZ, or Yes or No to pairing without a number. A question not
  answered within 45 s is refused. Cancel pairing refuses what is held and cancels the pairing. When BlueZ calls `Cancel`
  (the device took the question back) the question goes and the page says the device stopped the pairing; on `Release`
  the agent counts as not registered.
* **Refused**: BlueZ may ask the agent only about the device the person started from the page (Pair, or a connection
  made after it); any other device and any call from a program that is not BlueZ are answered with
  `org.bluez.Error.Rejected`. The owner of `org.bluez` is watched while the page is open: when it goes, the question, the
  registration and the devices are forgotten; when it comes back, discovery and the agent are started again.
* **Forget** (paired devices): a question first ("Forget X? You will need to pair it again."), then `RemoveDevice`.
* Names from a device are hostile text: cut to 64 characters, control and text-direction characters made spaces
  (`shell_model::bluez::clean_name`). A PIN or passkey is never written to the log; the shell logs only the name of an
  error.
* Shortcuts: none new. The page is reached from Super+A, then the Bluetooth tile.
* Tested: unit tests in `shell-model` (the kinds, names, device paths, passkeys, PINs, who may ask, the sentences). VM test
  100 with the pretend org.bluez (`guest/fake-devices.py bluez`) passes.
* Not tested: a real adapter or device, real BlueZ answers to Pair, Trust, Connect and RemoveDevice (the names and
  arguments follow BlueZ's documented API), the pictures of the kinds on a real theme, a passkey typed on a real keyboard,
  and a real bluetoothd restarted during a pairing. `Cancel`, `Release` and a new owner of `org.bluez` are tested on a
  private session bus only (`dbus-run-session cargo test -p shell-parts bluez_bus -- --ignored`).

## System bell, icons and small protocols (F)

* **System bell** (`xdg-system-bell-v1`, Smithay): `[sounds] bell = "sound"` (default), `"flash"` or `"off"` in
  `compositor.toml`. Sound: `canberra-gtk-play --id bell-window-system`, else `paplay` or `pw-play` on the theme's file;
  the first one installed is started, with fixed arguments. At most three rings in a second, the rest dropped. Flash:
  the title bar of the window that rang shows the other (focused or not) colours for 300 ms. Nothing while locked.
  Code: `compositor/src/session/bell.rs` (unit tests: the limit, fixed program arguments).
* Not tested: a real sound card, the freedesktop sound file, a real program that rings. VM test 101 is written for the
  protocols and passes.
* **Toplevel icon** (`xdg-toplevel-icon-v1`, Smithay): the global offers 16, 24, 32, 48, 64 and 128 pixels. An icon
  with a pixel buffer that is not square, is bigger than 512 pixels, or is not shared memory is dropped at the commit
  (`compositor/src/session/toplevel_icon.rs`, unit tests). Not shown yet: the switcher and the taskbar still use the
  program's desktop entry. Not tested with a real program.
* **Frame pacing** (`wp-fifo-v1`, `wp-commit-timing-v1`, Smithay's managed mode): a commit that waits on a barrier is
  held by Smithay until its barrier is let go and `blocker_cleared` applies it. A fifo barrier is noted when a picture
  with its surface (window, layer, popup, lock surface, cursor, drag icon) is sent to a screen and let go when that
  picture is shown (`frame_shown`); when nothing changed on the screen it is let go at the next look (16 ms); otherwise
  after 12 sweeps of 8 ms (about 100 ms: hidden, minimised, not mapped yet, screens off, windows behind the lock). A
  timed commit is let go when its time has come, and every barrier of a surface when it is destroyed. The sweep runs
  only while a barrier is held, and starts from a pre-commit hook on every surface. Code:
  `compositor/src/session/barriers.rs`. Tried with `vm/guest/pacing.py` against the nested compositor in the build
  container (a timed first commit, 30 fifo commits, a timed frame, a destroyed subsurface with a timed commit), and
  part of VM test 101. The release at a page flip is in `drm.rs` and has only unit tests.
* Not tested: any real program with fifo or commit timing (Vulkan programs, mpv), frame times on a real screen.
* **Frame timing** (`wp-presentation-time` version 2, Smithay): a program asks when its picture was shown. The requests of
  the surfaces in a picture travel with it to the screen and are answered at the page flip with the card's own time and
  count (`vsync`, `hw_clock`, `hw_completion`; also `zero_copy` when the program's own buffer was on the screen). A card
  that gives no time (some virtual ones) is answered with the time of the event and `vsync` only. When nothing changed on
  the screen there is no flip: the answer is the time now, the last count and no flags. A window across two screens is
  answered by the one with most of it, a mirrored window by its own screen. Covered or hidden: no answer until the next
  commit discards the request. In a window on another desktop (`--nested`) the answer is the time now, no flags, no rate.
  Code: `compositor/src/session/frame_timing.rs` (unit tests), `drm.rs` (`draw`, `frame_shown`).
* **Explicit sync** (`linux-drm-syncobj-v1`, Smithay): offered when the main card draws in hardware and its kernel driver
  can signal a file (`explicit sync: offered` in the log). A commit whose drawing is not finished is held until the card
  says so, and a program's picture is given back only when no frame on its way to a screen still reads it. The points
  are kernel objects, so a program that draws on NVIDIA is waited for by a session on Intel. A destroyed surface lets
  its commits go. At most 128 commits of one program are watched at a time (each watch is an open file); a further one is
  not watched and only waits behind those of its surface. `ZOHARA_NO_EXPLICIT_SYNC=1` leaves it out, to compare. Code: `compositor/src/session/explicit_sync.rs`
  (unit tests); `gpu-tests.sh` has two tests of a timeline shared by the two cards (`ONLY=explicit_sync gpu-tests.sh`).
* VM tests 167 (frame timing) and 168 (explicit sync) pass on the test machine's virtio card, without `ZVM_GL`: that
  card can signal a file, and the session calls its software drawing hardware drawing. Not tested: the two GPU
  tests, any real program (mpv, a Vulkan game, a GL program on NVIDIA), and whether NVIDIA flicker is gone.
* **Screen power** (`wlr-output-power-management-v1`, written by hand in `compositor/src/session/output_power.rs`, as
  `output_management.rs` is): any program of the session may ask, not one through the X11 satellite (`wlopm --off HDMI-A-1`). A screen it turns off goes dark at once
  (`screen_power_named` in `drm.rs`) and stays dark until a key, a pointer movement or touch (`wake_program_offs`), or
  the screen lock, brings it back. A dark screen is not waited for by a lock being requested, and its waiting
  captures fail; if the panel cannot be switched off it stays on and is reported on. A screen that is unplugged,
  disabled or made a mirror: its power object is told `failed`. The idle screen-off is its own rule: a program's "on" does not light a screen the
  idle timer darkened (`render_screen` checks both). One program holds a screen at a time (another asking gets `failed`);
  a bad mode is an `invalid_mode` error; `mode` events go out only on a change. Unit tests: the reported mode and the
  modes known. Not tested: a real `wlopm`, a real monitor going dark, the lid (the lid changes the layout, not the power),
  and whether a screen is dark on a real card.
* **Edge resistance** (`[windows] edge_resistance = pixels`, 0 off, default 0, at most 200): a pointer pushed from one
  screen onto another stays at the shared edge until that many pixels of push have built up (`resist_edge` in
  `screens.rs`, tested; `pointer_moved_to` in `input.rs`, used by mouse and absolute devices). Not held while a window is
  dragged (a pointer grab), or while a program holds the pointer (`Hold::Stays`), and a move along the screen gives the
  push back. Compositor placements of the pointer are not held. Not tested: a real pointer across two real screens.

## Window feel (D86)

Settings in `compositor.toml`, all optional, the defaults are what the compositor did before:

* `[windows] focus = "follows-mouse"` and `focus_delay = 150` (milliseconds, at most 10 000). Only a real movement of the
  pointer starts the wait; a window that moves or opens under a resting pointer takes nothing. Moving on before the delay
  is over takes nothing. Ground that is not a window keeps the keyboard where it was. Nothing is taken while a menu, a
  popup, a pointer grab (a move or a resize), the overview, a switcher, a part of the screen being chosen, the displays
  panel, the snap layouts or the lock is up, nor while a shell surface that asks for the whole keyboard has it. The wait
  does not raise the window (`hover.rs`: `hover_motion`, `hover_due`, `hover_focus_window`).
* `[windows] raise_delay = ms` (follows-mouse only): the window the pointer rests on is raised after that many milliseconds;
  a dialog of it stays above it. Off unless set. Unit tests only in this round.
* `[windows] show_size = true` (default): while a window is resized with the pointer (Super and the right button, or a frame
  edge, a finger too) or with the arrow keys, a small label shows its size in points ("1024 x 640") at its middle.
  `show_size_moving = true` (off unless set) shows it while a window is moved as well. Never in a screenshot or recording, never while the screen is locked.
* Dialogs: a dialog that asks to be modal (xdg-dialog-v1) takes the keyboard for its parent: a click on the parent brings
  the dialog forward and flashes its title bar (the same flash as a bell). A dialog stays above its parent when the parent
  is raised, goes down with it when minimised and comes back with it (minimising a modal dialog minimises its parent). `[appearance] dim_parent = true` darkens the parent
  behind a modal dialog (black at 40%, drawn under the dialog). The modal hint is kept on the dialog's surface, so it is
  known before the window is mapped. A chain of modal dialogs is followed a few steps only.
* Dialogs and desktops (`desktops.rs`, `family_of`): sending a window to another desktop (Super+Shift+1 to 4, Super+Ctrl+
  Shift+Left and Right, the window menu, the overview drag, the taskbar, the desktop list) sends its dialogs too, however
  deep, minimised or parked; a modal dialog sends its parent along (and that one's dialogs). On every desktop (the window
  menu's All desktops, `all-desktops`) goes for the family as well (`set_on_all_desktops`), and a dialog opened later by
  such a window is on every desktop too (`parent_changed`). A desktop taken away moves
  the windows on it as before, and a dialog goes with its parent because both are on the same desktop.
* `[appearance] dim_parent` also dims the parent's own frame (its title bar, border and the corners the compositor
  draws), as one shade: the bar, border and text colours go to three fifths and the buttons' pixels too (`frame/picture.rs`,
  `dimmed`, `darken_pixels`), so the corners match. A program's own title bar is dimmed with the body (the body is one
  black rectangle over it). Under a frame of ours the dim is round at the bottom corners, as the picture is (`dim`).
* A click on the parent of a modal dialog that draws its own title bar (no frame from us, as GTK's) gets a ring: four
  bars of 3 points in blue just outside the dialog, fading over 400 ms (`bell.rs`, `PULSE`; `render/desktop.rs`, `ring`).
  Off with `[appearance] animations = false`, never while locked, and at most three in a second (the bell's limit). The
  flash of the title bar is still given to a dialog we frame.
* Minimised parents: a dialog that hangs under a minimised window (`under_minimised`) is no entry of its own in the
  taskbar's list, the overview's cards or the switcher; it comes back with its parent (`restore_family`), and Alt+Tab to
  the parent goes to its modal dialog.
* Resizing: Shift keeps the window's proportions (the side moved further decides, and the program's minimum and maximum
  size are kept, the minimum winning where both cannot be). Ctrl or Alt, held when the resize begins, resizes from the
  middle: each side moves by as much as its edge does (`resize_grab.rs`, `keep_ratio`, `Resize::centred`). Ctrl and Alt
  were free for this. The window menu's keyboard Resize keeps them with Shift and with `keep_aspect` as well. A centred resize does
  not grow the window so far that its title bar leaves the usable part of the screen.
* Window rules (`window_rule.rs`): `keep_aspect = true` always keeps the proportions when resized; `no_border = true` gives
  the window no title bar, border or shadow from us: the program is told it draws its own frame before its first
  configure, and keeps that when it asks again. Bad values are named in the log and left out, as the other keys are.
* Force close (`Super+Shift+Escape`, `force-close` in `[shortcuts]`): the pointer becomes a cross. A left click on a window
  (its frame included) ends its program the way Force quit does: it is asked to stop (SIGTERM), and killed (SIGKILL) if it
  is still there after the grace time (`unresponsive.rs`). A window whose program cannot be ended that way gets the close
  request instead. A finger does what a left click does. A lock ends the pick. Escape or a right click gives the pick up; a click on the bar, a menu or the wallpaper does nothing.
  While the pick is on no click reaches a program, and Escape goes no further. Never while the screen is locked. Super+Escape
  itself is not used: it gives the shortcuts back to a program (D55).

Tests: unit tests in `hover.rs`, `frame/size_label.rs`, `resize_grab.rs` (`keep_ratio`), `close_pick.rs`, `config.rs`,
`window_rule.rs`, `windows.rs` (`follow`), `bell.rs` (`fade_strength`), `frame/picture.rs` (the dimmed shade). VM test 107
(`compositor/vm/tests/107-window-feel.py`) checks the focus wait,
the dialog's keys, the label and its colour, Shift and Ctrl sizes, and the force close. NOT RUN: test 107 has not been run
in a virtual machine yet, so none of its checks is known to pass. VM test 109 (`109-dialog-family.py`) checks the dim of
a parent's body by picture, a dialog sent to desktop 2 and minimised with its parent, placement = "center", and keep_aspect
in a pointer resize. NOT RUN either. 109 also checks raise_delay (by which window the pointer meets
after a rest) and no_border (on the terminal `foot`). Not covered by 109: the dim of a frame we draw (no test program
with our frame can open a modal dialog), the ring's picture, the lists of a minimised parent. Not covered by either: a dialog's flash, keyboard resizes with Shift, `show_size_moving` and a force close by finger.

## Gestures (D89)

| Gesture | What it does (default) |
|---|---|
| Three or four fingers sideways on the touchpad | The desktops follow the fingers; past half the screen or with a quick flick the next one stays, else they spring back. A soft stop at the first and last |
| Three or four fingers up | The overview opens with the fingers; down closes it |
| Three or four fingers down, overview closed | Shows the desktop (again: the windows come back) |
| Swipe in from the bottom edge of a touchscreen | Start menu |
| Swipe in from the right edge | Notification list |
| Swipe in from the left edge | Overview |
| Swipe in from the top edge | Nothing |

* `[gestures]` in `compositor.toml`: `enabled = true`; `natural = true` (false: the desktops move against the fingers,
  sideways only); `swipe_3_left_right` (`"desktops"`, `"none"` or an action's name), `swipe_3_up`, `swipe_3_down`,
  `edge_left`, `edge_right`, `edge_top`, `edge_bottom` (`"none"`, `"start-menu"` or an action's name as in `[shortcuts]`);
  `swipe_4_*` are as three fingers unless set. A bad value or key is named in the log and left out.
* Who gets a swipe is decided when the fingers come down, by their number, and holds to the end. Three or four fingers with
  something bound are ours; all `"none"`, or `enabled = false`, gives them to the program. Pinches, holds and other numbers
  are always the program's. Also the program's: swipes while locked, during a drag, with a menu or a panel of ours open, or
  when the program has asked for every shortcut.
* A key, a click, a touch, an unplugged input device, a lock, a console switch, or a change of desktop, desktop count or
  screens ends a swipe of ours: things go back and the rest of the swipe does nothing.
* While the desktops follow the fingers their windows look as at rest (title, buttons, round corners), also a full-screen
  one, and so do those that slide away by the clock afterwards.
* A second touchpad swiping while one is in hand does nothing, from its first event to its last.
* `animations = false`: nothing follows; the change happens when the fingers lift (60 units of movement or a flick).
* Edge swipes: a finger that comes down within 8 points of an outer edge (not one shared with another screen) that has an
  action is held back from the program. Going 48 points inwards, more than along the edge, makes it ours and the program
  never hears of it. In a corner the way it goes picks the edge (on the diagonal: the bottom or top one). Going along or
  outwards, lifting (a tap, given at once), a second finger, or not having moved 6 points inwards after 120 ms gives the
  whole touch to the program; one that is on its way in but not there after 300 ms too. So a long press at the very edge
  starts 120 ms late. Not while locked, not over a full-screen window, not with a menu or a panel of ours open.

Tests: unit tests in `gestures.rs`, `gesture_hands.rs` and `frame/overview.rs`. VM test 110
(`compositor/vm/tests/110-gestures.py`, devices in `vm/guest/pads.py` and `finger.py`). NOT RUN: test 110 has not been run
in a virtual machine, so none of its checks is known to pass.

## Accessibility: keyboard help

`[accessibility]` in `compositor.toml`, all off by default: `sticky_keys`, `slow_keys` (`slow_delay_ms`, 300),
`bounce_keys` (`bounce_delay_ms`, 500), `mouse_keys` (`mouse_speed`, 6). Values are clamped (delays 20 to 2000 ms, speed
1 to 64); bad ones are named on stderr. They act on real keyboards (not an on-screen one), for programs, for the
desktop's shortcuts and on the lock screen. Filters in this order: bounce, slow, sticky.

* **Sticky keys**: Shift, Ctrl, Alt or Super tapped stays down for the next key or click; tapped again it is locked; a
  third tap lets it go. No time limit between taps. Two modifier keys held together latch nothing, and nor does one held
  while another key or the mouse is used. A tapped Super opens no start menu until it is let go (the third tap). The
  shell shows "Held: Shift, Ctrl (locked)" when this changes, never while locked; a locked key keeps that card up until it is let go (a key held but not locked: a moment). Locking the screen or
  going to another console lets everything go.
* **Slow keys**: a key counts once it has been held for the delay; let go sooner it is nothing.
* **Bounce keys**: the same key again within the delay after it was let go is ignored.
* **Mouse keys**: number pad 1 to 9 move the pointer (held: after 150 ms it goes on, faster and faster up to 8 times), 5
  clicks, `/` `*` `-` choose the left, middle or right button, 0 holds it down, `.` lets it go. With Num Lock on or off.
  A pad key that is a shortcut with the modifiers held (Super+KP_Add) stays the shortcut.

Control socket (`zohara-control-$WAYLAND_DISPLAY`, one request a datagram): `sticky-keys on|off|toggle`, the same for
`slow-keys`, `bounce-keys`, `mouse-keys`, `locate-pointer`, `shake-pointer`; `magnifier in|out|off`;
`colour-filter NAME|next`. A switch so chosen stays until the settings file says something new about it. The state is in
`$XDG_RUNTIME_DIR/zohara-access-$WAYLAND_DISPLAY` (a line each: `sticky-keys off`, ..., `magnifier 0`,
`colour-filter off`, `animations on`). `animations on|off` is a socket word too. Any program of the person can write the socket, as it can the settings file.

The decisions are in `session/access.rs` (unit tested: what the keyboard is told for each real key), the work in
`session/keys_help.rs`; `input.rs` `physical_key` comes before `keyboard_key`. VM test 112 (passes).

## Accessibility: magnifier

Super+plus (Super+equal, Super+Shift+equal, Super+KP_Add) makes the screen larger, Super+minus (or Super+KP_Subtract)
smaller, Super+0 turns it off. Eight steps up to 8 times. Actions `magnify-in`, `magnify-out`, `magnify-reset` in
`[shortcuts]`; they close no menu or overview, and work on the lock screen.

* **One screen** is magnified: the one the view is on (the pointer's, or the focused window's).
* **Proportional view**: the point the view is aimed at is drawn where it would be without the magnifier. So the pointer
  is drawn where it is on the screen, every corner can be reached, and tablets and absolute mice do not drift. Clicks
  land on what is under the pointer; a finger is mapped through the view. The pointer is followed at once.
* The view goes to the middle of a window that gets the keyboard by a key or by itself (back to the pointer when the
  pointer is on that window); not after a click or a touch.
* Steps and jumps to a window glide; at once with `[accessibility] magnifier_smooth = false` or
  `[appearance] animations = false`.
* Screenshots and recordings are never magnified.
* Limit: the touch screen's edge swipes are judged on the mapped point, so they need the view to be at that edge.

The decisions are in `session/magnify.rs` (unit tested). The drawing is `render.rs` (`draw` wraps `parts`; each part is
turned into its `Zoom*` variant, a `render/zoom.rs` `Zoomed` wrapper around `RescaleRenderElement`).

## Accessibility: find the pointer

Both are off unless set in `[accessibility]`.

* `locate_pointer = true`: Ctrl pressed and let go alone draws a ring that closes in on the pointer over 0.7 s (with
  animations off it stands still at its final size). A hidden pointer is shown again.
* `shake_pointer = true`: shaking the pointer (the swings of `shake.rs`) draws it up to 4 times as large, until 1.2 s
  after the last shake. A drag (a grab or a held button) is never counted, so the window shake of D55 to D61 stays its own.

Neither on a locked screen; the ring is in no capture. Decisions in `session/locate.rs` (unit tested).

## Accessibility: colour filters

`[accessibility] colour_filter = "off"` (or invert, grey, protanopia, deuteranopia, tritanopia); Super+Alt+c goes through
them, the first press after off is invert, and after tritanopia it is off again. The file's choice applies again when the
file changes (`settings.rs`). The decisions and matrices are in `session/colour.rs` (unit tested). The pass is
`render/filter.rs`: the screen is drawn into an offscreen picture kept for each screen (only what changed is drawn again,
and an unchanged screen is not shown anew), which is drawn through a shader that applies the 3x4 matrix per pixel. The
lock screen is filtered too; screenshots are not. Used in `drm.rs` `draw` and `nested.rs`. The colour blindness matrices
are approximations (severity 1, applied without linearising). Not checked on any GPU: the shader and the offscreen
picture's orientation are unverified. Untested too: two graphics cards (the offscreen picture is drawn on the rendering
card alone, without the multi-card renderer's copies for a buffer of the other card).
## Accessibility page (quick settings)

* **Where**: Super+Ctrl+A (`accessibility` in `[shortcuts]`) opens quick settings on its Accessibility page, or closes it
  when that page is up. The tile "Accessibility" (icon: accessibility) opens the same page. The tile is hidden in the
  Edit page by default, and it shows by itself in the panel while one of the options that help is on: a switch of the
  keys or the pointer, the magnifier, or a colour filter. Animations and the text size do not count for that.
* **What it has**: Sticky keys, slow keys, bounce keys and mouse keys (each a switch, with its line of help); find the
  pointer (Ctrl alone), larger pointer when shaken; the magnifier (larger, smaller, off, and its step); the colour filter
  as a drop-down; animations; the size of all text (the same slider as the panel's). No on-screen keyboard: nothing asks
  for one.
* **How it talks**: the switches, the magnifier, the filter and animations go over the control socket
  (`shell-services/src/control.rs`: `set_switch`, `set_magnifier`, `set_colour_filter`, `set_animations`, each only by a
  name the compositor knows). The page reads `zohara-access-$WAYLAND_DISPLAY` and the text size file about once a
  second and shows what changed, so a key or the settings file changing is followed.
* **Kept for the next start**: `zohara/access.toml` in the state folder (`XDG_STATE_HOME`, else `~/.local/state`). It
  holds each choice and the settings file's value of that setting at the time (`session/access_memory.rs`). A choice
  holds while the settings file still says that value; once the settings file changes that setting, the settings win,
  and the choice is dropped from the file, so it does not come back when the settings file is changed back.
  A file that does not read, is too large, or has a step or a filter out of range is ignored. Shortcuts
  (Super+equal and the others, Super+Alt+C) do not write the file: only what was chosen on the page or over the control
  socket is kept.
* **Limits**: nothing here has been tried on a screen.
* Tests: unit tests in `access_memory.rs`, `access.rs`, `control.rs`, `shell-services/src/control.rs` and
  `shell-model/src/quick_tiles.rs`. VM test 118 (`compositor/vm/tests/118-access-page.py`) is written and NOT RUN.

## Drawing in place (quick settings)

A page is a list of parts (`shell-surface/src/quick/sheet.rs`), each with a name and a key that says what its widgets are
built from. A redraw (a program starting, a network action, a timer) keeps the widgets of a part whose key is the same
and only sets their values, so a slider being dragged, an open drop-down, the keyboard's place and typed text stay. A
part that must be built anew while its drop-down is open or its slider held waits until that is over. A slider is not set
while it is held, nor from a reading that began before the person's last change was done.

## Sound page (quick settings, second round, step 1)

* A chevron (`go-next-symbolic`) beside the volume slider opens the **sound page**: back, then **Programs**, **Output**,
  **Microphone**. Nothing new is bound to a key or set in `compositor.toml`.
* **Programs**: each stream from `pactl list sink-inputs` (at most 64) with its icon (the program's `application.icon_name`,
  only letters, digits, `-`, `_`, `.`; else a generic sound icon), its name (`application.name`, else the track's
  `media.name`, cut to 80 characters), a choice of output when there is more than one (a drop-down; the stream is moved
  by the output's number; the drop-down is on its own line), a mute button and its level (`set-sink-input-volume`, `set-sink-input-mute`).
* **Output** and **Microphone**: a button for each device, the one in use marked; under each, set in, its ports
  (`set-sink-port`, `set-source-port`) when it has more than one. Ports come from the `Ports:` block of `pactl list`; a
  port's name may have spaces (`[Out] Speaker`).
* **Live**: while the page is open, once a second the programs, devices, ports and levels are read again, and what
  changed is shown (see "Drawing in place"), so a level changed by another program moves its slider.
* **Names are hostile text**: names are cut and stripped of control characters (`shell_services::system::plain`), a device
  or port name that starts with `-` or has a space is not passed to `pactl`, and a stream number is only a number.
* **Volume notice**: a volume key's OSD card names the output the volume is of, under the bar (from the default output's
  description, cut to 80 characters). The line the key sends is `osd volume PERCENT MUTED NAME`.
* Not done: the taskbar's sound tooltip still says only `Volume N%`.

Tests: unit tests in `shell-services` (`system.rs`: ports, programs, hostile names), `shell-surface` (`quick.rs`: the
redraw key) and `zohara-shell` (`system.rs`: the notice's line). VM test 114 (`compositor/vm/tests/114-sound-page.py`,
two null outputs and a generated tone from pw-play and paplay). NOT RUN: test 114 has not been run in a virtual machine,
so none of its checks is known to pass.

## Network page, Edit page and more tiles (quick settings, second round, step 2)

* **Foot row**: two buttons at its left end, a network icon (`network-wireless-symbolic`, the network page) and a pencil
  (`document-edit-symbolic`, the Edit page). The battery text and the camera and settings buttons on the right keep their places.
* **Tiles**: the panel draws the shown tiles in the order kept in `$XDG_STATE_HOME/zohara/quick-tiles.txt` (or the same under
  `~/.local/state`), four to a row. A line is a tile's name (`wifi`, `bluetooth`, `power`, `quiet`, `airplane`, `night-light`,
  `stay-awake`, `battery-saver`, `text-size`, `keyboard`, `accessibility`, `tablet`); a `-` before it hides the tile. Unknown and repeated lines are skipped; a tile the
  file leaves out comes last in its default place; a file with no tile in it, or none readable, gives the default. At most 64
  lines and 4 KiB are read. The file is written only when the person changes a tile.
* **Rows** are made by the place in the list (four shown tiles a row), not by what can be drawn: a tile with nothing to
  show leaves its row short, so on a computer without Bluetooth the second row stays the second row.
* The panel scrolls when it is taller than the screen (many programs or VPNs, large text).
* **Default**: the panel is as it was (Wi-Fi, Bluetooth, power mode, Quiet; Airplane and Night light). Stay awake, Battery
  saver and Text size start hidden, so no tile of the default panel moves and tests 43, 86 and 100 keep their places.
* **Edit page**: each tile has a tick to show it, a row that can be dragged onto another row, and Up and Down buttons. On a
  focused row, Alt+Up and Alt+Down move it. Back returns to the main panel.
* **Main page** (2026-12-30): names no Wi-Fi network. The Wi-Fi tile opens the Network page, as the Bluetooth tile opens
  its page; Wi-Fi is switched on and off by the button beside its heading there.
* **Network page**: every Wi-Fi network the scan has seen (strength, lock). The one in use has Disconnect and Forget; Forget
  asks first. Both find the saved connections by the network they join and act on them by UUID (a connection's name need
  not be the network's, and a VPN may have the same name). A row for another network joins it (the same password question as
  before). **Hidden network**: a name of up to 32 characters and an optional WPA password; the connection is saved over
  D-Bus and brought up, and taken away again when that fails. **VPN**: VPN and WireGuard connections of NetworkManager, On or Off (`connection up uuid` or `down uuid`). **Hotspot**: one connection named `Zohara hotspot` (not started at boot), WPA2 with AES only.
  Its password is read only when the person presses Show password; it leaves the widgets with Hide password, another
  page or a closed panel.
* **Which connection is the hotspot**: the one whose UUID is kept in `$XDG_STATE_HOME/zohara/hotspot-uuid`, else a saved
  Wi-Fi connection in access point mode, whatever its name. A connection to a network that has the hotspot's name is not
  it. The mode of each saved connection is asked once while the shell runs.
* **Joining** a listed network uses the saved connections that join that network (the SSID), never one that only has its
  name; a join that fails deletes only the connections it made.
* **Changing the hotspot**: **Rename** and **New password** (made at random, can be typed over) save the same connection
  with the new value over D-Bus (`GetSettings`, `GetSecrets`, `Update`), everything else kept, and start it again when it
  was on. **Remove** asks first and deletes it.
* **Time limit**: each `nmcli`, `pactl` and `wpctl` run of these pages is stopped after 30 seconds.
* **Making a hotspot** asks for a name (default `Zohara`) and a password, which is made at random and hidden until the field's
  eye is pressed. The connection is saved over D-Bus (`AddConnection`, `shell-parts/src/nm_bus.rs`) and brought up with
  `nmcli connection up uuid`: no password is on a command line, and nothing of it is logged. A closed panel keeps no typed
  or shown password.
* **Stay awake**: the tile sends `stay-awake on` or `off` to the compositor's control socket. While held, no screen is
  switched off and there is no idle suspend (not while the screen is locked). The compositor takes it from its own shell
  alone when it started one, drops it when that process ends, and writes `zohara-stay-awake-$WAYLAND_DISPLAY` (`on` or
  `off`), which lights the tile. With no compositor to say so (under Plasma) the tile is not shown.
* **Battery saver**: `powerprofilesctl set power-saver`, back to `balanced`. Only those two names are ever passed.
* **Text size tile**: steps 100, 125, 150, 200 per cent, then 100 again, through the same control request as the slider.
* Shortcuts: none new. Settings: none new in `compositor.toml`; the tile file is the only new file.
* Not done or not checked: the Edit page's drag in a layer-shell panel has not been seen; renaming, a new password and
  removing the hotspot have not been tried against NetworkManager; the icons `video-display-symbolic`,
  `battery-low-symbolic` and `preferences-desktop-font-symbolic` are not checked on this theme; whether GTK's inhibitor
  hotspots need a Wi-Fi device that can make an access point; an enterprise or WEP hidden network cannot be joined here.

Tests: unit tests in `shell-model` (`quick_tiles.rs`: default, rows, file reading, moves, hiding, text steps),
`shell-services` (`tiles.rs`: a missing file; `network.rs`: VPN lines, Wi-Fi connections by UUID, password rules,
generated password and UUID), `shell-parts` (`nm_bus.rs`: the D-Bus settings) and the compositor (`control.rs`,
`idle.rs`: the request and who may make it). VM test 115 (`compositor/vm/tests/115-quick-more.py`: network page, Edit
page, the three tiles, on pretend radios). NOT RUN: test 115 has not been run in a virtual machine.

## Administrator password dialog (polkit agent, D96, step 1)

- The shell the compositor started (`--pictures-on-stdin`) is polkit's authentication agent for the login session
  (`XDG_SESSION_ID`, else this process with its start time). It exports `/org/zohara/shell/polkit/agent` and answers only
  calls from polkit's own unique name. Code: `crates/shell-parts/src/polkit_bus.rs` (bus, helper session),
  `crates/shell-model/src/polkit.rs` (rules, bounds, queue), `crates/shell-surface/src/admin.rs` (dialog),
  `bins/zohara-shell/src/admin_agent.rs` (wiring).
- The password is checked only by polkit's helper: first the socket `/run/polkit/agent-helper.socket` (socket-activated
  in this polkit, 128), else `/usr/lib/polkit-1/polkit-agent-helper-1 <user>`. The socket is written the user name line
  and the cookie line; the started helper has the user as its argument and is written the cookie alone. The shell answers the helper's `PAM_PROMPT_ECHO_OFF` (password) and `PAM_PROMPT_ECHO_ON` (code) questions;
  `SUCCESS` grants, `FAILURE` is a wrong password and the dialog asks again.
- One request is on the screen; up to four wait (`MOST_WAITING`). A request is cancelled by Cancel, Escape ("Not now"),
  CancelAuthentication from polkit, a dead polkit (its name goes away), or a locked screen (`cancel_all`, every 0.5 s).
- Allow does nothing for 0.5 s after a request shows (`ALLOW_WAIT_MS`, a timer checked against a serial).
- The dialog's layer namespace is `zohara-admin`. The compositor leaves it out of pictures and screenshots like the
  screenshot card (`shots.rs`, `LEFT_OUT`), only when the client is the shell we started.
- Session start (`packaging/zohara-session-start`) no longer starts polkit's own agent when the shell is started here.
  The shell starts `/usr/lib/polkit-kde-authentication-agent-1` (or the gnome one) only if its registration is not
  accepted after 10 s. The package keeps `polkit-kde-agent` as the dependency.
- Keys: none new. Escape cancels the request on the screen; Enter in the field is Allow. Tab order is not tested.
- Settings: none. The width of the card is a fixed 440 points (`CARD_WIDTH`), not in `ui-sizes` yet.
- Password handling: the field's text is copied once into a byte vector, the field is emptied, the bytes go to the
  helper's thread and are wiped after the write. The toolkit's own copy of the text is not wiped (a GTK limit).
- Details shows "Asked by" (the program of the process polkit names), then `program`, `command_line` and the rest of
  polkit's details by name; `polkit.*` keys are left out. Text that reverses the reading order is dropped.
- While Allow waits, the field takes no text, so keys meant for another window are dropped.
- While the dialog is on a screen it alone gets the keyboard: open program menus are closed, new ones are refused, and
  no other shell or program surface takes the keys from it. Every change of focus goes through `give_keyboard`, which
  refuses all but the dialog: a window that asks to be active (foreign-toplevel) is not told which keys are held.
- While it is up, other programs' overlay surfaces are neither drawn nor touched (`barred_by_dialog`), so none can put
  other words over it. Our shell's own (the on-screen keyboard) stay.
- "Asked by" is the file the process runs; a process that hides it is "an unknown program". It can still be misled by a
  program that starts another one in its place. A detail that is too long says so and keeps its end.
- VM test: `compositor/vm/tests/121-admin-password.py` (passes). The order of the user and cookie lines was
  checked against the real helper in the build container (no polkitd there, so no grant was tried).


## Notices and tablet mode (D97, step 2)

- **Notices** are cards on the screen in use (the window in use, else the pointer's screen); a new one replaces the one
  shown. Desktop name, Caps Lock, Num Lock, keyboard layout, microphone off or on, keyboard light, touchpad and media.
  Each has a switch in `[notices]` of `compositor.toml` (`desktop`, `caps_lock`, `num_lock`, `layout`, `microphone`,
  `keyboard_light`, `touchpad`, `media`; all true). Volume and the screen's light have none. No notice at the start of the
  session. A title is the player's own text: one line, at most 80 characters, left out on the lock screen.
- **Tablet mode**: `[tablet] mode = "auto"` (libinput's SW_TABLET_MODE switch), `"on"` or `"off"`. The control socket
  takes `tablet on`, `off`, `auto` and `toggle`; what is asked stands until the switch moves or the setting changes. The
  "Tablet" tile of quick settings is drawn when there is a touchscreen (or the mode is on).
- In tablet mode new normal windows open maximised (not dialogs, not windows of a fixed size), title bars are at least 44
  points with 32-point buttons, and the taskbar's and quick settings' buttons at least 48 pixels. When it ends, the windows
  it maximised go back to a size of their own; windows the person maximised stay.
- The on-screen keyboard comes for a touched field as `[keyboard] on_screen = "auto"` already does.
- The built-in keyboard and touchpad are set aside by libinput itself while the switch says folded, never by `on` alone.
  A device libinput does not take for built in (an external one) keeps working.
- A finger held on a taskbar button opens its menu; on a start menu entry it pins or unpins, as a right click does. The
  desktop has no icons of its own, so there is nothing to hold there.
- Code: `compositor/src/session/tablet.rs`, `frame.rs` (`for_touch`), `bins/zohara-shell/src/tablet_css.rs`, `system.rs`.
- Tests: unit tests (compositor, shell). VM test 122 (`compositor/vm/tests/122-notices-tablet.py`) is written and NOT
  RUN. The virtual touchscreen of the tests now draws the Tablet tile as the third of the second row: a test that clicks a
  tile of that row by place may need its number changed.

## Privacy signs (F098)

- The taskbar's status button (quick settings part) shows three small pictures while something uses a sense or the
  screen: a microphone (a program records from a microphone source), a camera (a program of this person holds a
  `/dev/video` device open) and a screen (a program holds a picture session of the compositor, see below). Each one stays
  about two seconds after its last use, so a short screenshot still shows. Its tooltip names the programs.
- Quick settings has a line under the note of the main page naming the same programs (`Microphone: ...`, `Camera: ...`,
  `Screen: ...`); it is there only while one of them is in use.
- Microphone: the recording streams of `pactl`. Which streams count comes from the short listings (stream and source
  numbers); the long listing only gives names, as a property may hold new lines that look like other fields. A stream
  from a monitor (the sound of an output) does not count. No stream is left out for its name: the desktop has no level
  meter of its own, and any program could take the name of one. A meter in another app (Settings) does show the sign.
- Camera: the programs PipeWire feeds from a `v4l2_input.` or `libcamera_input.` node (`pw-link -l`), and the processes
  of this person holding a `/dev/video` device open (another user's need root). When PipeWire names who it feeds, its
  own processes are not listed beside them. A camera used through a portal shows as the portal's program.
- Screen: the compositor writes `zohara-screen-readers-$WAYLAND_DISPLAY` (one name a line) for the programs holding a
  capture session, never the shell's own thumbnails. A name stays two seconds after its last session, as a screenshot's
  session is over long before the shell reads the file again. Print Screen is listed as `Screenshot` (its connection is a
  socket pair of the compositor's own, so its process number is the compositor's).
- A share (see "Screen sharing") is listed here too, under the name of the program that receives it.
- Over a full-screen window (on any screen), or with no always-shown bar that has the status button, a small orange sign
  is shown at the top of the screen on the overlay layer (`shell-surface/src/privacy_dot.rs`). It takes no key or click.
- Names are cleaned by `shell_model::privacy::clean_name` (letters, digits and `-_.+()&:` stay; cut to 40 characters;
  unique; at most 16 programs). A name with nothing left is
  "Program", never dropped. Nothing in them is put in a command or a path.
- The signs are read every second, off the drawing thread, with two seconds' limit on each listing.
- Code: `crates/shell-model/src/privacy.rs` (pure), `crates/shell-services/src/privacy.rs` (readers),
  `crates/shell-parts/src/status.rs` (the pictures and the loop), `crates/shell-surface/src/quick.rs` (the line),
  `compositor/src/session/capture.rs` (`screen_readers`, `readers_text`), `control.rs` (`sync_readers_file`).
- Tests: unit tests in the three crates (cleaning, monitors, the hold, the file). VM test 123
  (`compositor/vm/tests/123-in-use.py`) is written and NOT RUN: it uses `pw-record`, a stand-in device `/dev/video99`
  made with `sudo mknod` in the VM, and a Print picture. It checks the names the shell logs as shown, and saves the
  taskbar as pictures (1230 to 1233): the look of the signs is NOT checked, nor the sign over a full-screen window.
- Limits: nothing shows on the lock screen. Another program's overlay surface can be placed over the signs. In a Plasma
  session there is no screen sign (no readers file). Direct ALSA recording that bypasses PipeWire is not seen.

## Removable drives (F105)

- The taskbar's drive button (`PartSpec::Drives`, kind `drives`) is in the default bar after the notifications. It is
  hidden while no removable drive is there. A click opens a card with each drive: its name (the model, else the label),
  its size, its free room (only once mounted), and two buttons. The card is rebuilt only when the drives change, so a
  passphrase being typed is kept.
- Open mounts the block through UDisks2 with NO options of ours, so UDisks2's own defaults apply (nosuid and nodev are
  among them). A mounted drive's Open only opens its folder in the file manager (`file:` address made by GIO). A locked
  (LUKS) drive shows a password field: the text is taken out and the field cleared before anything is sent, and the
  passphrase is never logged.
- Eject unmounts every file system of the drive, locks any unlocked volume, then powers the drive off; a card reader
  that cannot be powered off has the card ejected, and with neither offered, unmounted is the end. The card and a notice
  then say "Safe to remove: NAME" (the button goes with the last drive, so the notice is what stays). A failure says why:
  a program is using it (`DeviceBusy`), or not allowed.
- An unlocked (LUKS) volume has no drive of its own in UDisks2: it is put with the drive of its locked block
  (`removable::fold_unlocked`).
- A new drive gets a notice (GNotification `Drive connected`) with an Open button whose action is `app.open-drive`
  (target: the block's path, checked by `udisks_bus::is_block_path`) and an Eject button (`app.eject-drive`; target: the
  drive's path, checked by `is_drive_path`; `eject` touches only a drive that is on the card). A locked drive gets no
  Open button: the notice says to use the drive button. The drives that are there at the start give no notice. The Eject
  button on the notice is not tried.
- A disk that is not removable, an optical drive and a block UDisks2 hides are never listed. A drive with any system
  volume (`HintSystem`, `/`, `/home`, `/usr`, `/var`, `/boot`, `/efi`, the live stick's `/run/archiso`, or active swap)
  is not listed at all. Of several volumes the card shows a mounted one, else the largest; Eject takes them all. The
  notice's action and Eject act only on what is listed, as anything on the session bus may call the action.
- Names (model, label) are hostile text: cleaned and bounded to 40 characters, drawn with `set_text`, never as markup or a
  command. In a notice's body, which is read as markup, they are escaped (`removable::notice_text`).
- Code: `crates/shell-model/src/removable.rs` (pure rules, unit tests), `crates/shell-parts/src/udisks_bus.rs` (the bus:
  read, open, eject, parsing tests), `crates/shell-parts/src/drives.rs` (the button, card, notice, poll every 2 s).
- Tests: unit tests in the container. VM test `compositor/vm/tests/124-drives.py` is written and NOT RUN: a
  `scsi_debug` disk with `removable=1` stands in for a stick, and the notice's action is called with gdbus. It checks
  that the shell lists just that one and lets go of it, the mount options and the folder. NOT TESTED: the card's buttons with the pointer (screenshots 1240 to
  1241 are saved to look at), the drive button's place on the bar, a LUKS drive, eject while a file is open, a real stick.
- Limits: the copy of a passphrase that GLib holds for the bus message is freed, not wiped. A preset with no `drives` part
  still gets the button, put after its first status (quick settings) button as the bar is built (`with_drive_button`);
  the saved file is not changed. A preset with neither part has no drive button and no notice.
- Not built: a notice that asks for a passphrase (a notice cannot take one; the card does it), and a Settings page for
  drives.

## Clock card and focus timer (D103)

- A click on the clock (`PartContext::on_clock_click`, set by `SurfaceManager::set_clock_card`) opens the card: a
  full-screen layer window with the card in the middle (`shell-surface/src/clock_card.rs`, the picker pattern). The
  second click outside it, or Escape, closes it. The old GTK popover calendar is gone.
- Month: today is marked, the day under the cursor is ringed. Keys: Left and Right move the day one, Up and Down a week,
  Page Up and Page Down a month, Home goes to today, Escape closes. The `<` and `>` buttons and the wheel change the
  month one at a time (touchpad steps add up). `Today` puts the cursor back. A click on a day puts the cursor there.
  The keys do not act while the typed length field has the focus.
- Week numbers (ISO 8601, `Week numbers: on/off` button): the week of each row's Thursday. First day (`First day:`
  button cycles from the locale through Monday, Sunday and Saturday): the locale's own, asked of
  `locale first_weekday week-1stday` once; only if that fails, the territory through a short list in
  `calendar::territory_start`. Day and month names are the locale's (GLib's `%a`, `%B`).
- Saved choices: `~/.local/state/zohara/clock-card` (`weeks=0|1`, `first=locale|monday|sunday|saturday`).
- Focus timer: 15, 25 and 45 minutes, or a typed length from 1 to 240 minutes (Enter or Start). While it runs the
  lengths are off and `Stop` ends it. The clock shows the minutes left, rounded up: beside its time, and under it on a
  side bar.
- Limits: the run does not count while the computer is asleep (the monotonic clock stops); if do not disturb was on by
  hand before the run, the end notice is kept in the list and not popped up.
- Do not disturb: a run writes the person's own "on" file (`~/.local/state/zohara/do-not-disturb`) through
  `system::set_quiet_hand`, which leaves the automatic state (schedule, full screen) untouched. If do not disturb was on
  by the hand before the run, the run leaves it on; otherwise the file is removed at the end.
- The end: a notice `Focus time is over` (GNotification, id `focus-timer`) and the file is removed. The 1-second timer
  in the card does the end; a run that ends while the shell is not running is told when the shell starts again.
- Time: a run is timed on `Instant` (monotonic), so a time-zone or clock change does not move it. The file
  `~/.local/state/zohara/focus-timer` holds `length`, `started` (Unix seconds) and `hand`; after a restart the time
  since `started` is counted on the wall clock (a clock set back adds no time, a clock set forward takes time away).
- The file is read only up to 256 bytes; a file that is not understood is removed.
- Test: `compositor/vm/tests/125-clock-card.py`, written and NOT RUN. Its four card points (length field, typed Start,
  15 minute button, Stop) are guesses: look at `1254-card.png` and move them when a timer check misses.
- NOT TESTED: the week and first-day buttons, the look of the card on a real preset, the minutes text on the clock with a
  real run, a restart during a run, a clock change during a run, midnight (the cursor's today is read when the card
  opens), locale names other than English.

## Taskbar: running marks, Task View button, bar menu (Lane D, D1)

What it does:

- **Running pill** on a task button that has a window: a short bar on the screen-edge side of the button, 6 by 3 points,
  16 by 3 for the window in use (`task_mark::run_size`); a vertical bar turns it (3 by 6, 3 by 16). The progress line
  moves above it on a bottom bar. A pinned program that is not running has no pill (its button is made by `pin_button`,
  which has no mark). A group button shows one pill, long when one of its windows is in use. Which window is in use is
  part of what the list is redrawn for (`Made` in shell-parts and the window signature in `main.rs`): without it the
  long pill never moved.
- **Style classes** on the same buttons: `zohara-task-running`, `zohara-task-active`, `zohara-task-grouped`, chosen by
  `task_mark::task_classes`. The pill's colour is the bar's accent (`zohara-task-run` in `bar_css`).
- **Task View** is a new part, `PartSpec::TaskView` (`type = "task-view"`), built by `build_task_view` in shell-parts. It
  shows the grid icon, tooltip `Task view (Super+W)`, and a click sends `overview toggle` to the compositor. The shell
  adds it after the start button of the first bar that has one, to a saved preset that has none
  (`preset::with_task_view`, run next to `with_drive_button` when the bars are built). A preset that places it itself is
  left as it is. The built-in bar in `bins/zohara-shell/src/main.rs` has it after the start button too.
- **Control line** `overview toggle` (compositor `control.rs`, `Request::Overview`): runs `toggle_overview` as Super+W
  does. Nothing happens while the screen is locked. Shell side: `shell_services::control::overview_toggle`.
- **Bar menu** (`shell-surface/src/bar_menu.rs`): a right click, or a finger held on the bar's own background or on a
  spacer (`zohara-part-spacer`), opens a popover with Task manager (only if installed), Show desktop, Run a command and
  Settings (only if installed). Show desktop calls the compositor's show-desktop toggle; the others send the events the
  power menu uses (`tasks:open`, `run:open`, `settings:open`), which `main.rs` now routes through `system::menu_event`
  outside test mode (`bar_cb`). While the menu is open the bar is held (`held`). It does not open while the screen is
  locked (`shell_services::control::locked`). A press on a button or another part keeps that part's own menu: the
  right-click gesture checks what is under the pointer (`content.pick`). When it closes with the pointer off an
  auto-hiding bar, the bar is hidden 250 ms later (it gets no "leave" for that). The menu holds the content box and the
  hide hook weakly: a strong hold kept every torn-down bar, and its timers, alive.
- A finger hold is `GestureLongPress` with `set_delay_factor(1.2)`: about 600 ms when GTK's `gtk-long-press-time` is
  its usual 500 ms. A mouse button held down is not a long press here.

Where the code is: `crates/shell-model/src/preset.rs` (part, name, `with_task_view`), `crates/preset/src/lib.rs` (the
validation list), `crates/shell-model/src/lib.rs` (default preset and its test), `crates/shell-parts/src/task_mark.rs`
(pill, classes), `crates/shell-parts/src/lib.rs` (Task View button, `PartContext::edge`, the pill calls in the task list and
group), `crates/shell-services/src/control.rs`, `crates/shell-surface/src/bar.rs` (migration, CSS, `edge`, the menu),
`crates/shell-surface/src/bar_menu.rs`, `bins/zohara-shell/src/main.rs` (the bar's event callback and the default bar),
`compositor/src/session/control.rs`.

Unit tests (container, `cargo test` for notifications, preset, shell-parts, shell-surface, shell-model, shell-services,
zohara-shell: all pass, no warnings; compositor `--features drm,nested`: 491 pass): the migration adds the button once,
after the start button, never on a bar without one; `task-view` is a part name and round-trips; run sizes and the
vertical turn; pill edge alignment; task classes; menu entries in order and only the installed ones; the events are
known to the power menu; `overview toggle` parses, and extra words or the bare word are refused.

Settings: nothing new in a file. The Task View button and the pills follow the bar's accent. The part is `task-view` in
a preset's `part` list. Known gap: a saved preset with no `task-view` gets one at the next start, as the drives button
does, so there is no way yet to keep it off the bar; a preset that places it itself keeps its place.

GTK tests (Xvfb): `task_marks_gtk` checks that the long pill follows the window in use and its size (6x3, 16x3);
`shell-surface/tests/bar_menu_gtk.rs` checks that a torn-down bar with the menu is let go of.

VM test: `compositor/vm/tests/138-bar-marks-view-menu.py`, run in the VM on 2026-12-25: 9/9. Tests 27, 29, 50, 53, 54,
72, 78, 94, 99, 102, 108, 122 and 123 passed with the bar places as they are (34 for the button plus the bar's spacing
of 8, so 42 to the right of before).

NOT TESTED / NOT DONE:
- A finger hold (600 ms) is not tested by any run, and the delay depends on the desktop's `gtk-long-press-time`.
- The Task manager and Settings entries are seen in the menu's picture but never pressed.
- A pinned program that is not running (no pill), the vertical bar's pills, the bar staying shown while the menu is open,
  Escape in the menu, the overview by the keyboard, the lock screen.
- Seen in test 94's picture, not changed: on a button that asks for attention and is in use, the pill merges with the
  attention underline.

## Launch feedback: spinner, single window, repeat guard (Lane D, D2)

What it does:

- **Spinner while a program starts.** A program started from the Start menu, a pin, or `zohara-shell --taskbar N`
  (Super+Alt+N) shows a spinner on its pin, or, when no pin's button stands for it (not pinned, or already running), a
  button of its own at the end of the task list with the tooltip `Starting <name>`. The spinner is a `Spinner` in a corner of the icon (`with_spinner`, `show_waiting`
  in `shell-parts/src/lib.rs`); it is stopped when it is hidden or its button goes, so it does not redraw when idle.
- **The wait ends** when a new window of the program shows: a window that was there before the start does not count
  (`Launch::seen`). Matching is the desktop id, the `StartupWMClass`, or the same last dotted part (`firefox` and
  `org.mozilla.firefox`). If no window comes, the feedback ends silently after 10 s.
- **A failed start** (the program cannot be launched) shows no spinner and waits for nothing.
- **Repeat guard.** A plain start of a program within 3 s of its last start is ignored (`Outcome::Ignored`).
- **Single window.** A program whose `.desktop` entry says `SingleMainWindow=true` or `X-GNOME-SingleWindow=true` is not
  started again when it has a window: a plain start brings that window forward (restored, its desktop shown) and starts
  nothing (`Outcome::Shown`). `StartupWMClass` is read for the matching. For bringing forward the match is stricter than
  for ending the wait (`Matcher::owns`): `org.gnome.Settings` and `org.zohara.Settings` are two programs.
- **The wrapper** `WithSizes` in `bins/zohara-shell/src/sizes_entry.rs` must forward `window_hint`, `actions` and
  `launch_action`; it forwarded none, so in the real shell the single-window rule and the desktop actions did nothing.
- **Always a new one:** the task menu's New window, a middle click and a Shift+click on a button (`task_menu.rs`) are
  fresh starts: they skip the single-window check and the repeat guard, and still show the spinner. So is a Shift+click
  on a program in the Start menu (`start_menu.rs`, read from the seat's modifiers).
- Desktop actions (`launch_action`) and the Desktop sizes entry are not tracked by this feedback.

Where the code is:

- `crates/shell-model/src/launching.rs`: pure state. `Matcher`, `Launching` (`note`, `settle`, `repeats`, `pending`),
  `find_window`. Times are milliseconds given by the caller. `WAIT_MS` 10 000, `REPEAT_MS` 3 000.
- `crates/shell-parts/src/launch.rs`: the one entry point, `start(apps, id, fresh)` and `pending(windows)`. The state is
  thread-local, on the GTK thread, like the bus helpers; `install(windows, activate)` is called once by `main.rs` with
  the compositor snapshot and `WindowAction::Activate`.
- `crates/shell-adapter/src/lib.rs`: `WindowHint { single, wm_class }` and `AppsService::window_hint` (default `None`).
- `crates/shell-services/src/apps.rs`: the three keys are read into the cached entry. `window_hint` re-reads the entries
  when the program is not in the cache, so a program installed since the shell started is known on its first start.
- Callers: `shell-parts/src/lib.rs` (pin click, spinner and placeholder buttons, the list's sync), `task_menu.rs` (fresh
  starts, New window), `start_menu.rs` (`launch_app` and the app buttons), `bins/zohara-shell/src/main.rs` (Super+Alt+N
  and the `install` call).

Settings: nothing new in a file. The waits (10 s, 3 s) are constants in `shell-model/src/launching.rs`.

Unit tests (container, `cargo test -p notifications -p preset -p shell-parts -p shell-surface -p shell-model
-p shell-services -p zohara-shell`: all pass, no warnings): the matcher (id, class, last part), a new window ends a
launch and an old one does not, the 10 s wait, the 3 s repeat, several launches at once, the window search, the start
outcomes (plain, repeat, fresh, single shown, single without a window, a refused start), and the three desktop-entry
keys. The six GTK tests of `shell-parts/tests` (all_apps, pinned, start_sum, task_groups, task_marks, task_menu) pass
under Xvfb (`GDK_BACKEND=x11 GSK_RENDERER=cairo GTK_A11Y=none xvfb-run -a cargo test -p shell-parts -- --ignored`).
The two bus tests (`bluez_bus`, `launcher_bus`) and `tray_gtk` fail in the container only because it has no
machine-id; they never reach this code.

VM test: `compositor/vm/tests/139-launch-feedback.py`, run in the VM on 2026-12-25: 12/12. The run found two faults,
now fixed: Enter on a search result's cell did nothing (the cell takes the Tab stop, not the button), and the spinner
hung below the icon onto the running pill.

NOT TESTED / NOT DONE:
- The placeholder button (a program that is not pinned) was not looked at.
- Activation on another desktop: `WindowAction::Activate` restores a minimised window (`focus_window`), but the desktop
  switch on activation is not checked here (compositor `workspaces.rs`, Activate).
- Middle click and Shift+click on a pin (they go through the task menu's gesture, not run); a program with a
  `Terminal=true` entry (its window's app id is the terminal's, so the feedback may end at the 10 s limit).
- The repeat guard is by desktop id: two different entries of one program are not told apart.
- The feedback is not written to the events log: the test reads the shell's own `taskbar:N:launch` line and the
  Start menu's `launched:` line, not the spinner.

## Sign out, restart and shut down wait for the programs (Lane D, D3)

What it does:

- **Asks first.** Sign out, Restart and Shut down (power menu, Super+X, or the start menu) are confirmed as before. After
  the confirmation every open window is asked to close (`WindowAction::Close`), including minimised windows and those on
  other desktops. The shell's own windows are not asked.
- **If none is left,** the action runs at once, as it did before. A window opened during the wait is NOT asked to close
  (it is usually the program's own Save question, which a close would answer with Cancel); it is listed and waited for.
- **Five seconds.** If all windows are gone within 5 s, the action runs and no card is shown. Otherwise a card in the
  bottom right corner lists up to 8 window titles, then `and N more`, with the buttons `Go back` (it has the focus;
  Escape does the same) and `<Sign out|Restart|Shut down> anyway`.
- **The card has no backdrop and no exclusive keyboard**: it is a layer surface anchored to the corner only, on demand, so
  a program's own Save question can be answered. When the last window closes, the action runs by itself.
- **Go back** drops the request. Nothing runs, and no timer is left. Windows already asked to close are left as they are.
- **Anyway** runs the action at once. The shell never kills a program and never forces the action on a timer.
- **A second request** while the card is up only replaces the action (the card's button text changes).
- **Not changed:** Sleep, Lock and the lock screen's power buttons still act at once. If the window list cannot be read,
  the action runs at once as it did before.

Where the code is:

- `crates/shell-model/src/session_end.rs`: pure state. `SessionEnd::request`, `tick`, `go_back`, `anyway`; `Step` says
  what to close, what card to show and what to run. `list_titles` and `clean_title` (control and bidi marks removed,
  spaces made one, empty becomes `Untitled program`).
- `crates/shell-surface/src/session_end.rs`: the card, `SessionEndCard::new`, `show`, `hide`. Layer `Overlay` (the top
  layer is hidden under a full-screen window and is not given the keyboard on sight), namespace
  `zohara-session-end`, anchored to the bottom and right edges with 16 px margins, `KeyboardMode::OnDemand`.
- `bins/zohara-shell/src/sign_out.rs`: the GTK side. The state and the card are thread-local on the GTK thread, like the
  launch feedback. `install(windows, close, card)` is called once from `main.rs`. A glib timer looks at the windows every
  250 ms while a request waits and stops when none does.
- `bins/zohara-shell/src/system.rs`: `menu_event` sends `logout`, `restart` and `shutdown` to `sign_out::request` (only when
  the command exists, so a Sign out with no session id still just logs). `run_power` is the old command, unchanged.
  `main.rs` is wired only with the card (which follows a changed preset's look) and the `install` call; the three power
  callbacks all go through `menu_event`.

Settings (constants, no file): `WAIT_MS` 5 000 and `LISTED` 8 in `shell-model/src/session_end.rs`; `TITLE_CHARS` 80 in the
same file; the look interval `LOOK_EVERY` 250 ms in `bins/zohara-shell/src/sign_out.rs`; the card's width 300 px and
title width 40 characters in `shell-surface/src/session_end.rs`; the corner margin 16 px in the same file.

Unit tests (container, `cargo test -p notifications -p preset -p shell-parts -p shell-surface -p shell-model -p shell-services -p zohara-shell`: all pass, 0 failed, no warnings; the twelve `session_end` tests among them): no window runs at once; windows that close
in time run without a card; a window still open after 5 s shows the card once; a later close refreshes the card and the
last one runs the action; a Save question that opens during the wait is left alone; a second request replaces the action; Go back drops
the request; anyway runs and ends it; the list keeps eight and counts the rest; control and bidi marks and long titles;
the action words. The GTK card and `sign_out.rs` have no unit tests: they are checked by the VM test only.

VM test: `compositor/vm/tests/140-sign-out.py`, with `compositor/vm/guest/unsaved.py` (a window that refuses every close;
Ctrl+D or SIGUSR1 discards). The test reads the shell's PATH before it shuts anything down, and uses stand-in `systemctl`
and `loginctl` first on the session's PATH; they only append to `/tmp/wmtest/power.log`. Three fresh sessions: two normal
windows close and poweroff runs; the card waits for an unsaved window, Go back runs nothing, a second Shut down and a
discard run poweroff; Shut down anyway runs poweroff at once with the window still open. Run in the VM on 2026-12-25:
16/16. From its pictures the card got a transparent window (square corners showed around it) and a ring on the focused
button.

NOT TESTED / NOT DONE:
- A real sign-out, restart or shutdown: only the stand-ins run. The test must never run the real commands on the VM.
- Sleep and Lock: they were not run here; they must still act at once (they never reach `sign_out`).
- A program's own Save question on the card: only the unsaved stand-in is tried.
- A window that refuses while the card lists more than eight titles.
- Only the three power actions wait. A lock, a logout from the lock screen and the lock screen's power buttons are unchanged.

## Window switcher thumbnails (Lane C, C1: D110)

- Settings: `[windows] switcher = "thumbnails"` (default) or `"list"` (the rows as before); `switcher_peek = true`
  (default; `false` turns the peek off). A value that is not one of these is refused when the file is read
  (`config.rs`, `SwitcherLook`, and the test in `config.rs`).
- Layout (`frame/switcher_grid.rs`, `layout()`): a cell is a title band of 28 points over a picture box of 240 by 150;
  the picture is fitted in the box, never larger than the window. Columns fill 90% of the screen's width less a 16
  point margin, 12 points between cells, at most three rows; the rows scroll with the choice. A screen too small
  shrinks every cell by 0.9 steps (down to 0.3). The panel is centred on the screen the switcher opened on.
- Look: the chosen cell has a 3 point accent frame. A window with a program icon shows it at the title's left; without
  one, a letter on a disc (`overview::paint_badge`). A minimised window is a card with its icon in the middle and no
  picture. A window kept out of captures has no title, icon or picture in a capture.
- Keys: Tab and the arrows Right and Left go to the next and previous window (wrapping). Up and Down move a row in the
  same column; from the top or bottom they go to the other end of that column (`move_choice`). In the list the arrows
  keep their old meaning (Up as previous, Down as next). Delete, Escape and Return behave as before. A click or a
  finger tap on a row or a cell chooses it (`switcher_press`, also from `switcher_touch`).
  `SwitcherKey` has the new `Up` and `Down`; `displays.rs` and `layouts.rs` take them as Previous and Next.
- Peek (`switcher.rs`, `arm_peek`): each move of the choice starts a rest (`Rest`, a counter); a timer of 500 ms
  peeks only if its rest is still the current one. The peek sets `State::peek` (the same as the taskbar's peek, so the
  other windows are drawn at `PEEK_ALPHA`, 0.25) and sets `Switcher::peeking`. The window it rests on is drawn in
  front of the others in `render/desktop.rs` (`Switcher::peeked`): the stacking, the focus and the order of the
  windows do not change. Keys pressed and let go while it shows leave it on (`input.rs` clears `State::peek` on a
  press or key only when the switcher is not peeking). A move, a close, a window that goes away, Return and Escape each let the peek go. A minimised
  window is never peeked at. The peek is only for the thumbnails, and only with the setting on. The list and snap
  assist use the rows. Alt+` (the program's own windows) uses the same grid as Alt+Tab.
- Snap assist always has the rows. The displays and layouts panels keep their rows.
- Shared code: `overview.rs` makes `small_window` `pub(super)`; `frame.rs` has the new module; `config.rs` has the new
  settings and their tests; `render/desktop.rs` orders the peeked window first.
- Tests: unit tests in the container (`cargo test -p` compositor with `--features drm,nested`, 501 passed):
  `switcher_grid::tests` (every cell on the screen and none overlap, for 1, 5, 12 and 40 windows at 1280x800,
  1366x768, 800x600 and a turned 768x1280; a cell no larger than its picture; the choice always in view; the
  wrap-round and the column moves; a point on a cell, the panel's edge or outside; the scroll follows the choice),
  `switcher::tests::only_the_last_rest_is_wanted`, and the config tests.
- VM: `compositor/vm/tests/135-switcher-pictures.py`, run in the VM (9/9, 2026-12-25). Tests 64 and 76 now write
  `switcher = "list"` to the test config (and remove it at the end) because they check the rows.
- NOT PROVEN: the peek on a screen (the test takes its pictures after the half second, so the dimming and the raise are
  not checked by a picture); the colours of the cells (the test programs are all the same grey); a real touch screen;
  a second screen; the minimised card; the 0.3 limit on a tiny screen; the grid with the text size changed (the title
  band is fixed at 28 points; only the label's text grows with the text size setting).

## Desktop menu and the lock screen's eye (Lane C, C2: D111)

- Settings: `[windows] desktop_menu = true` (default; `false` turns the menu off). `[lock] reveal = false` (default;
  `true` adds the eye). Both are read in `config.rs` (`Windows::desktop_menu`, `Lock::reveal`) and the eye reaches the
  lock program through `zohara-lock-settings` (`reveal on|off`, `lock_settings.rs`, written by `control.rs`). A value
  that is not yes or no is refused when the file is read.
- Desktop menu (`frame/desktop_menu.rs`, `DesktopMenus` in `State::desktop_menu`): opens when a right button goes down
  and comes up on bare wallpaper (`State::hit` is none there), with nothing else open and not locked. It also opens for
  one finger held on bare wallpaper for 600 ms (`desktop_hold_start`, a calloop timer; the hold ends on lift, on a
  move of 10 points or more (`moved_away`, max-norm, as the title bar's drag does) and on any other finger or touch
  cancel). Entries: Open files, Terminal, Run a command, Overview, Change wallpaper, Displays, Keyboard shortcuts,
  Settings (only when `zohara-settings` is on the PATH; `on_path` is now `pub(crate)`), Lock. Each runs the shortcut's `Action` through `act` (Settings spawns the
  program). Same rows and size as the window menu (`draw_rows` from the switcher; `placed`, `row_at`, `step` are
  `pub(super)` in `menu.rs`).
- Input: the menu takes the pointer's and fingers' presses on it (rows chosen on release, as the window menu does);
  a press outside it closes it and is not passed on (no click, no focus). While it is open `surface_under` gives no
  program the pointer, and the keys are its own (Up, Down, Tab, Enter, Space, Escape: `MenuKey`). Alt+Space or another
  shortcut closes it first, as the window menu does. `hover.rs` and `gesture_hands.rs` treat it as a menu. It goes
  when any other panel opens (`check_desktop_menu`: Alt+Tab, the overview, the displays panel), with a corner's action
  or Super let go alone, and at once when the screen locks (`let_go_of_everything`).
- With every window minimised a press on empty ground brings the last one back (`focus_ground`). A right press does
  not while the menu is on, or the menu could not be asked for after Super+D. A finger held there still brings the
  window back when it lands, and the menu then opens over it.
- Capture: `capture.rs` `can_picture` refuses protocol captures of a screen while locked (a revealed password must not
  be capturable). The compositor's own screenshots already refused while locked (`shots.rs`). A picture asked for just
  before the lock is failed when its screen is next drawn (`drm.rs`, `take_pictures`).
- Lock eye (`lock/src/reveal.rs`, `layout.rs`, `draw.rs`, `main.rs`, `pointing.rs`, `keyboard.rs`, `entry.rs`):
  - The eye is `Layout::eye`: the right 52 points of the field (at least 44 points square, as tall as the field),
    inside it, 4 points from its right edge. Offered only when the setting is on and something is typed
    (`Extras::reveal`). `Target::Reveal` is checked before the field, so a tap on the eye never brings the keyboard.
  - Held with the left button (pointer press until the release, `pointer_pressed` / `pointer_released`) or with a
    finger (its `Down` and `Up`, by the finger's id, `touch_down` / `touch_up`), or toggled with Alt+F8 (`Keyboard`
    now reads Alt into `Pressed::alt`). `Reveal::held()` is any of those.
  - Shown: the last characters that fit left of the eye, drawn from the password's bytes borrowed through
    `Entry::password()` and cut with `last_that_fits`, which returns a part of the text and never a copy. The dots are
    laid out by `dot_row`: they are where they always were unless the row would reach the eye (more than about 20
    characters), and then they are drawn closer and smaller, still centred.
  - Ends: 10 s of the wall clock after the characters were first shown (`MOST_SHOWN`, checked by the one-second clock
    timer; time asleep counts), on Enter, Escape, any answer from the password check (a wrong one included), when the
    field empties, when the keyboard leaves the lock surface, when a touch is taken back and when the pointer leaves
    while holding (`Reveal::hide`, `end`). Held or toggled again after an end, they show again for a new 10 seconds.
  - Screens off (the idle timer, or a program turning a screen off): the compositor takes the keyboard from the lock
    surface for a moment (`lock.rs`, `hide_shown_password`) and `sync_lock` gives it back; the lock program hides the
    characters when it leaves. Moving the pointer to another screen moves the keyboard too, and so also hides them.
    Not covered: a lid that darkens the panel by the screen layout (only the 10 seconds end it).
  - Alt+F8 does not repeat while held. Not checked on a real screen.
- Tests: unit tests in the container. Compositor: `cargo test -j 4 --features drm,nested` gives 501 passed, 0 failed,
  46 ignored (the 4 new are in `frame::desktop_menu::tests`; the settings lines in `config.rs` and `lock_settings.rs`).
  Lock crate: `cargo test -j 4 -p zohara-lock` gives 87 passed (`reveal::tests`, `layout::tests` for the eye and the
  dots, `draw::tests::the_characters_shown_are_the_longest_end_that_fits`, `lock_settings` round trip).
- VM: `compositor/vm/tests/136-desktop-menu-reveal.py`, run in the VM (11/11, 2026-12-25). It checks the menu on a right click and a
  finger hold, Terminal opening foot, a right click on a window's body opening no desktop menu, the eye (the field
  changes while held, and the dots return), a capture while locked failing, and the password of test 21 unlocking.
- NOT PROVEN: the
  Settings entry (it shows in the VM, but is not clicked); Displays and Run; Overview, Change wallpaper and Keyboard
  shortcuts (added later; VM test 160 clicks the last three and passes); a second screen; a real touch screen; the eye on a
  screen that is turned or scaled other than 1; the 10 s limit on a screen (its state is unit tested only); the eye
  when the screens go off (wired, not tried); the lock's Escape hiding the eye in a VM.
- Known doubt: an outside press with the menu open is consumed (`button_at_pointer` returns before the pointer sees
  it), and a touch that lands outside is consumed before `touch.down`. The later release or up reaches Smithay without
  its press; this is not checked in the VM.

## Notification cards: pointer holds and the click that brings a program forward (Lane C, C3: D112)

- Scope: this is the shell's notification cards (`crates/shell-surface/src/notifications.rs`), the store and the
  matching (`crates/notifications`), and one hook in `bins/zohara-shell/src/main.rs`. The compositor is not changed.
- Holds (`NotificationsUi::rest`, `Grip::Pointer` and `Grip::Press`): a pointer over a card (motion enter and leave) and
  a press on it (the card's click gesture, cancelled when a child such as a button takes the press) each hold the
  card's time through `Center::hold`. The time runs again only when neither is on the card any more, and then
  `let_go` applies the same busy rule as before: a reply being typed, the settings open, or the card expanded keep it
  held. The store's `release` starts the full time again from the moment of release (`store.rs`).
- A finger held on a card for 600 ms or more was resting on it: lifting it is not a click (`is_click`). A mouse button
  is a click however long it was down.
- Redraw: a full redraw of the cards (not the in-place update) lets go of every pointer and press hold first, so none
  sticks. After it the card under the pointer is not held again until the pointer moves and GTK says it entered.
- Click (`card()`, the `GestureClick`): a click or tap that is not on a link, a button, the reply box or a switch.
  - A card with a default action still sends `ActionInvoked 'default'` through `Center::invoke`, as before.
  - Then the window: `NotificationsUi::bring_forward` calls the hook set with `set_on_program`, with the card's
    `desktop-entry` and program name. The shell's hook (`main.rs`) reads the compositor's window list and activates
    the match with `WindowAction::Activate`, which already restores a minimised window and switches the desktop.
  - With no default action: the card is dismissed only if a window was found, and never if the card is resident.
  - Not for the shell's own cards (`Notification::sender` is empty for them), and not while the screen is locked.
    Nothing is ever started by a click.
- Matching (`notifications::window_for`, `crates/notifications/src/sender.rs`): three steps in order, and within a step
  the most recent window wins. (1) the `desktop-entry` equals the window's app_id, ignoring case and `.desktop`;
  (2) their last dot-separated parts are equal (`org.gnome.Nautilus` and `nautilus`); (3) the program's name equals the
  app_id or its last part. An empty name never matches. "Most recent" is the last one in the adapter's window list,
  which keeps the order the windows appeared in; it is not the order they were last used.
- Store: `Notification` keeps `desktop_entry` (cleaned with the app name's limit). Nothing else in the store changed.
- Tests: unit tests in the container. `notifications`: `cargo test -p notifications` gives 56 passed and 3 in `bus`
  (the new ones: `sender::tests` (seven: the entry, the last part, the program name, no match, empty names, an earlier
  step beating a later window, the most recent match), `store` `a_hover_hold_restarts_the_full_time_and_a_gone_id_is_harmless`
  and `the_desktop_entry_is_kept_on_the_notification`).
- The shell crates build and pass as they are: preset 52, shell-model 220, shell-parts 56 (2 ignored),
  shell-services 98, shell-surface 28 (1 ignored), zohara-shell 14. An earlier note here said `shell-surface` did not
  compile. That was a stale build of another worktree's `shell-model` in the shared target directory (cargo compares
  file times, not worktrees): `touch` the sources of your copy before testing in a shared target directory.
- VM: `compositor/vm/tests/137-toast-hover-click.py`, run in the VM on 2026-12-25: 17/17 (three runs). It found that a finger
  lifted from a card left the card held for ever (GTK says a finger entered, never that it left); fixed. It checks: a pointer resting on a five second
  pop-up keeps it, and leaving gives it five seconds again; the same with one finger held and lifted; a card with
  `desktop-entry = sixty` brings the minimised SIXTY (on desktop 2) forward, is active, and its card goes
  (NotificationClosed with reason 2, read from `dbus-monitor`); a card with a default action gets ActionInvoked
  'default' (`notify-send -w -A` prints the key) and brings the window forward; a card with no matching window stays
  and dismisses nothing; no panic in the journal.
- NOT PROVEN: all of the VM checks above; that desktop 2 is shown after the click (the test reads only the window's
  `active`); the card's look under the pointer; a touch screen (a finger only through `finger.py`); a resident card;
  the shell's own cards (the screenshot card) with a default action; a card on the open list; a card under the lock
  (hidden cards have no hover or click controllers, so they neither hold nor forward); a second screen; the hold being
  lost on a redraw while the pointer stays on the card.
- Doubts: a redraw drops the pointer's hold (see above), so a card under a resting pointer can time out after a redraw
  until the pointer moves again. "Most recent" is read as "most recently appeared". Dismissal after a default action is
  unchanged (`invoke` dismisses a card that is not resident): with a default action the card goes as before, whether
  or not a window was found.

## Dimming, idle lock and software light (lane A, A1, D104)

- Settings in `[power]`: `dim_before_off = 15` (seconds; 0 never; 3 to 600, and it acts only when `screen_off_after`
  is at least twice it), `lock_when_idle = true`, `lock_delay = 30` (0 to 3600). Out-of-range values are refused with
  the key named. Defaults: a screen off at 600 s is dimmed from 585 s, and locked 30 s after it went off.
- Dim: the last `dim_before_off` seconds before the screens go off, every screen is covered with black at 50 %. Nothing
  dims while `kept_awake()` (a film, a held stay-awake, a fullscreen window that keeps the screen on, or a program's
  idle inhibit). Any key, pointer movement, button or touch clears it at once; that input still does its normal job.
  It comes over 200 ms (at once with animations off) and stays past `screen_off_after` until the screens are really off:
  the off timer looks once a second, and the screens must not light up in full just before. The dim is `dim::idle_dim`,
  the lock's timing `dim::phase`; both pure.
- Lock: only when the screens went off by idle time (`idle.screens_off`; a program or a shut lid does not arm it). One
  `start_locker()` per idle period (`idle.locked_this_period`, cleared by any input). It never calls
  `lock_without_program()`: if no lock program starts, the session stays unlocked. A session in a window on another
  desktop does not lock by itself: that desktop does.
- Software light: `control` request `screen-dim up`, `screen-dim down` or `screen-dim N` (N from 20 to 100; a step is
  10, clamped to 20..100). Anything else is refused. Starts at 100 and is never saved. The cover is
  `1 - (1 - idle) * (1 - (100 - N) / 100)`, so it applies on the lock screen too.
- The cover: one solid element in front of the scene, in `render.rs` (`draw` wraps `draw_scene`), with a stable id kept
  in `Idle` and a commit counter from its alpha, so an idle, unchanged screen is not drawn again. Captures and
  screenshots are never covered.
- State file: `zohara-screen-dim` (the percent and a newline), written only when it changes. The shell reads it with
  `shell_services::control::screen_dim_percent()` (20 to 100 only).
- Shell: with no backlight (`system::has_backlight()`, which honours `ZOHARA_BACKLIGHT_DIR` as the brightness code does)
  the brightness keys send `screen-dim up|down` and show the step predicted by `control::screen_dim_step` (the same
  rule as the compositor's `dim::next`; a key read from the file one step late shows one step late). The quick settings
  brightness slider shows and sets the software light; a backlight keeps the old path.
- Unit tests: `compositor/src/session/dim.rs` (phase table, the 2x rule, lock off, kept awake, ask parsing, steps,
  alpha), `config.rs` (defaults, out-of-range by name), `control.rs` (request parsing), shell-services
  `screen_dim_tests`.
- VM test: `compositor/vm/tests/129-idle-lock-dim.py`, run in the VM (13/13, 2026-12-25). It covers the dim at about half, the wake
  by a move, a key at 14 s with no lock, the lock 4 s after the screens went off, then the software light from 100 to a
  floor of 20 with the control socket, and a grim capture kept at full white.
- Not proven: the brightness keys through the shell in the VM (the test sends the same control line), the quick settings
  slider's look, a real panel, a real backlight, the look of the dim and its fade, and the lock screen's pixels after a
  dim.
- The VM has no backlight, so quick settings now has a brightness row there. Tests 86 and 100 click by place: they set
  `ZOHARA_BACKLIGHT_DIR` to a folder whose light says nothing, which shows no row at all. Test 18 was read against the
  lock default: its longest dark stretch is well under the 30 s.
- An account whose password is disabled (`passwd -S` says `L`) is not locked by idle time: nobody could get back in. Asked
  once, when the session starts.
- An account with no password (`passwd -S` says `NP`): the field says "Press Enter or tap here", and Enter alone or a press
  on the field is sent to the system's password check, which still decides. For every other account Enter with nothing
  typed is not sent, because it would count as a wrong try. Test 141.
  After a refusal the account is asked about again, so that a password set while the screen was locked costs one
  wrong try at most (not VM-tested).

## Power button, lid and logind blocks (lane A, A2, D105)

- Settings in `[power]`: `power_button = "sleep"` (or `"hibernate"`, `"menu"` for the power menu, `"lock"`, `"shutdown"`, `"nothing"`),
  `lid_close = "sleep"` (or `"lock"`, `"nothing"`). Unknown words are refused with the key named. `lid_close` wins when it
  is written; otherwise the old `suspend_on_lid_close = false` means `"nothing"` (`Power::lid()`, `config.rs`).
- Shortcut `power-button`, usual key `XF86PowerOff`, allowed while locked. What it does is one pure function,
  `power_keys::button_effect(choice, locked, woke)`: while locked only `sleep` and `hibernate` act; a press that lit screens which were
  off only wakes them (`idle.woke`, set by `someone_is_here`, which runs before the key is read). Presses during a sleep
  and for 3 s after a wake are dropped, so the press that woke the machine does not send it back to sleep.
- The physical `XF86PowerOff` key passes no filter and no panel: it skips slow, bounce and sticky keys (`keys_help.rs`;
  a power button is down for a moment only), and is taken before shortcut inhibitors, the switcher, the displays panel,
  the choosers and held modifiers (`input.rs`). With logind held off, a press lost on the way would do nothing at all.
- logind blocks (`sleep.rs`): `handle-power-key` is held always while this console is in front, `handle-lid-switch`
  only when `lid_close` is not `"sleep"`. They are asked for one at a time from `sync_blocks()`, which runs once a
  second from `watch_idle`; a refused block is logged once and not asked again until this console is in front again.
  Another console in front drops both, and a nested compositor takes none. The compositor acts on the power key only
  while it holds the power-key block
  (`holds_power_key()`), so logind and the compositor never both act. A crash drops the fds, and logind works again.
- Lid `lock`: with no other screen lit (`lid_alone()`), starts the locker and switches the screens off through the idle
  path (`screens_off`), so an open lid shows the lock screen. With a second screen lit the panel rule is unchanged for all
  three choices; when the last other screen is unplugged under the shut lid, `lock` then locks (5 s later, as `sleep`
  suspends). Lid `sleep` is as before (`lid_would_suspend()` now reads `lid()`).
- Shutdown: `sleep::power_off()` calls logind `PowerOff(false)`. Sleep: `suspend(false)` as before, with the lock first.
- Unit tests: `power_keys.rs` (effect table locked and unlocked, the woke rule, words), `config.rs` (defaults, precedence
  of `lid_close` over the old switch, unknown words by name, the power key's usual binding and `works_locked`), `sleep.rs`
  (`wanted_blocks` per setting and VT state; the private-bus logind test now asserts the two `block` inhibits and
  `PowerOff`).
- VM test: `compositor/vm/tests/130-power-lid.py`, written and NOT RUN. It uses the stand-in logind (`fake_logind.py`
  logs `what WHAT MODE` for the blocks and `poweroff`). The compositor's blocks are then at the stand-in only, so the
  VM's own logind would act on the key and the lid: the test holds `handle-power-key:handle-lid-switch:sleep` on the
  real one with `systemd-inhibit` and sends nothing without it. The lid checks need one screen.
- Not built or not proven: a real power button or lid; `systemd-inhibit --list` on the real logind (the test reads the
  stand-in's log); the second-screen lid rules under the new settings; the lock screen's pixels after a lid lock.
- Watch: blocks are taken up to a second after the session starts or the console comes back (the timer). A VM test that
  sends a real power key before that second has passed would not see the block. `power_button = "sleep"` is the default,
  so a press of the real key now suspends (through logind's `Suspend`) where logind's `HandlePowerKey` used to act (on
  many systems that is power off). This is a default change: the owner should choose the default.

## Critical battery (lane A, A3, D106)

- Settings in `[power]`: `critical_battery = "sleep"` (or `"hibernate"`, `"shutdown"`, `"nothing"`) and
  `critical_battery_percent = 3` (1 to 20). Unknown words and levels out of range are refused with the key named
  (`config.rs`, `Power::critical()`, `Power::critical_percent()`).
- The state machine is `critical::Machine::step(now, reading, limit)`: pure, the caller gives the time and one reading.
  A card (`Verdict::Card`) goes up at or below the level while the computer's own battery drains. A charger, or a
  setting changed to `nothing`, takes it away (`Cancel`). After 30 s still draining it acts (`Act`), once (a status
  that says "unknown" for a moment does not end the countdown; one that still does at the end cancels). It arms again
  after a charger was seen or the level rose 3 points. A sleep or a cancel before the action leaves it armed. The first
  reading after a start or a wake is only the baseline.
- Readings (`critical::read`): batteries with scope `Device` (a mouse's) are ignored. Several batteries with
  `energy_now`/`energy_full` are summed; otherwise the `capacity` values are averaged and junk is skipped. No readable
  level is no reading, and nothing happens. An empty bay (`present` 0) is ignored. A charger is a `Mains` with `online`
  1, or a battery `Charging` or `Full` while none is discharging (of two batteries one sits full while the other drains).
- Folder: `ZOHARA_POWER_SUPPLY_DIR` or `/sys/class/power_supply`. The idle check (`on_battery`) reads the same folder.
- Called once a second from `watch_idle` (`critical_battery()`), beside `idle_suspend()`. It ignores idle inhibitors and
  calls logind directly: `Suspend(false)`, `PowerOff(false)`, or for `hibernate` `CanHibernate` then `Hibernate`, else
  (or when that is refused) `Suspend`. `CanHibernate` is also asked once at the start, so the card says "sleep" on a
  machine that cannot hibernate. A nested compositor does nothing about the battery. The card and the cancel are sent to the shell as `exec zohara-shell --notice critical-battery sleep 30`
  and `... critical-battery off`. A card and the action are logged to the journal as "critical battery: card, ...",
  "card taken away", "acting: ...".
- Shell: `Notice::Critical(Some((word, secs)))` shows the card with the existing sticky card (`show_held(.., true)`, no
  timer), so it stays until `critical-battery off`. Text: "Battery critical: the computer will sleep in 30 seconds.
  Plug in the charger.", on two lines (the card cuts a line past 48 characters; `shutdown` reads "shut down"). Icon `battery-caution-symbolic`. The shell's own 15 % and 5 %
  warnings (`battery_warning`) are unchanged.
- Unit tests: `critical.rs` (the card, the action once, charger during the 30 s, re-arm by charger and by a rise of 3,
  the baseline after a wake, no reading, energy and capacity readings, junk, the mouse battery), `config.rs` (defaults,
  bounds, key named), `system.rs` (notice round trip, text, rejects). Container, after the review of the lane:
  compositor 521 passed, 46 ignored, no warnings; shell crates pass.
- VM test: `compositor/vm/tests/131-critical-battery.py`, written and NOT RUN. It uses the stand-in logind and a fake
  supplies folder (`ZOHARA_POWER_SUPPLY_DIR`), and checks the journal lines and the Suspend count at the stand-in.
- Not built or not proven: a real battery; the card's pixels on a screen; `hibernate` (the stand-in does not answer
  `CanHibernate`, so the test would see a Suspend); `shutdown`; a card that appears over a sticky-keys card (the critical card's removal hides it too,
  because `hide_held` is shared).
- Default: `critical_battery = "sleep"` and 3 % are new behaviour. A laptop on battery that falls to 3 % without a
  charger now sleeps 30 s after the card. The owner should confirm the default.

## Screen size from its DPI, and hidden windows slowed (D107, lane B step 1)

- Scale order: `ZOHARA_SCALE` (one start), then the screen's own scale from its saved layout or `[screens."NAME"]`, then
  `[display] scale`, then `ZOHARA_DEFAULT_SCALE`, then the screen's DPI (`screens::scale_for`). The settings part is
  `settings::chosen_scale()`, which is None when nothing chooses: each screen then takes its DPI.
  - Deviation from the plan's order: `ZOHARA_SCALE` is put before the screen's own scale in the plan's text, but the code
    keeps it after a screen's own wish (`plan` takes the chosen size as one value). Only a one-start test setting is
    affected. Not changed without the owner's word.
- DPI (`screens::dpi`, `screens::dpi_scale`): the diagonal in pixels over the diagonal in inches, from the connector's
  size (`drm` `connector::Info::size`, mm), or `ZOHARA_TEST_SCREEN_MM=WxH` for tests. The preferred mode's pixels are used.
  Built-in panels (eDP, LVDS, DSI): under 135 is 1, 135 to 169 is 1.25, 170 to 194 is 1.5, 195 to 239 is 1.75, 240 and up
  is 2. Outside screens: under 125 is 1, 125 to 149 is 1.25, 150 to 199 is 1.5, 200 and up is 2. Then the scale steps down
  by a quarter until the screen shows at least 1280 on its long side and 720 on its short one. No size, a zero, under 100 mm wide, or 160x90 or 160x100 mm: 1.
- One log line per lit screen, after each arrangement: `zohara-session: screen NAME DPI N, scale S`.
- Not changed: a screen memory or settings file never stores a DPI scale; only a scale somebody chose is written.
- Hidden windows (`occlusion.rs` for the rule, `State::send_window_frames` for the send): a window whose whole area (its
  frame and popups included) lies inside one rectangle that a full-screen or maximised window above it declares opaque
  gets its frame callbacks at most once a second. A cover must be drawn solid (opacity 1, not still fading in, not dimmed) and must
  be a Wayland toplevel. Only the window's own surface region counts (subsurfaces do not). A picture-in-picture window is
  never slowed (it is drawn over a full-screen window). Nothing is slowed while the peek, the switcher, the overview, a
  capture (`Capture::busy`) or a window animation is running (`State::windows_moving`: the animation lists keep finished
  entries, so their being empty says nothing). Layer surfaces and the lock screen are unchanged. There is no setting.
- Limit: a title bar the compositor draws is not part of what a cover hides, so of two maximised windows with our frame
  the lower one is not slowed.
- A program that declares no opaque region is never hidden under another window, and an X11 window never covers one.
- Unit tests (compositor): the DPI table, the 720-line floor, chosen size against DPI against a screen's wish, the
  `occlusion` rules (inside, one pixel out, translucent, not full screen, popup, two rectangles, the windows above only),
  and the once-a-second rule. Full compositor run: 501 passed, 0 failed (before this step: 490).
- VM test: `compositor/vm/tests/132-dpi-and-hidden.py`, with `compositor/vm/guest/framecount.py` and
  `guest/start-frames.sh`. Run in the VM (6/6, 2026-12-25). It checks the DPI log line with `ZOHARA_TEST_SCREEN_MM=200x125` (expects
  about 163, scale 1), BACK under a maximised TWO (at most 2 frames a second), full while the overview is open, hidden
  again after it, and full again after TWO is restored.
- NOT TESTED: real panels' EDID sizes; a 2560x1600 mode (it should give 2 at 200x125 mm, not checked); a GTK program
  reporting its scale; the `[display] scale` override in the VM; that GTK declares its window opaque (the hidden checks
  depend on it, and if they fail, look there first); touch and pointer use of a slowed window; a video in a picture in
  picture window.

## Turning the built-in screen with the laptop, and the rotation lock (D108, lane B step 2)

- Sensor: a system service that tells the laptop's position (`iio-sensor-proxy`, `net.hadess.SensorProxy`, optional;
  listed in the PKGBUILD's optdepends, nothing is installed by itself). `rotate.rs` listens on a thread; the claims
  (`ClaimAccelerometer` / `ReleaseAccelerometer`) go to a second thread, in the order asked. The compositor never waits on
  D-Bus. `ZOHARA_SENSOR_BUS=unix:path=...` names a private bus for tests (a stand-in is `vm/guest/fake_sensor.py`).
- Positions: `normal` 0, `left-up` 90 (`Transform::_90`), `bottom-up` 180, `right-up` 270. Other words are ignored.
  A position must hold 500 ms (`Settle`) before it is followed; a flicker restarts the wait. A timer gives the round at
  the end of the hold.
- `[display] auto_rotate`: `tablet` (the default: only while tablet mode is on), `always` or `never`. Any other value is
  refused. The sensor is claimed only while turning is wanted (`rotate::follows`), and released otherwise.
- Only the built-in panel turns (`screens::is_panel`). Not followed: the turn the settings give it (`rotate =`), so a
  hand-chosen turn applies whenever auto-rotation is not acting. Followed and locked: the turn it has now. Followed: the
  settled position. Decision: `rotate::panel_turn`.
- The turn is applied with `show_screens` (drm.rs, `turn_panel_now`), which does not write `screens.toml`, does not raise
  "Keep these screens?", and does not change the remembered layout. It logs `zohara-session: built-in screen turn NAME`.
  The screens are planned anew with the turn, so a screen beside the panel moves with its new width. A screen program or
  the displays panel that sends the lit turn back unchanged does not store it (`configure_screens`).
  Every other planning (settings reload, a plug, a screen program's change) keeps the turned panel as it is lit
  (`screens::keep_turn`), except when a new turn is asked or the panel mirrors or is mirrored.
- The screens are touched only while the sensor is followed, and once afterwards to give the settings' turn back. A panel
  that mirrors another screen, or whose picture another screen shows, is not turned, and a turn that does not take is not asked for again each round.
- Nothing turns while a finger is down (`fingers`), a button is held (`buttons_down`) or the pointer is grabbed (a window
  dragged or a menu open).
- Rotation lock: Super+O (`Action::RotationLock`, `rotation-lock` in `[shortcuts]`), the control socket words
  `rotation-lock on|off|toggle`, or the quick settings tile. Without a sensor they do nothing. Locking keeps the turn the
  panel has, also after tablet mode went off and on again. The lock and its turn are kept in
  `$XDG_STATE_HOME/zohara/rotation` (else `~/.local/state`), written as `locked WORD` (the sensor's word), `locked` or
  `unlocked`; junk, a file over 64 bytes, or one that is not text reads as unlocked. It is read at each start
  (`watch_rotation`). The card says "Rotation locked" or "Rotation unlocked" (`[notices] rotation_lock`).
- Shell: `zohara-rotation-WAYLAND_DISPLAY` says `locked yes|no` and `sensor yes|no`. The tile `rotation-lock` (after
  Tablet in the default order, shown by default) draws nothing unless `sensor yes`. `shell-services::control::rotation()`
  reads it, and `set_rotation_lock` sends the words.
- No sensor service, or a service without an accelerometer: nothing is claimed, nothing turns, and no tile.
- Unit tests (compositor, 512 passed, 0 failed, 46 ignored; was 501): the word table, the hold and flicker (`Settle`),
  the decision table for `follows`, `panel_turn` (settings, locked, sensed, no reading yet), the lock file text and path
  and junk, the config `auto_rotate` and Super+O, and the request words. Shell crates: the tile list, and the shell's
  `parse_rotation`. All pass in the container.
- VM test: `compositor/vm/tests/133-rotation.py` with `guest/fake_sensor.py`. Run in the VM (15/15, 2026-12-25). It checks: the sensor is
  claimed; left-up logs `built-in screen turn _90`; no `screens.toml` is written; a flicker is not followed; Super+O
  locks, a turn while locked is not followed, and unlocking follows again (`_180`); tablet mode off gives the settings'
  turn back; an unrelated settings change does not turn the panel; `auto_rotate = "never"` ignores the sensor; no panic.
- Not checked: the card on the screen; the portrait layout in a screendump; a finger tap on a taskbar
  button after a turn; the lock across a compositor restart (only the file is read); a missing sensor (no tile, no claim)
  in the VM; real accelerometers; what left-up means on real hardware; a second screen while the panel turns.
- A release forgets the last position, and the position is read again after each claim. The sensor client and the
  stand-in were tried together on a private bus in the build container (not in the VM). Doubt: if the sensor service
  restarts, the claim is not made again until turning stops being wanted and is wanted anew.

## Switching the touch screen off (D109, lane B step 3)

- Choice: the quick settings tile "Touch screen" (`Tile::Touchscreen`, hidden until added on the Edit page, drawn only
  when the compositor says there is a touch screen: `zohara-touchscreen-WAYLAND_DISPLAY` says `on yes|no` and
  `present yes|no`), the control socket words `touchscreen on`, `off` and `toggle` (`control.rs`, `Request::Touchscreen`),
  and `Action::TouchscreenToggle` (`touchscreen-toggle`, no key in `USUAL`). A choice lasts for the session only: it is
  kept in `State.touch.hand`.
- Settings: `[touchscreen] enabled = true` (default). The settings value decides at sign-in and again whenever it changes
  (`touch_switch::hand_after` drops the choice made by hand). `[notices] touchscreen = true` switches the card.
- Decision: `touch_switch::wanted(setting, hand, tablet, has_other_input)`. The touch screen is on unless it is turned
  off; off is ignored while tablet mode is on (the choice is kept, so it goes off when tablet mode ends); off is refused
  when no mouse, touchpad or keyboard is there (the card "No mouse or keyboard: the touch screen stays on"). A keyboard
  counts only when it has letters: libinput calls a power button and a lid a keyboard too. Doubt: a touch screen that
  also shows a separate "mouse" device would count as a mouse.
- Applying: `sync_touchscreen` runs every round. When it goes off it takes the fingers back as cancelled touches (the
  same steps as a touch cancel: window edge gesture, colour picker, window picker, `cancel_touches`) and sets the devices
  again. The touch screen's libinput device is put in `SendEventsMode::DISABLED` where the device offers it
  (`drm.rs` `set_up_device`, which also runs at plug-in and after a settings change).
- Dropping: `process_input_event` returns at once for every touch event (down, motion, up, frame, cancel) while `State.touch.off`, before
  they count as someone being there or end a peek. Touchpad, mouse and pen are not in that path. Edge swipes and long presses start from a TouchDown, so they are dropped too.
- Cards: `Notice::Touchscreen(on)` ("Touch screen on|off") and `Notice::TouchscreenRefused`, sent by
  `exec zohara-shell --notice touchscreen on|off|refused` (the shell's notice socket). Shown only when the switch is on
  and the screen is not locked. Changes made by the settings or by tablet mode show no card.
- Unit tests (compositor 518 passed, 0 failed, 46 ignored; was 512): `wanted` table (settings, hand, tablet, other input),
  `hand_after` (the settings' value changes), `state_text`, the `touchscreen` request words, the config section, the action
  name, no default key, and the notice switch. Shell crates (notifications, preset, shell-parts, shell-surface, shell-model,
  shell-services, zohara-shell): the card words, texts and icons, the tile list with the new hidden tile, and
  `parse_touchscreen`. All pass, exit 0.
- VM test: `compositor/vm/tests/134-touch-off.py`, written and NOT RUN. It checks: a tap counts while on (touches.py
  logs `touch down`); the state file says on and present; `touchscreen off` (state `on no`) counts nothing for two taps;
  `touchscreen on` counts again; a finger held when it goes off gets no later `touch motion`; `touchscreen toggle` twice;
  `[touchscreen] enabled = false` at sign-in starts it off; no panic.
- NOT CHECKED: a real touch screen (its libinput send-events mode; a touch screen that cannot be disabled); the refusal
  card and tablet mode in the VM (the VM always has a keyboard and a mouse; tablet mode has no test); that the
  on-screen keyboard does not pop up from an ignored touch (the drop happens before the focus change, read in the code
  only); that a mouse click reaches a window while off (touches.py logs touches only); the tile's look and its target
  size; the `touchscreen-toggle` shortcut; the card on a second screen; and the card text on the screen.
- Doubt: a request is applied at once (`set_touchscreen` syncs), but libinput may already have queued touches for the
  device; those that reach the compositor after the switch are dropped by the guard. Doubt: a touch screen that does not
  offer DISABLED in its send-events modes is dropped by the compositor alone, so libinput still sees its touches.


## Motion: full screen, one speed, reduced motion (D121)

- Going into and out of full screen stretches the window like maximise does (`windows.rs`, `fullscreen` and
  `unfullscreen`); while it moves it is drawn with the desktop, so the bars are over it for that moment. The old picture
  is stretched while the program redraws: slow programs, games and X11 programs may flash.
- `[appearance] animation_speed = 1.0` (0.25 to 4; 2 is twice as fast) divides the time of the compositor's movements
  (windows, desktops, menus). It does not change programs' own animations or fixed effects (bell flash, pointer finder,
  dimming).
- `[appearance] open_animation`, `close_animation` and `minimise_animation`: `"rise"` (the usual), `"drop"`, `"from-left"`,
  `"from-right"`, `"fade"` or `"none"`; `minimise_animation` is `"to-button"` when absent (to its taskbar button and back). Menus
  and panels open the way windows do. A window minimised another way comes back the way windows open, with `"none"` at once.
  Maximising and the slide between desktops are not changed by them.
- `[appearance] dim_strength` (0.1 to 0.9, 0.4 when absent) is how dark the windows dimmed by `dim_inactive` and `dim_parent`
  are; `[power] dim_strength` (0.5) is the same for the dim before the screens go off.
- `[mouse] pointer_theme = "NAME"` is a folder of the icon folders with `cursors` in it; a path is refused. Programs started
  afterwards get it as `XCURSOR_THEME`; those already open keep theirs, except for the shapes the compositor draws.
- `[windows] drag_snap`: `"all"`, `"sides"` (the top edge does nothing) or `"off"`. Keys and the snap layouts stay.
- With animations off (`animations = false`, the Accessibility page, the `animations off` request) the shell also sets
  `org.gnome.desktop.interface enable-animations` to false, and back to true only if it was the one that switched it off
  (`crates/shell-parts/src/motion.rs`, noted in `~/.local/state/zohara/motion.shell`; the text size's one-second timer).
  The key belongs to the account: a session that ends with animations off leaves it off until the next Zohara session.
  Qt and KDE programs are probably not reached (not checked).
VM runs (2026-12-26): tests 145 (desktops), 146 (this desktop only, sticky switcher, dot), 147 (full screen, speed,
reduced motion), 148 (pointer devices), 149 (keys) and 150 (touch) pass in the VM. Nothing here was tried on real hardware.

## Hibernate, firmware restart and programs that block (D125)

- The shell asks `logind` once at its start, on a thread (`busctl`, `shell-services/src/logind.rs`): `CanHibernate` and
  `CanRebootToFirmwareSetup`. Only a plain `yes` adds "Hibernate" (`systemctl hibernate`) and "Restart to firmware
  settings" (`systemctl reboot --firmware-setup`; asks first) to the power menu and the start menu's Power list. A swap
  set up later is seen after the next sign-in. The power menu logs `power-menu:entries A|B|...` when it opens.
- Before Sleep, Hibernate, Restart, firmware restart and Shut down the shell reads `ListInhibitors`. Programs holding a
  `block` lock on `sleep` or `shutdown` (not delay locks, not our own) are listed in the sign-out card as "name: reason"
  (control and bidi marks removed, cut to 80 characters), with "Go back" and "<action> anyway". While the card waits
  the list is asked again each second; when the last lock goes the action runs by itself. A sleep asks no window to close.
- "anyway" over a lock runs `systemctl --check-inhibitors=no`, so `logind` asks for an administrator's password
  (polkit `*-ignore-inhibit`), in our password dialog. Session-level (portal) inhibitors are not listed.
- `[power] sleep_mode = "sleep"` (default) or `"sleep-then-hibernate"`: where `CanSuspendThenHibernate` says `yes`,
  idle, lid, power key, battery and the shell's Sleep use `SuspendThenHibernate`. The compositor tells the shell in
  `zohara-sleep-mode` in the runtime folder. The delay is systemd's `HibernateDelaySec`. The lock screen's own Sleep
  button still only suspends.
- `[power] power_button = "hibernate"` hibernates, or suspends where the machine cannot.
- VM test `compositor/vm/tests/151-power-entries.py`: passes in the VM (2026-12-26). Not tested: a real hibernation or firmware
  restart, the password dialog over a lock.

## Battery and light (D126)

```toml
[power]
battery_saver_percent = 20      # 0 (never) or 1 to 50
battery_saver_brightness = 70   # percent of the level before, 30 to 100
dim_on_battery = 0              # percent taken off when the charger goes, 0 (off) to 60
keyboard_light_off_after = 0    # 0: only with the screens; 5 to 3600 seconds

[notices]
charger = true                  # the "Charger connected, 57%" and "On battery, 57%" cards
```

- The compositor reads the supplies once a second (`power_events.rs`, real screen only). The first reading is where it
  starts; a new state must hold two readings. A charger that came or went during a sleep is acted on the same, with no
  card.
- At the saver level on battery, once: `zohara-shell --notice saver on N` (power mode to power-saver through
  `powerprofilesctl`, light to N percent of what it was, a card). The charger coming puts back the light and the mode, only
  where they are still what was set. The mode from before is kept in `~/.local/state/zohara/saver-mode`, so a shell that
  restarts still puts it back when the charger next comes; the light from before is forgotten by a restart. A machine
  that was charged while off keeps power-saver until the charger next comes. Without power-profiles-daemon only the
  light changes. These are on by default. The kept mode is unit tested only.
- A leaf stands beside the battery in the status button while the power mode is power saver, however it was chosen
  (a D-Bus property watch on `org.freedesktop.UPower.PowerProfiles`, no polling).
- The keyboard light goes out with the screens, or after its own time without a key, movement or touch (a playing video
  does not count), and returns unless something else set it meanwhile. The real light is written through logind's
  `SetBrightness`; `ZOHARA_LEDS_DIR` names a stand-in. A compositor that ends while the light is out leaves it out.
- The backlight follows an even curve: `raw = floor + (max - floor) * (percent / 100)^2`, floor 1% of max. The percent
  shown therefore differs from before (half the raw range reads about 71%). Keyboard lights stay linear.
- VM test `compositor/vm/tests/152-battery-light.py`: passes in the VM (2026-12-26), and so do tests 42 and 43 with their new
  raw values. Not tested: real ACPI and USB-C supplies, a real panel, a real keyboard light.

## Volume above 100% and network details (D127)

- Quick settings, Sound page: "Allow volume above 100%". The setting is the file `$XDG_STATE_HOME/zohara/volume-boost`
  (absent: the cap is 100%). With it the slider, the volume keys and a scroll on the status button reach 150% for the
  output only (`wpctl -l 1.5`); microphones and single programs stay at 100%. Over 100% the slider and the key's card say
  "Above 100% can damage speakers or your hearing". Switching it off lowers a level above 100 back to 100. A level another
  program set above 100% is now shown as it is (the slider goes to 150 while it is so).
- Network page: under the Wi-Fi network in use the signal, band and channel, security, link speed, IP address and router;
  a "Cable" section at the foot of the page with the speed (`/sys/class/net/*/speed`), address and router. Read only
  while the page is up. The main page says "No internet" or "Sign-in page needed" as `nmcli networking connectivity`
  says (NetworkManager's last check; no new check is made).
- The battery charge limit of the plan is NOT built: it needs a root helper and a separate security review.
- VM test `compositor/vm/tests/153-quick-details.py`: passes in the VM (2026-12-26). Not tested: real speakers, real radios.

## The cube in the overview

With `switch_style = "cube"` (and animations on) the overview shows every desktop as a side of a prism standing back from
the screen (`session/cube_browse.rs`). Drag it with the mouse or a finger, scroll, or use the arrows; a click or tap on
the front side goes there, on another side turns to it, beside it or Escape leaves. The desktops stand in a strip along
the top (a press turns the cube to one, pressed again goes there; "+" adds one) and the front desktop's windows in a tray
along the bottom: press one to go to it, its cross closes it, drag it onto a desktop above to move it. VM test 211. Not
yet there, unlike the Plasma "Zohara Cube": the side panel of all windows, tilting, renaming a desktop from the strip. Not tried on a touch screen or with two screens.

## The desktop cube

`[desktops] switch_style = "cube"` turns the desktops as the sides of a cube instead of sliding them, by keys, the taskbar and
three fingers (`session/cube.rs`, `render/cube.rs`, VM test 202). Each desktop is drawn into a picture of its own and a shader
shows it as a face; bars and notices stay flat in front. A turn takes twice as long as a slide. With animations off, or a window
dragged to another desktop, it is as before. Not tested: two screens, a full-screen window, a real graphics card.


## The cube's overview: side panel and tilt

With the cube the overview has a panel down the left (`frame/side_panel.rs`, `[desktops] cube_side_panel`, on as usual):
"N open windows", then every desktop with its windows. A click or tap on a window goes to it; a window dragged onto
another desktop's part or onto a desktop of the strip moves there (a finger that goes up or down scrolls instead). The
wheel over the panel scrolls it and does not turn the cube. The strip, tray and cube stand beside it. The cube is seen
from 25 degrees above; dragging up and down tips it from 0 to 45 degrees (`cube::camera`, the same lines in the shader of
`render/cube.rs`). VM test 216. Left out from the KDE effect: pictures of the windows in the panel, hover, the panel's
slide-in, parallax.

## The overview's desktops and the taskbar's card

The overview shows the desktops down the left, the windows beside them (`[desktops] overview_strip = "side"`, the
default; `"top"` is the old layout). A window dragged to a desktop shrinks to the size of one (`overview::carried`).
VM test 203. The taskbar's card has each window's title and cross above its picture, four cards to a row. A start button
with no picture set shows the Zohara mark (`zohara_mark` in shell-parts).

## The tray's own settings

`[[bar.part]] type = "tray"` takes `hidden` (names of icons never shown: the tip, the title or the program's name for
itself), `spacing` (pixels, up to 32) and `hover` (the card with the other icons opens when the pointer rests on the
arrow). VM test 204.

## The running mark and the window in use

`[taskbar] indicator` is `pill` (the usual), `dot`, `line` or `none`. In the card of window pictures the window in use has
an outline in the accent colour. VM test 205.

## Sign out ends the desktop from inside

Sign out sends `session-end` to the compositor, which stops; the start script ends and the sign-in screen comes back.
`loginctl terminate-session` (used until 2026-12-30) also killed the sign-in program's helper and left a black screen
with a blinking cursor. It is still used outside Zohara. `vm/package-test.sh` presses Sign out for real.
