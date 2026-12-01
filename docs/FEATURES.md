# Features: basic to advanced

The wish list for the whole desktop. Ideas are taken from Plasma, COSMIC, GNOME, Hyprland, niri, Sway, Windows 11, macOS and Zohara itself.
**Build every feature ourselves in Rust. Never copy or port code from the desktop named in "Idea from".**

- **Level**: basic = the desktop is unusable without it; daily = needed for everyday use; advanced = later.
- **Phase**: the roadmap phase that finishes it (see ROADMAP.md). The preset basics in the Zohara table are Phase 1.
- **Owner**: the track that builds it (see START-HERE.md). `existing` = an existing program or system service does it; only integrate it.
- A service behind something visible (tray, audio, network, power) is built by T4 in `crates/shell-services`, even where the Owner is T2: T2 draws it and asks T4. `T4+T2` = T4 builds the service, T2 its window.
- Rows that need hardware the VM lacks (Wi-Fi, Bluetooth, battery, brightness, lid) count when tested against a mock D-Bus service; the real hardware test is the owner's.
- `Settings app` = the existing Zohara Settings app, which is not in this repository. No track edits it; list what it needs under "Requests" and the owner arranges it.
- `existing` and `Settings app` rows are **not** part of an automatic phase gate. T0 keeps a list of them for the owner.
- Tick `Done` only when an automatic check proves it; write the check name in the cell.
- Compiled from installed Plasma 6.7.5 and general knowledge; verify a row before relying on its details.

Total 259: 74 basic, 108 daily, 77 advanced.

## Zohara

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F001 | Presets: one data file sets bars, parts, look, windows and motion; save your own; export and import files; undo | basic | Zohara (owner) | T3 | 1 | |
| F002 | Start menu in the Windows 11 redesign style: search, pinned, recommended, category folders; rises with the taskbar | basic | Zohara (built as a QML prototype) | T2 | 1 | |
| F003 | Four default presets: Zohara signature, macOS style, Windows 11 style, Hyprland style | daily | Zohara (owner) | T3 | 3 | |
| F004 | Build from parts: any number of bars and docks, any part anywhere | daily | Zohara (owner) | T2 | 3 | |
| F005 | See-through blur glass on bars and menus, solid when blur is off | daily | Zohara (owner) | T2 | 3 | |
| F006 | Dynamic island that grows for media, calls, timers and notifications | daily | Zohara (owner), macOS | T2 | 3 | |
| F007 | Windows programs open by double-click and appear in the menu like native apps | daily | Zohara today (Settings, Wine/Proton) | existing | 3 | |
| F008 | Phone and desktop act as one: files, notifications, clipboard, screen (Zohara Link) | daily | Zohara today (Link app) | existing | 3 | |
| F009 | Visual preset editor on a live screen preview | advanced | Zohara (owner) | T3 | 4 | |
| F010 | Desktop cube (3D workspace switching) | advanced | Zohara today (KWin effect) | T1 | 4 | |
| F011 | Dynamic desktops: each new app gets its own desktop, empty ones go away | advanced | Zohara today (KWin script) | T1 | 4 | |
| F012 | Live video wallpaper that pauses when covered or on battery | advanced | Zohara today | T2 | 4 | |
| F013 | Android apps behave as normal desktop windows (title bar, resize, reflow) with unified notifications and widgets | advanced | Zohara goal | T1 | 4 | |

## Windows

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F014 | Open, focus, raise, move, resize, minimize, maximize, close windows | basic | Plasma | T1 | 2 | |
| F015 | Title bars and borders, server-side or app-drawn, configurable buttons | basic | Plasma | T1 | 2 | |
| F016 | Dialogs stay with parent, parent dimmed; popups and menus positioned correctly | basic | Plasma | T1 | 2 | |
| F017 | True fullscreen with panels hidden and unredirected presentation | basic | Plasma | T1 | 2 | |
| F018 | XWayland support for X11-only apps, including crisp scaling | basic | Plasma | T1 | 2 | |
| F019 | Alt+Tab switcher with selectable layouts, same-app cycling | basic | Plasma | T1 | 2 | |
| F020 | Edge and corner snapping to halves and quarters | basic | Plasma | T1 | 2 | |
| F021 | App activation requests raise or flag the right window | basic | Plasma | T1 | 2 | |
| F022 | Super+drag to move or resize from anywhere in a window | daily | Plasma | T1 | 3 | |
| F023 | Keyboard shortcuts for tiling, moving across screens and desktops | daily | Plasma | T1 | 3 | |
| F024 | Snap layout picker on maximize button or top edge | daily | Windows 11 | T1 | 3 | |
| F025 | Automatic tiling toggle per workspace with mouse drag support | daily | COSMIC | T1 | 3 | |
| F026 | Keep above, keep below, shade-free pinning, show on all desktops | daily | Plasma | T1 | 3 | |
| F027 | Window menu: move to desktop or screen, opacity, borderless, shortcuts | daily | Plasma | T1 | 3 | |
| F028 | Focus policy options: click, follows mouse, focus-stealing prevention | daily | Plasma | T1 | 3 | |
| F029 | Smart window placement and remembered size on open | daily | Plasma | T1 | 3 | |
| F030 | Detect frozen app and offer force quit; kill-window shortcut | daily | Plasma | T1 | 3 | |
| F031 | Overview of all windows and desktops with search and drag | daily | Plasma, GNOME | T1 | 3 | |
| F032 | Present windows grid for current app or desktop | daily | Plasma, macOS | T1 | 3 | |
| F033 | Show desktop, peek and minimize all | daily | Plasma | T1 | 3 | |
| F034 | Screen edge and hot corner actions, configurable | daily | Plasma | T1 | 3 | |
| F035 | Custom tile layouts per screen and desktop, drag with modifier | advanced | Plasma | T1 | 4 | |
| F036 | Snap groups restored together from taskbar and switcher | advanced | Windows 11 | T2 | 4 | |
| F037 | Window stacks or tabbed groups in one tile | advanced | COSMIC, Sway, Hyprland | T1 | 4 | |
| F038 | Manual split tree tiling with directional focus and move | advanced | Sway | T1 | 4 | |
| F039 | Scrollable column tiling; new windows never resize existing ones | advanced | niri | T1 | 4 | |
| F040 | Switchable layouts (dwindle, master, scrolling) and layout plugins | advanced | Hyprland | T1 | 4 | |
| F041 | Scratchpad or special workspace summoned by shortcut | advanced | Sway, Hyprland | T1 | 4 | |
| F042 | Per-app window rules: size, position, desktop, focus, decoration | advanced | Plasma | Settings app | 4 | |
| F043 | Rules adding shadows and rounded corners to client-decorated windows (6.8) | advanced | Plasma 6.8 | T1 | 4 | |
| F044 | Stage-style grouping of recent window sets at screen side | advanced | macOS | T1 | 4 | |
| F045 | Floating thumbnail or picture-in-picture window kept above | advanced | Plasma, Windows 11 | T1 | 4 | |

## Desktops

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F046 | Multiple virtual desktops with names, add and remove | basic | Plasma | T1 | 2 | |
| F047 | Grid or row layout, switch by shortcut, wheel or edge | daily | Plasma | T1 | 3 | |
| F048 | Independent virtual desktops per screen | daily | Plasma 6.7, niri, COSMIC | T1 | 3 | |
| F049 | Dynamic workspaces created and removed as needed, with pinning | daily | GNOME, COSMIC | T1 | 3 | |
| F050 | Workspaces survive monitor unplug and return to their screen | daily | niri, Sway | T1 | 3 | |
| F051 | Desktop switch animation and on-screen name indicator | daily | Plasma | T1 | 3 | |
| F052 | Switch desktops only on primary screen | advanced | Plasma | T1 | 4 | |
| F053 | Activities with own wallpaper, widgets, apps and recent files | advanced | Plasma | T4 | 4 | |

## Panels

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F054 | Panel or taskbar with pinned and running apps | basic | Plasma | T2 | 2 | |
| F055 | Clock with calendar popup, events and time zones | basic | Plasma | T2 | 2 | |
| F056 | Multiple panels per screen, any edge, size and alignment | daily | Plasma | T2 | 3 | |
| F057 | Autohide, dodge windows, floating panel, adaptive opacity | daily | Plasma | T2 | 3 | |
| F058 | Drag-and-drop panel edit mode to add and reorder widgets | daily | Plasma | T2 | 3 | |
| F059 | Task grouping, window thumbnails and hover previews | daily | Plasma | T2 | 3 | |
| F060 | Jump lists, recent files and app actions on task icons | daily | Plasma, Windows 11 | T2 | 3 | |
| F061 | Progress bars, counts and attention state on task icons | daily | Plasma | T2 | 3 | |
| F062 | Per-app volume and mute from task icon, including wheel scroll | daily | Plasma | T2 | 3 | |
| F063 | Shortcuts to launch or cycle pinned tasks by number | daily | Plasma, Windows 11 | T2 | 3 | |
| F064 | Dock with magnification, minimized windows and folder stacks | daily | macOS | T2 | 3 | |
| F065 | Global application menu in top bar | advanced | Plasma, macOS | T2 | 4 | |
| F066 | Alternative calendars and holidays in clock popup | advanced | Plasma | T2 | 4 | |
| F067 | Pager and window list widgets | advanced | Plasma | T2 | 4 | |

## Widgets

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F068 | Desktop widgets placed, resized and configured freely | daily | Plasma | T2 | 3 | |
| F069 | System monitor widgets: CPU, memory, disk, network | daily | Plasma | T2 | 3 | |
| F070 | Utility widgets: notes, weather, timer, calculator, color picker, media frame | daily | Plasma | T2 | 3 | |
| F071 | Third-party widget install and update with plugin API | advanced | Plasma | T2 | 4 | |
| F072 | Widget board or dashboard overlay with multiple pages | advanced | Windows 11, macOS | T2 | 4 | |

## Desktop

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F073 | Wallpaper per screen: image, color, slideshow, daily online picture | basic | Plasma | T2 | 2 | |
| F074 | Context menus and drag-and-drop between apps, panel and desktop | basic | Plasma | T2 | 2 | |
| F075 | Desktop icons and folder view with file operations and type-ahead | daily | Plasma | T2 | 3 | |
| F076 | Animated, video and day-night or time-varying wallpapers | advanced | Plasma, macOS | T2 | 4 | |
| F077 | Auto-organize desktop files into stacks | advanced | macOS | T2 | 4 | |

## Launcher

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F078 | App menu with categories, favorites, recents and instant search | basic | Plasma | T2 | 2 | |
| F079 | Keyboard command palette for apps, settings and files | basic | Plasma | T2 | 2 | |
| F080 | Full-screen application grid with folders | daily | Plasma, GNOME | T2 | 3 | |
| F081 | Startup feedback while an app launches | daily | Plasma | T1 | 3 | |
| F082 | Calculator, unit, currency, date and spelling answers in search | daily | Plasma | T2 | 3 | |
| F083 | Edit menu entries, icons, commands and per-app shortcuts | advanced | Plasma | Settings app | 4 | |
| F084 | Search switches windows, runs commands, kills processes, controls power | advanced | Plasma | T2 | 4 | |
| F085 | Web keywords, bookmarks and extensible search plugins | advanced | Plasma | T2 | 4 | |
| F086 | Actions, quick keys and clipboard history inside system search | advanced | macOS | T2 | 4 | |

## Notifications

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F087 | Notification popups with actions, icons, urgency and timeouts | basic | Plasma | T4+T2 | 2 | |
| F088 | File copy and download job progress with pause and cancel | basic | Plasma | T4 | 2 | |
| F089 | History list with grouping and clear all | daily | Plasma, GNOME | T2 | 3 | |
| F090 | Do not disturb, automatic while fullscreen or screen sharing | daily | Plasma | T4 | 3 | |
| F091 | Per-app notification, sound and history settings | daily | Plasma | Settings app | 3 | |
| F092 | Inline reply from notification | daily | Plasma | T2 | 3 | |
| F093 | Focus modes with schedules and allowed people or apps | advanced | macOS, Windows 11 | Settings app | 4 | |
| F094 | Live ongoing activities in the top bar | advanced | macOS | T2 | 4 | |

## Tray

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F095 | System tray for StatusNotifier apps with hidden overflow | basic | Plasma | T2 | 2 | |
| F096 | Legacy XEmbed tray icons proxied | daily | Plasma | T4 | 3 | |
| F097 | Background apps list for sandboxed apps with quit | daily | Plasma 6.7, GNOME | T2 | 3 | |
| F098 | Privacy indicators for microphone, camera and screen sharing | daily | Plasma, macOS | T2 | 3 | |

## Quick settings

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F099 | Volume, output and input device choice, per-app mixer | basic | Plasma | T2 | 2 | |
| F100 | Media player controls and hardware media keys | basic | Plasma | T4 | 2 | |
| F101 | Wi-Fi and wired connect, password prompt, QR share and scan | basic | Plasma | T2 | 2 | |
| F102 | Bluetooth toggle, pairing, connect and file transfer | basic | Plasma | T2 | 2 | |
| F103 | Brightness for internal and external monitors | basic | Plasma | T4 | 2 | |
| F104 | Battery level, peripheral batteries and low-charge warnings | basic | Plasma | T2 | 2 | |
| F105 | Removable drive notifier: mount, open, safely remove | basic | Plasma | T2 | 2 | |
| F106 | Volume, brightness, layout and device-change on-screen displays | basic | Plasma | T2 | 2 | |
| F107 | Single panel with toggles and sliders for common controls | daily | GNOME, Windows 11 | T2 | 3 | |
| F108 | VPN connect, hotspot, mobile broadband, airplane mode | daily | Plasma | T2 | 3 | |
| F109 | One-click light and dark switch | daily | Plasma 6.7, GNOME | T2 | 3 | |
| F110 | Global push-to-talk or mic mute with muted-speaking warning | daily | Plasma | T4 | 3 | |

## Lock and login

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F111 | Secure lock screen that stays locked if its process crashes | basic | Plasma | T1 | 2 | |
| F112 | Auto lock on idle, lid close and before sleep, grace period | basic | Plasma | T4 | 2 | |
| F113 | Login manager with user list, session choice and autologin | basic | Plasma | existing | 2 | |
| F114 | Unlock with password, fingerprint or smartcard | daily | Plasma | T2 | 3 | |
| F115 | Lock screen clock, media controls, layout switch, keyboard warnings | daily | Plasma | T2 | 3 | |
| F116 | Login screen keyboard, accessibility and synced display settings | daily | Plasma | existing | 3 | |
| F117 | Switch user without logging out | daily | Plasma | T2 | 3 | |
| F118 | First-run setup wizard for account, network and preferences | daily | Plasma 6.6, GNOME | existing | 3 | |
| F119 | Passkey, face or web-based login | advanced | GNOME 51, Windows 11 | existing | 4 | |

## Session

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F120 | Logout, restart, shutdown dialog with countdown and unsaved warning | basic | Plasma | T2 | 2 | |
| F121 | Shell restarts independently without closing apps | basic | Plasma | T2 | 2 | |
| F122 | Autostart apps and login scripts, enable or disable | daily | Plasma | T4 | 3 | |
| F123 | Restore previously open apps and windows at login | daily | Plasma, macOS | T4 | 3 | |
| F124 | Splash screen during session start | daily | Plasma | T2 | 3 | |
| F125 | Apps survive compositor crash or restart and reconnect | advanced | Plasma | T1 | 4 | |

## Power

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F126 | Suspend, hibernate and hybrid sleep from menu and keys | basic | Plasma | T4 | 2 | |
| F127 | Idle dim, screen off and sleep, separate for AC and battery | basic | Plasma | T4 | 2 | |
| F128 | Lid and power button actions, external monitor aware | basic | Plasma | T4 | 2 | |
| F129 | Apps and media inhibit sleep, with visible list and override | basic | Plasma | T4 | 2 | |
| F130 | Power profiles: saver, balanced, performance, auto switching | daily | Plasma | T4 | 3 | |
| F131 | Battery charge limit, health and usage history | daily | Plasma | Settings app | 3 | |
| F132 | Critical battery action and keyboard backlight control | daily | Plasma | T4 | 3 | |
| F133 | Run custom commands on power state change | advanced | Plasma | T4 | 4 | |

## Displays

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F134 | Resolution, refresh rate, rotation and arrangement with timed revert | basic | Plasma | Settings app | 2 | |
| F135 | Hotplug with remembered multi-monitor profiles and primary screen | basic | Plasma | T4 | 2 | |
| F136 | Fractional scaling per monitor with sharp apps | basic | Plasma | T1 | 2 | |
| F137 | Quick projector switch: mirror, extend, single screen | daily | Plasma, Windows 11 | T2 | 3 | |
| F138 | Adaptive sync (VRR) per monitor | daily | Plasma | T1 | 3 | |
| F139 | Night light with schedule or location and smooth transition | daily | Plasma | T1 | 3 | |
| F140 | Auto rotate and tablet mode for convertibles | daily | Plasma, GNOME 51 | T1 | 3 | |
| F141 | Monitor identify overlay and cursor crossing between mismatched screens | daily | Plasma | T1 | 3 | |
| F142 | Hybrid and multi-GPU output with per-app discrete GPU launch | daily | Plasma, GNOME | T1 | 3 | |
| F143 | HDR with SDR brightness control and HDR calibration | advanced | Plasma | T1 | 4 | |
| F144 | ICC color profiles and wide gamut, usable with HDR | advanced | Plasma 6.7 | T1 | 4 | |
| F145 | Auto brightness from ambient light sensor | advanced | Plasma 6.6, macOS | T4 | 4 | |
| F146 | Virtual screens and second-device extension for sharing | advanced | Plasma, macOS | T1 | 4 | |
| F147 | Command-line and IPC display configuration | advanced | Plasma 6.8, Sway | existing | 4 | |

## Input

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F148 | Keyboard layouts, switching, per-window memory, repeat and compose | basic | Plasma | T1 | 2 | |
| F149 | Global shortcuts editor with custom commands and conflict detection | basic | Plasma | Settings app | 2 | |
| F150 | Mouse speed, acceleration, scroll direction, button remapping | basic | Plasma | Settings app | 2 | |
| F151 | Touchpad tap, natural scroll, typing disable, disable with mouse | basic | Plasma, GNOME 51 | T1 | 2 | |
| F152 | Input method editors for CJK and others with candidate popup | basic | Plasma | T1 | 2 | |
| F153 | Touchpad multi-finger gestures following the finger | daily | Plasma, GNOME | T1 | 3 | |
| F154 | Touchscreen input, edge swipes and per-screen mapping | daily | Plasma | T1 | 3 | |
| F155 | On-screen keyboard with languages and press-and-hold characters | daily | Plasma 6.7 | existing | 3 | |
| F156 | Emoji and symbol picker with search and skin tones | daily | Plasma | existing | 3 | |
| F157 | Modal key chords or submaps | advanced | Sway, Hyprland | T1 | 4 | |
| F158 | User-defined gesture to action mapping | advanced | Hyprland, Sway, macOS | T1 | 4 | |
| F159 | Drawing tablet mapping, pressure curve, pen and pad buttons | advanced | Plasma | Settings app | 4 | |
| F160 | System-wide voice typing | advanced | Windows 11, macOS | existing | 4 | |
| F161 | Game controller test and use as pointer or keyboard | advanced | Plasma | T1 | 4 | |
| F162 | Input injection and capture for remote control and shared mouse | advanced | Plasma, GNOME | T1 | 4 | |
| F163 | Legacy X11 apps allowed to see chosen global keys | advanced | Plasma | T1 | 4 | |

## Clipboard

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F164 | Copy and paste persisting after source app closes | basic | Plasma | T4 | 2 | |
| F165 | Clipboard history with search, images, pinned items | daily | Plasma | T2 | 3 | |
| F166 | Sensitive entries excluded and history clearing | daily | Plasma | T4 | 3 | |
| F167 | Middle-click primary selection, with off switch | daily | Plasma | T1 | 3 | |
| F168 | Clipboard actions on URLs, QR code generation | advanced | Plasma | T2 | 4 | |

## Capture

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F169 | Screenshot screen, window or region with shortcuts | basic | Plasma | existing | 2 | |
| F170 | Annotate, blur, crop, delay and copy screenshots | daily | Plasma | existing | 3 | |
| F171 | Screen recording of region or window with system and mic audio | daily | Plasma 6.8, GNOME | existing | 3 | |
| F172 | Color picker from anywhere on screen | daily | Plasma | T4 | 3 | |
| F173 | Text recognition from screenshots | advanced | Plasma 6.6, macOS | existing | 4 | |
| F174 | Block chosen windows from screencasts | advanced | Plasma 6.6, niri | T1 | 4 | |
| F175 | Switch screencast target window dynamically by shortcut | advanced | niri | T1 | 4 | |

## Portals

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F176 | Native open and save file dialogs for all apps | basic | Plasma | T4 | 2 | |
| F177 | Screen and window sharing picker with remembered permission | basic | Plasma | T4 | 2 | |
| F178 | Open with, app chooser and default app handoff | basic | Plasma | T4 | 2 | |
| F179 | Theme, accent, dark mode and reduced motion reported to apps | basic | Plasma | T4 | 2 | |
| F180 | Permission prompts for camera, location, USB, background, device access | daily | Plasma | T4 | 3 | |
| F181 | Print, email, account info, wallpaper and web-app launcher requests | daily | Plasma | T4 | 3 | |
| F182 | Global shortcuts, remote desktop, input capture and remote clipboard APIs | advanced | Plasma | T4 | 4 | |

## Files

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F183 | File manager with network shares, trash, archives and thumbnails | basic | Plasma | existing | 2 | |
| F184 | Background file index with content search and exclusions | daily | Plasma | T4 | 3 | |
| F185 | Recent files and locations across launcher, with privacy controls | daily | Plasma | T4 | 3 | |
| F186 | Spacebar quick preview of files | daily | macOS, GNOME | existing | 3 | |

## Accessibility

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F187 | Screen reader support through accessibility bus | basic | Plasma, GNOME | T1+existing | 2 | |
| F188 | High contrast, large text, large cursor, reduced motion | basic | Plasma, GNOME | Settings app | 2 | |
| F189 | Full keyboard navigation of panel, tray and dialogs | basic | Plasma | T2 | 2 | |
| F190 | Screen magnifier and zoom with tracking modes | daily | Plasma | T1 | 3 | |
| F191 | Sticky, slow, bounce and mouse keys with audible feedback | daily | Plasma | T1 | 3 | |
| F192 | Color blindness, grayscale and invert filters | daily | Plasma | T1 | 3 | |
| F193 | Locate pointer: shake to enlarge, highlight and click visualization | daily | Plasma | T1 | 3 | |
| F194 | Our shell is translatable and works right to left | daily | all desktops | T2 | 3 | |
| F195 | Visible or audible bell and modifier key notifications | advanced | Plasma | T1 | 4 | |
| F196 | Dwell click when pointer stops | advanced | Plasma 6.8 | T1 | 4 | |
| F197 | System-wide live captions for any audio | advanced | Windows 11, macOS | existing | 4 | |
| F198 | Full voice control of desktop | advanced | Windows 11, macOS | existing | 4 | |

## Theming

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F199 | GTK and XWayland apps follow fonts, colors, cursor | basic | Plasma | T4 | 2 | |
| F200 | Global theme applying colors, style, icons, cursor, layout together | daily | Plasma | Settings app | 3 | |
| F201 | Light, dark and automatic day-night switching | daily | Plasma | T4 | 3 | |
| F202 | Accent color, manual or extracted from wallpaper | daily | Plasma | T4 | 3 | |
| F203 | Fonts, antialiasing, font install; icon, cursor and sound themes | daily | Plasma | Settings app | 3 | |
| F204 | Separate color scheme, app style, shell style, decoration choices | advanced | Plasma | Settings app | 4 | |
| F205 | Download community themes and save own setup as theme | advanced | Plasma | Settings app | 4 | |
| F206 | One stylesheet theming shell and apps (Union beta) | advanced | Plasma 6.8, COSMIC | Settings app | 4 | |

## Effects

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F207 | Open, close, minimize and switch animations with global speed | daily | Plasma | T1 | 3 | |
| F208 | Background blur, translucency, shadows, rounded corners | daily | Plasma, niri, Hyprland | T1 | 3 | |
| F209 | Optional effects: wobbly, magic lamp, cube, dim inactive | advanced | Plasma | T1 | 4 | |
| F210 | Scripting API and downloadable window scripts and effects | advanced | Plasma | T1 | 4 | |
| F211 | Live-reloaded text config and control IPC for compositor | advanced | Sway, Hyprland, niri | T1 | 4 | |

## Remote

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F212 | Built-in RDP desktop sharing with login and unattended access | daily | Plasma, GNOME | T4 | 3 | |
| F213 | Remote session with matched virtual screen and clipboard sync | advanced | Plasma 6.8, GNOME | T4 | 4 | |
| F214 | Headless remote login starting a new session | advanced | GNOME | existing | 4 | |

## Gaming

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F215 | Pointer lock, relative motion and shortcut inhibit for games and VMs | basic | Plasma | T1 | 2 | |
| F216 | Direct scanout and low-latency fullscreen presentation | daily | Plasma | T1 | 3 | |
| F217 | Optional tearing for fullscreen games | advanced | Plasma | T1 | 4 | |
| F218 | VR headset leasing of displays | advanced | Plasma | T1 | 4 | |
| F219 | Game mode and overlay with recording and performance stats | advanced | Windows 11 | existing | 4 | |

## Phone

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F220 | Pair phone: notifications, files, clipboard, media, remote input | daily | Plasma (KDE Connect) | existing | 3 | |
| F221 | Nearby wireless file sharing | daily | macOS, Windows 11 | existing | 3 | |
| F222 | Phone screen mirroring, calls and messages on desktop | advanced | macOS, Windows 11 | existing | 4 | |
| F223 | Phone as webcam and handoff of current task | advanced | macOS, Windows 11 | existing | 4 | |

## Settings

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F224 | Central searchable settings app with modules and reset to default | basic | Plasma | Settings app | 2 | |
| F225 | Network profiles: IP, DNS, proxy, VPN import, enterprise Wi-Fi | basic | Plasma | Settings app | 2 | |
| F226 | Sound devices, profiles, balance, mic level test | basic | Plasma | Settings app | 2 | |
| F227 | Users, avatars, passwords, administrator role, fingerprints | basic | Plasma | Settings app | 2 | |
| F228 | Language, region formats and translations | basic | Plasma | Settings app | 2 | |
| F229 | Date, time, time zone, NTP and automatic zone | basic | Plasma | Settings app | 2 | |
| F230 | Default applications and file type associations | basic | Plasma | Settings app | 2 | |
| F231 | Printer add, queue management and job alerts | daily | Plasma | Settings app | 3 | |
| F232 | Removable media automount and actions on device insert | daily | Plasma | Settings app | 3 | |
| F233 | Hardware and system information page | daily | Plasma | existing | 3 | |
| F234 | Online accounts shared with apps | advanced | Plasma, GNOME | Settings app | 4 | |
| F235 | Firewall, Thunderbolt approval and disk health pages | advanced | Plasma | Settings app | 4 | |
| F236 | Background services toggle and opt-in telemetry controls | advanced | Plasma | Settings app | 4 | |

## Wellbeing

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F237 | Screen time stats and break reminders | advanced | GNOME, macOS | T4 | 4 | |
| F238 | Parental controls with time limits and bedtime lock | advanced | GNOME 50, Windows 11 | T4 | 4 | |

## System apps

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F239 | Software center with updates, Flatpak and update notifications | basic | Plasma | existing | 2 | |
| F240 | Default programs installed and set: terminal, text editor, image viewer, media player, PDF viewer | basic | all desktops | existing | 2 | |
| F241 | Task manager: processes, graphs, priority, CPU affinity, GPU | daily | Plasma | existing | 3 | |
| F242 | Scheduled file backup and version restore | daily | Plasma 6.8, macOS | existing | 3 | |
| F243 | Encrypted folder vaults from tray | advanced | Plasma | existing | 4 | |

## Services

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F244 | Graphical administrator authentication agent (polkit) | basic | Plasma | T4+T2 | 2 | |
| F245 | Password wallet and Secret Service unlocked at login | basic | Plasma | T4 | 2 | |
| F246 | Wi-Fi, VPN, Bluetooth pairing and SSH passphrase prompt agents | basic | Plasma | T4+T2 | 2 | |
| F247 | Environment export, D-Bus and systemd user session activation | basic | Plasma | T4 | 2 | |
| F248 | Standard user folders, trash tracking and MIME database refresh | basic | Plasma | T4 | 2 | |
| F249 | Event sounds including login, device and volume feedback | daily | Plasma | T4 | 3 | |
| F250 | Low disk space warning | daily | Plasma | T4 | 3 | |
| F251 | Out-of-memory kill notification | daily | Plasma | T4 | 3 | |
| F252 | Captive portal login prompt and proxy auto-detection | daily | Plasma, GNOME | T4 | 3 | |
| F253 | Crash catcher with report dialog | advanced | Plasma | T4 | 4 | |
| F254 | Network share change watching and remote location notifications | advanced | Plasma | T4 | 4 | |
| F255 | Keyboard and device RGB follows accent color | advanced | Plasma | T4 | 4 | |

## Help

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F256 | Welcome tour and keyboard shortcut cheat sheet | daily | Plasma, niri, COSMIC | T2 | 3 | |

## Delivery

| ID | Feature | Level | Idea from | Owner | Phase | Done |
|---|---|---|---|---|---|---|
| F257 | Arch package of the desktop with default presets and desktop files | basic | Zohara | T0 | 2 | |
| F258 | Zohara login session entry, session start-up and portal configuration; Plasma stays selectable | basic | Zohara | T0 | 2 | |
| F259 | Update and roll back without losing the person's settings or leaving no usable desktop | basic | Zohara | T0 | 2 | |
