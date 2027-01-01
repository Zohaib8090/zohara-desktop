//! The person's settings: `~/.config/zohara/compositor.toml`. Read at the start and again whenever the file changes. A
//! file with a mistake is reported and the settings in use stay.
//!
//! ```toml
//! [display]
//! scale = 1.25                   # 1 to 3, in steps of 0.25
//! auto_rotate = "tablet"         # the built-in screen turns with the laptop: "tablet" (in tablet mode), "always" or "never"
//!
//! [appearance]
//! shadow = true                  # framed windows throw a shadow
//! shadow_size = 24               # how far it reaches, 0 to 64 points
//! shadow_strength = 0.35         # how dark, 0 to 1
//! shadow_colour = "#000000"
//! wallpaper = "/home/me/Pictures/sea.jpg"
//! wallpaper_fit = "fill"         # "fill", "fit", "stretch", "center" or "tile" (see wallpaper_fit.rs)
//! wallpaper_colour = "#102030"   # round a picture that does not cover the screen; black when absent
//! text_scale = 1.25              # 0.8 to 2.0 for all text (titles, menus, overview, the shell); 1 when absent
//! dim_inactive = false           # true: the windows not in use are dimmed
//! animation_speed = 1.0          # 0.25 to 4: windows and desktops move this many times faster
//! dim_strength = 0.4             # 0.1 to 0.9: how dark the windows dimmed by dim_inactive and dim_parent are
//! open_animation = "rise"        # or "drop", "from-left", "from-right", "fade", "none"; the same for these two:
//! close_animation = "rise"
//! minimise_animation = "to-button" # or one of those; with "none" a window comes back at once as well
//!
//! slideshow = "/home/me/Pictures/walls"   # its pictures take turns; slideshow_every (seconds), slideshow_shuffle
//! [wallpapers."HDMI-A-1"]        # one screen, by its connector or make, model and serial; what is left out is as above
//! picture = "/home/me/Pictures/hills.jpg"
//! fit = "fit"
//! colour = "#000000"
//!
//! [night_light]                  # warmer colours; Super+N switches it by hand
//! on = false
//! temperature = 4000             # kelvin; lower is warmer
//! schedule = "off"               # "off", "sunset" (sunset to sunrise) or "custom" (from to to)
//! from = "19:00"                 # custom: the time it comes on
//! to = "07:00"                   # custom: the time it goes off
//! latitude = 24.9                # sunset only, with longitude; without them: from 19:00 to 07:00
//! longitude = 67.0
//!
//! [colour_pick]                  # the colour picker (Super+Shift+C)
//! form = "hex"                   # "hex" (#RRGGBB) or "rgb" (rgb(r, g, b))
//!
//! [desktops]
//! count = 4                      # 1 to 16 desktops
//! names = ["Work", "Home"]       # the first ones; shown on the taskbar and in the notice on a change
//! dynamic = false                # true: empty desktops go when left, and one empty one is kept at the end
//! switch_style = "slide"         # or "cube": the desktops turn as the sides of a cube
//! cube_side_panel = true         # the cube's overview lists every open window down the left, by desktop
//!
//! [corners]                      # pushed into an outer corner of the screens: "none", "show-desktop",
//! top_left = "none"              # "start-menu", "quick-settings", "overview" or "lock"; once per visit to the corner
//! top_right = "none"
//! bottom_left = "none"
//! bottom_right = "none"
//!
//! [gestures]                     # touchpad swipes (3 and 4 fingers) and swipes in from the edges of a touchscreen
//! enabled = true
//! natural = true                 # the desktops move with the fingers
//! swipe_3_left_right = "desktops" # "desktops" (follow the fingers), "none" or the name of a shortcut's action
//! swipe_3_up = "overview"        # "none", "start-menu" or the name of an action
//! swipe_3_down = "show-desktop"  # down also closes an open overview
//! # swipe_4_left_right, swipe_4_up, swipe_4_down: as three fingers unless set
//! edge_bottom = "start-menu"
//! edge_right = "notifications"
//! edge_left = "overview"
//! edge_top = "none"
//!
//! [accessibility]                # keys for people who find the usual ones hard; all off by default
//! sticky_keys = false            # Shift, Ctrl, Alt, Super one at a time; twice locks; two keys together switch it off
//! slow_keys = false              # a key counts only when held
//! slow_delay_ms = 300
//! bounce_keys = false            # the same key again too soon is ignored
//! bounce_delay_ms = 500
//! mouse_keys = false             # the number pad moves and clicks the pointer
//! mouse_speed = 6                # pixels per press at the start
//! magnifier_smooth = true        # its steps and jumps glide; false: at once (also with [appearance] animations = false)
//! locate_pointer = false         # Ctrl pressed and let go alone rings the pointer
//! shake_pointer = false          # a shaken pointer grows
//! colour_filter = "off"         # off, invert, grey, protanopia, deuteranopia or tritanopia (Super+Alt+c goes through them)
//!
//! [keyboard]
//! layout = "us,pk"               # xkb layouts
//! variant = ""
//! options = "grp:alt_shift_toggle"
//! repeat_rate = 25               # per second
//! repeat_delay = 200             # milliseconds
//! num_lock = true                # Num Lock when the session starts; left out: as it is
//! on_screen = "auto"            # the on-screen keyboard by itself: auto (a touch screen and a finger), always, or never
//!
//! [tablet]
//! mode = "auto"                  # tablet mode: auto (the lid switch of libinput), on, or off
//!
//! [touchscreen]
//! enabled = true                # false: the touch screen is off at sign-in (its tile and Touch screen on|off switch it for this session)
//!
//! [notices]                      # the cards a change shows on the screen in use; each true unless set false
//! desktop = true
//! caps_lock = true
//! num_lock = true
//! layout = true
//! microphone = true
//! keyboard_light = true
//! touchpad = true
//! touchscreen = true
//! rotation_lock = true           # "Rotation locked" and "Rotation unlocked"
//! media = true                   # the title and state after a media key
//!
//! [shortcuts]                    # any action may wait: "Release:Super+X" acts when let go, "Hold:Super+X" after 600 ms
//! volume-up-fine = "Shift+XF86AudioRaiseVolume"   # 1% steps; also volume-down-fine, brightness-up-fine, brightness-down-fine
//!
//! [touchpad]
//! tap = true
//! disable_while_typing = true
//! off_with_mouse = false         # the touchpad is off while a mouse is plugged in
//! secondary_click = "corner"     # bottom-right, or "two_fingers"
//! acceleration = "adaptive"      # or "flat"; left out: the device's own choice
//! left_handed = false
//! scroll_speed = 1.0             # 0.1 to 10; the scroll amount programs get
//! natural_scroll = false
//! speed = 0.0                    # -1 (slow) to 1 (fast)
//! # left out, each of these is the device's own choice
//! tap_drag = true                # tap, then slide: drags
//! drag_lock = "timeout"          # "off", "timeout" (a lifted finger may come back) or "sticky" (until a tap)
//! tap_buttons = "left-right-middle"   # or "left-middle-right": what 1, 2 and 3 finger taps press
//! scroll_method = "two-finger"   # or "edge" or "none"
//! disable_while_trackpointing = true
//! middle_emulation = false       # left and right together are the middle button (also under [mouse])
//! three_finger_drag = false      # three fingers drag (the desktop swipes then need four)
//!
//! [trackpoint]                   # a pointing stick; a value left out is the one under [mouse]
//! speed = 0.0
//! acceleration = "flat"
//! natural_scroll = false
//! middle_emulation = false
//!
//! [mouse]
//! natural_scroll = false
//! speed = 0.0
//! hide_after = 0                 # seconds still before the pointer is hidden; 0 never
//! hide_while_typing = false      # hidden while keys are typed; back at the next movement, click or scroll
//! # double_click_ms = 500        # 100 to 2000: title bars, the screenshot chooser and GTK programs; left out: as before
//!
//! [touchscreen]
//! enabled = true
//! show_touches = false           # a soft ring under each finger (not in captures, not while locked)
//! hold_right_click = []          # app_id patterns ("*": all) where a finger held still is a right click
//!
//! [lock]
//! notifications = "count"         # while locked: "count" (how many came in), "programs" (their names and counts) or "off"
//! power = true                   # the power button (sleep, restart, shut down) on the lock screen
//! message = ""                    # a line of your own on the lock screen, at most 120 characters are shown
//! media = "controls"              # a playing program's buttons: "controls", "full" (with title and artist) or "off"
//! reveal = false                 # an eye button beside the typed password: held, it shows the characters
//!
//! [power]
//! screen_off_after = 600         # seconds; 0 never
//! dim_strength = 0.5              # 0.1 to 0.9: how dark that dim is
//! dim_before_off = 15            # seconds before that the screens are dimmed; 0 never (needs screen_off_after >= 2 x this)
//! lock_when_idle = true          # lock if the screens went off by idle time and nobody came back
//! lock_delay = 30                # seconds after the screens went off before that lock; 0 to 3600
//! suspend_after = 0              # on mains; seconds, 0 never
//! suspend_after_on_battery = 900
//! suspend_on_lid_close = true    # old form of lid_close: false means "nothing"
//! lid_close = "sleep"            # the lid: "sleep", "lock" (locks and switches the screens off) or "nothing"; wins over the line above
//! power_button = "sleep"         # the power button: "sleep", "hibernate", "menu" (the power menu), "lock", "shutdown" or "nothing"
//! sleep_mode = "sleep"           # what a sleep is: "sleep", or "sleep-then-hibernate" (after systemd's HibernateDelaySec)
//! battery_saver_percent = 20     # on battery at this level: power saver and less light; 0 never, 1 to 50
//! battery_saver_brightness = 70  # the saver's light, in percent of the level before, 30 to 100
//! dim_on_battery = 0             # percent taken off the light when the charger goes, 0 (off) to 60
//! keyboard_light_off_after = 0   # seconds without input, 5 to 3600; 0: only when the screens go off
//! critical_battery = "sleep"     # the battery runs out (a card, then 30 s): "sleep", "hibernate", "shutdown" or "nothing"
//! critical_battery_percent = 3   # the level, 1 to 20, at or below which that starts
//!
//! [programs]
//! terminal = "foot"
//!
//! [windows]
//! shake = true                   # shaking a dragged title bar minimises the others; again brings them back
//! focus = "click"                # or "follows-mouse": the window under the pointer takes the keyboard
//! focus_delay = 150              # follows-mouse: milliseconds the pointer rests first
//! raise_delay = 300              # follows-mouse: milliseconds of rest before the window is raised; left out: never
//! show_size = true               # the size in points is shown while a window is resized
//! show_size_moving = false       # and while it is moved
//! placement = "cascade"          # where a new window opens; or "center" (also written as place)
//! remember = false               # a program's window opens where it was last closed (per app id)
//! snap_layouts = true            # resting on a maximise button, or Super+Z, offers the layouts; a drag to the top shows them
//! edge_resistance = 0            # pixels of push at a shared screen edge before the pointer crosses; 0 off
//! drag_to_desktop = false        # true: a dragged window held at the left or right edge for 0.7 s goes to the next desktop
//! switcher = "thumbnails"        # Alt+Tab: a grid of live pictures; or "list" for the rows
//! switcher_peek = true           # thumbnails: resting on a window for half a second shows it and dims the others
//! taskbar_this_desktop = false   # true: the taskbar lists only the windows of the desktop shown (and those on all)
//! desktop_menu = true            # right click, or a finger held, on the bare wallpaper opens a menu: terminal, files, run, displays, lock
//!
//! [screenshots]
//! folder = "~/Pictures/Screenshots" # a whole path, or starting with ~ or $XDG_PICTURES_DIR; left out: that one
//! copy = true                    # the picture also goes on the clipboard at once
//! card = true                    # a card shows the picture, with Copy, Open, Show in folder and Delete
//!
//! [recording]                    # screen recording (Super+Shift+R, Super+Alt+R) and instant replay
//! folder = "~/Videos/Screen recordings" # as for screenshots ($XDG_VIDEOS_DIR may be used); left out: that one
//! fps = 30                       # 30 or 60 pictures a second
//! computer_sound = true          # what the computer plays is recorded
//! microphone = false             # and the microphone; the taskbar's sign says when it is on
//! pointer = true                 # the pointer is in the recording
//! clicks = false                 # each click and touch draws a ring in the recording
//! countdown = 3                  # seconds counted before the recording starts, 0 to 10
//! encoder = "auto"               # "auto": the graphics card when it can; "software": the processor
//! card = true                    # a card after a recording: its first picture, Open, Show in folder, Delete
//! replay = false                 # instant replay: the last seconds are always kept (in memory) and saved with Super+Alt+G
//! replay_seconds = 30            # 10 to 120
//! min_free_mb = 500              # a recording stops when less than this is free, 100 to 100000
//!
//! [sounds]
//! bell = "sound"                 # a program's system bell: "sound", "flash" (its title bar), or "off"
//!
//! [screens."HDMI-A-1"]           # one screen; each entry may be left out
//! enabled = true
//! mode = "1920x1080@60"
//! position = [1920, 0]
//! scale = 1.25
//! rotate = 90                    # 0, 90, 180 or 270 degrees; flipped = true mirrors it left to right
//! mirror = "DP-1"                # shows that screen's picture instead of a place of its own
//!
//! [window_rules]                 # how a program's new windows start, by its app_id (* and ? are patterns)
//! "org.kde.dolphin" = "maximised"    # or "left", "right"
//! "foot" = { title = "scratch*", size = [800, 500], center = true }   # or a table: see window_rule.rs
//!
//! [shortcuts]                    # replaces the usual keys of that action
//! terminal = "Super+T"
//! close = ["Alt+F4", "Super+Q"]
//! ```

use std::{collections::BTreeMap, path::PathBuf, time::SystemTime};

use serde::Deserialize;
use smithay::input::keyboard::{Keysym, ModifiersState, xkb};

use crate::critical::CriticalBattery;
use crate::power_keys::{LidClose, PowerButton};
use crate::screens::{Rules, Wish, parse_mode};
use crate::access::Access;
use crate::gestures::Gestures;
use crate::wallpaper_choice::{Choice, Choices, MOST_SCREENS as MOST_WALLPAPERS};
use crate::wallpaper_fit::Fit;
use crate::window_rule;

/// More than any hand-written settings file needs.
const MOST_BYTES: u64 = 64 * 1024;
/// The longest delay a setting may ask for, in milliseconds (ten seconds).
const MOST_DELAY_MS: u64 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Terminal,
    Close,
    Maximise,
    Lower,
    Minimise,
    Fullscreen,
    NextWindow,
    /// Alt+` : the windows of the program in use, in the same panel as Alt+Tab.
    NextProgramWindow,
    Screenshot,
    ScreenshotArea,
    /// A picture of the window in use alone (Alt+Print).
    ScreenshotWindow,
    /// Recording: the toolbar to choose what is recorded opens (Super+Shift+R); while recording, the recording stops.
    Record,
    /// The screen under the pointer is recorded at once (Super+Alt+R); while recording, the recording stops.
    RecordScreen,
    /// The last seconds of the instant replay are saved (Super+Alt+G).
    ReplaySave,
    /// Instant replay on or off for this session. No key by default.
    ReplayToggle,
    /// The colour of a pixel is copied (Super+Shift+C).
    PickColour,
    SnapLeft,
    SnapRight,
    Lock,
    NightLight,
    /// The next keyboard layout of `[keyboard] layout`; with one layout nothing happens.
    NextLayout,
    WindowMenu,
    KeepAbove,
    KeepBelow,
    AllDesktops,
    MoveWindow,
    ResizeWindow,
    ShowDesktop,
    Files,
    Run,
    /// Zohara's voice typing: once starts listening, again stops (Super+H).
    VoiceTyping,
    ScreenLeft,
    ScreenRight,
    DesktopLeft,
    DesktopRight,
    /// A new desktop, and the screens go to it (Super+Ctrl+D by default).
    NewDesktop,
    /// The desktop shown is closed; its windows go to the one beside it (Super+Ctrl+F4 by default).
    CloseDesktop,
    /// Counted from 0.
    Desktop(u8),
    /// The focused window goes there and the screens stay.
    ToDesktop(u8),
    CarryLeft,
    CarryRight,
    VolumeUp,
    VolumeDown,
    VolumeMute,
    MicMute,
    BrightnessUp,
    BrightnessDown,
    /// The same keys with Shift: a step of 1% instead of 5%.
    VolumeUpFine,
    VolumeDownFine,
    BrightnessUpFine,
    BrightnessDownFine,
    KeyboardLightUp,
    KeyboardLightDown,
    KeyboardLightToggle,
    /// The media keys, for the player that plays (MPRIS).
    MediaPlayPause,
    MediaPause,
    MediaNext,
    MediaPrevious,
    MediaStop,
    /// The touchpad key: the touchpad off or on, for this session.
    TouchpadToggle,
    TouchpadOn,
    TouchpadOff,
    /// The touch screen off or on, for this session (the quick settings tile; no key by default). See touch_switch.rs.
    TouchscreenToggle,
    /// Super pressed and let go alone. Not a setting: see key_hints.
    StartMenu,
    /// The quick settings of the shell's corner.
    QuickSettings,
    /// The accessibility page of quick settings (Super+Ctrl+A).
    Accessibility,
    /// The keyboard goes to the taskbar's programs, or to the bar's status end.
    TaskbarKeys,
    TrayKeys,
    PowerMenu,
    /// The power button: what `[power] power_button` says, acted on only while the compositor holds logind's block.
    PowerButton,
    /// The list of notifications.
    Notifications,
    /// The clipboard history.
    Clipboard,
    /// The emoji picker.
    Emoji,
    /// The displays panel: which screens are lit (this screen only, extend, second screen only).
    Displays,
    /// The desktop that was shown before the one now (Super+BackSpace by default).
    LastDesktop,
    /// The program in that place of the taskbar (counted from 0): started when pinned and not running, else shown.
    Taskbar(u8),
    /// A normal window takes the height of the screen, or gives it back to its old size (Super+Alt+Up by default).
    MaximiseVertical,
    /// A normal window takes the width of the screen, or gives it back to its old size (Super+Alt+Right by default).
    MaximiseHorizontal,
    /// The snap layouts panel for the window in use (Super+Z by default).
    SnapLayouts,
    /// The window switcher that stays open when the keys are let go (Ctrl+Alt+Tab by default).
    StickySwitcher,
    /// The overview: every window of this desktop as a grid of live pictures (Super+W by default).
    Overview,
    /// Pick a window with the cross pointer and force it to close (Super+Shift+Escape by default).
    ForceClose,
    /// The magnifier one step bigger (Super+equal by default), up to its last step.
    MagnifyIn,
    /// The magnifier one step smaller (Super+minus by default); at the bottom it is off.
    MagnifyOut,
    /// The magnifier off (Super+0 by default).
    MagnifyReset,
    /// The colour filter of the whole screen goes to the next one (Super+Alt+c by default); after the last, none.
    ColourFilter,
    /// The list of the shortcuts (Super+slash or Super+F1 by default).
    Shortcuts,
    /// The window that chooses the wallpaper.
    Wallpaper,
    /// The on-screen keyboard is shown, or hidden if it is shown (Super+Ctrl+O by default).
    OnScreenKeyboard,
    /// The screen keeps the turn it has while the laptop is turned, or follows it again (Super+O by default).
    RotationLock,
}

impl Action {
    /// The sound and screen-light keys: they change nothing that can be read, so they work on the lock screen too.
    pub fn works_locked(self) -> bool {
        // the magnifier and the colour filter change only how the lock screen looks, and help people who need them to
        // unlock; so does the next layout, without which a password of another alphabet cannot be typed
        self.media().is_some() || self.view_only() || self.touchpad() || self == Self::NextLayout || self == Self::PowerButton
    }

    /// Changes only how the picture looks: it closes no menu or overview, which the person may want to read.
    pub fn view_only(self) -> bool {
        matches!(self, Self::MagnifyIn | Self::MagnifyOut | Self::MagnifyReset | Self::ColourFilter)
    }

    /// The touchpad key, in its three forms.
    pub fn touchpad(self) -> bool {
        matches!(self, Self::TouchpadToggle | Self::TouchpadOn | Self::TouchpadOff)
    }

    /// The keys that step a level go on while they are held. The others act once a press.
    pub fn repeats_when_held(self) -> bool {
        matches!(
            self,
            Self::VolumeUp
                | Self::VolumeDown
                | Self::VolumeUpFine
                | Self::VolumeDownFine
                | Self::BrightnessUp
                | Self::BrightnessDown
                | Self::BrightnessUpFine
                | Self::BrightnessDownFine
                | Self::KeyboardLightUp
                | Self::KeyboardLightDown
        )
    }

    /// What `zohara-shell --media` is told for this action.
    pub fn media(self) -> Option<&'static str> {
        Some(match self {
            Self::VolumeUp => "volume-up",
            Self::VolumeDown => "volume-down",
            Self::VolumeMute => "volume-mute",
            Self::MicMute => "mic-mute",
            Self::BrightnessUp => "brightness-up",
            Self::BrightnessDown => "brightness-down",
            Self::VolumeUpFine => "volume-up-fine",
            Self::VolumeDownFine => "volume-down-fine",
            Self::BrightnessUpFine => "brightness-up-fine",
            Self::BrightnessDownFine => "brightness-down-fine",
            Self::KeyboardLightUp => "kbd-light-up",
            Self::KeyboardLightDown => "kbd-light-down",
            Self::KeyboardLightToggle => "kbd-light-toggle",
            Self::MediaPlayPause => "media-play-pause",
            Self::MediaPause => "media-pause",
            Self::MediaNext => "media-next",
            Self::MediaPrevious => "media-previous",
            Self::MediaStop => "media-stop",
            _ => return None,
        })
    }

    pub(crate) fn named(name: &str) -> Option<Self> {
        Some(match name {
            "terminal" => Self::Terminal,
            "close" => Self::Close,
            "maximise" => Self::Maximise,
            "lower" => Self::Lower,
            "minimise" => Self::Minimise,
            "fullscreen" => Self::Fullscreen,
            "next-window" => Self::NextWindow,
            "next-program-window" => Self::NextProgramWindow,
            "screenshot" => Self::Screenshot,
            "screenshot-area" => Self::ScreenshotArea,
            "screenshot-window" => Self::ScreenshotWindow,
            "record" => Self::Record,
            "record-screen" => Self::RecordScreen,
            "replay-save" => Self::ReplaySave,
            "replay-toggle" => Self::ReplayToggle,
            "pick-colour" => Self::PickColour,
            "snap-left" => Self::SnapLeft,
            "snap-right" => Self::SnapRight,
            "lock" => Self::Lock,
            "night-light" => Self::NightLight,
            "next-layout" => Self::NextLayout,
            "window-menu" => Self::WindowMenu,
            "keep-above" => Self::KeepAbove,
            "keep-below" => Self::KeepBelow,
            "all-desktops" => Self::AllDesktops,
            "move-window" => Self::MoveWindow,
            "resize-window" => Self::ResizeWindow,
            "show-desktop" => Self::ShowDesktop,
            "files" => Self::Files,
            "run" => Self::Run,
            "voice-typing" => Self::VoiceTyping,
            "screen-left" => Self::ScreenLeft,
            "screen-right" => Self::ScreenRight,
            "desktop-left" => Self::DesktopLeft,
            "desktop-right" => Self::DesktopRight,
            "new-desktop" => Self::NewDesktop,
            "close-desktop" => Self::CloseDesktop,
            "desktop-1" => Self::Desktop(0),
            "desktop-2" => Self::Desktop(1),
            "desktop-3" => Self::Desktop(2),
            "desktop-4" => Self::Desktop(3),
            "to-desktop-1" => Self::ToDesktop(0),
            "to-desktop-2" => Self::ToDesktop(1),
            "to-desktop-3" => Self::ToDesktop(2),
            "to-desktop-4" => Self::ToDesktop(3),
            "carry-left" => Self::CarryLeft,
            "carry-right" => Self::CarryRight,
            "volume-up" => Self::VolumeUp,
            "volume-down" => Self::VolumeDown,
            "volume-mute" => Self::VolumeMute,
            "mic-mute" => Self::MicMute,
            "brightness-up" => Self::BrightnessUp,
            "brightness-down" => Self::BrightnessDown,
            "volume-up-fine" => Self::VolumeUpFine,
            "volume-down-fine" => Self::VolumeDownFine,
            "brightness-up-fine" => Self::BrightnessUpFine,
            "brightness-down-fine" => Self::BrightnessDownFine,
            "keyboard-light-up" => Self::KeyboardLightUp,
            "keyboard-light-down" => Self::KeyboardLightDown,
            "keyboard-light-toggle" => Self::KeyboardLightToggle,
            "media-play-pause" => Self::MediaPlayPause,
            "media-pause" => Self::MediaPause,
            "media-next" => Self::MediaNext,
            "media-previous" => Self::MediaPrevious,
            "media-stop" => Self::MediaStop,
            "touchpad-toggle" => Self::TouchpadToggle,
            "touchpad-on" => Self::TouchpadOn,
            "touchpad-off" => Self::TouchpadOff,
            "touchscreen-toggle" => Self::TouchscreenToggle,
            "quick-settings" => Self::QuickSettings,
            "accessibility" => Self::Accessibility,
            "start-menu" => Self::StartMenu,
            "power-menu" => Self::PowerMenu,
            "taskbar-keys" => Self::TaskbarKeys,
            "tray-keys" => Self::TrayKeys,
            "power-button" => Self::PowerButton,
            "notifications" => Self::Notifications,
            "clipboard" => Self::Clipboard,
            "emoji" => Self::Emoji,
            "displays" => Self::Displays,
            "last-desktop" => Self::LastDesktop,
            "maximise-vertical" => Self::MaximiseVertical,
            "maximise-horizontal" => Self::MaximiseHorizontal,
            "snap-layouts" => Self::SnapLayouts,
            "overview" => Self::Overview,
            "sticky-switcher" => Self::StickySwitcher,
            "force-close" => Self::ForceClose,
            "magnify-in" => Self::MagnifyIn,
            "magnify-out" => Self::MagnifyOut,
            "magnify-reset" => Self::MagnifyReset,
            "colour-filter" => Self::ColourFilter,
            "shortcuts" => Self::Shortcuts,
            "wallpaper" => Self::Wallpaper,
            "on-screen-keyboard" => Self::OnScreenKeyboard,
            "rotation-lock" => Self::RotationLock,
            _ => return taskbar_named(name),
        })
    }
}

/// `taskbar-1` to `taskbar-9`: the place on the taskbar, counted from 1 in the name.
fn taskbar_named(name: &str) -> Option<Action> {
    let n: u8 = name.strip_prefix("taskbar-")?.parse().ok()?;
    (1..=9).contains(&n).then(|| Action::Taskbar(n - 1))
}

const USUAL: &[(Action, &str)] = &[
    (Action::Terminal, "Super+Return"),
    (Action::Close, "Alt+F4"),
    (Action::Close, "Super+Q"),
    (Action::Maximise, "Super+Up"),
    (Action::Lower, "Super+Down"),
    (Action::Minimise, "Super+M"),
    (Action::Fullscreen, "Super+F"),
    (Action::NextWindow, "Alt+Tab"),
    (Action::NextWindow, "Super+Tab"),
    (Action::NextWindow, "Alt+Shift+Tab"),
    (Action::NextWindow, "Super+Shift+Tab"),
    (Action::NextProgramWindow, "Alt+grave"),
    (Action::NextProgramWindow, "Alt+Shift+grave"),
    (Action::Screenshot, "Print"),
    (Action::ScreenshotArea, "Super+Shift+S"),
    (Action::ScreenshotWindow, "Alt+Print"),
    (Action::Record, "Super+Shift+R"),
    (Action::RecordScreen, "Super+Alt+R"),
    (Action::ReplaySave, "Super+Alt+G"),
    (Action::PickColour, "Super+Shift+C"),
    (Action::SnapLeft, "Super+Left"),
    (Action::SnapRight, "Super+Right"),
    (Action::Lock, "Super+L"),
    (Action::NightLight, "Super+N"),
    (Action::NextLayout, "Super+Space"),
    (Action::WindowMenu, "Alt+Space"),
    (Action::ShowDesktop, "Super+D"),
    (Action::Files, "Super+E"),
    (Action::Run, "Super+R"),
    (Action::VoiceTyping, "Super+H"),
    (Action::ScreenLeft, "Super+Shift+Left"),
    (Action::ScreenRight, "Super+Shift+Right"),
    (Action::DesktopLeft, "Super+Ctrl+Left"),
    (Action::DesktopRight, "Super+Ctrl+Right"),
    (Action::NewDesktop, "Super+Ctrl+D"),
    (Action::CloseDesktop, "Super+Ctrl+F4"),
    (Action::Desktop(0), "Super+1"),
    (Action::Desktop(1), "Super+2"),
    (Action::Desktop(2), "Super+3"),
    (Action::Desktop(3), "Super+4"),
    (Action::ToDesktop(0), "Super+Shift+1"),
    (Action::ToDesktop(1), "Super+Shift+2"),
    (Action::ToDesktop(2), "Super+Shift+3"),
    (Action::ToDesktop(3), "Super+Shift+4"),
    (Action::CarryLeft, "Super+Ctrl+Shift+Left"),
    (Action::CarryRight, "Super+Ctrl+Shift+Right"),
    (Action::VolumeUp, "XF86AudioRaiseVolume"),
    (Action::VolumeDown, "XF86AudioLowerVolume"),
    (Action::VolumeMute, "XF86AudioMute"),
    (Action::MicMute, "XF86AudioMicMute"),
    (Action::BrightnessUp, "XF86MonBrightnessUp"),
    (Action::BrightnessDown, "XF86MonBrightnessDown"),
    (Action::VolumeUpFine, "Shift+XF86AudioRaiseVolume"),
    (Action::VolumeDownFine, "Shift+XF86AudioLowerVolume"),
    (Action::BrightnessUpFine, "Shift+XF86MonBrightnessUp"),
    (Action::BrightnessDownFine, "Shift+XF86MonBrightnessDown"),
    (Action::KeyboardLightUp, "XF86KbdBrightnessUp"),
    (Action::KeyboardLightDown, "XF86KbdBrightnessDown"),
    (Action::KeyboardLightToggle, "XF86KbdLightOnOff"),
    (Action::MediaPlayPause, "XF86AudioPlay"),
    (Action::MediaPause, "XF86AudioPause"),
    (Action::MediaNext, "XF86AudioNext"),
    (Action::MediaPrevious, "XF86AudioPrev"),
    (Action::MediaStop, "XF86AudioStop"),
    (Action::TouchpadToggle, "XF86TouchpadToggle"),
    (Action::TouchpadOn, "XF86TouchpadOn"),
    (Action::TouchpadOff, "XF86TouchpadOff"),
    (Action::QuickSettings, "Super+A"),
    (Action::Accessibility, "Super+Ctrl+A"),
    (Action::PowerMenu, "Super+X"),
    (Action::StartMenu, "Super+S"),
    (Action::TaskbarKeys, "Super+T"),
    (Action::TrayKeys, "Super+B"),
    (Action::PowerButton, "XF86PowerOff"),
    (Action::Notifications, "Super+Shift+N"),
    (Action::Clipboard, "Super+V"),
    (Action::Emoji, "Super+period"),
    (Action::Displays, "Super+P"),
    (Action::LastDesktop, "Super+BackSpace"),
    (Action::Taskbar(0), "Super+Alt+1"),
    (Action::Taskbar(1), "Super+Alt+2"),
    (Action::Taskbar(2), "Super+Alt+3"),
    (Action::Taskbar(3), "Super+Alt+4"),
    (Action::Taskbar(4), "Super+Alt+5"),
    (Action::Taskbar(5), "Super+Alt+6"),
    (Action::Taskbar(6), "Super+Alt+7"),
    (Action::Taskbar(7), "Super+Alt+8"),
    (Action::Taskbar(8), "Super+Alt+9"),
    (Action::MaximiseVertical, "Super+Alt+Up"),
    (Action::MaximiseHorizontal, "Super+Alt+Right"),
    (Action::SnapLayouts, "Super+Z"),
    (Action::Overview, "Super+W"),
    (Action::StickySwitcher, "Ctrl+Alt+Tab"),
    (Action::ForceClose, "Super+Shift+Escape"),
    (Action::MagnifyIn, "Super+equal"),
    // "plus" is Shift and "equal" on some layouts and a key of its own on others
    (Action::MagnifyIn, "Super+Shift+equal"),
    (Action::MagnifyIn, "Super+plus"),
    (Action::MagnifyIn, "Super+KP_Add"),
    (Action::MagnifyOut, "Super+minus"),
    (Action::MagnifyOut, "Super+KP_Subtract"),
    (Action::MagnifyReset, "Super+0"),
    (Action::ColourFilter, "Super+Alt+c"),
    (Action::OnScreenKeyboard, "Super+Ctrl+O"),
    (Action::RotationLock, "Super+O"),
    (Action::Shortcuts, "Super+slash"),
    // the slash is behind Shift on some layouts; F1 is a key of its own on every one
    (Action::Shortcuts, "Super+F1"),
];

/// When a shortcut written with a word before it acts: "Release:Super+X" or "Hold:Super+X".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Release,
    Hold,
}

/// The word before the colon, if there is one, and the keys.
fn timed_keys(text: &str) -> Result<(Option<When>, &str), String> {
    let Some((word, keys)) = text.split_once(':') else { return Ok((None, text)) };
    match word.trim().to_ascii_lowercase().as_str() {
        "release" => Ok((Some(When::Release), keys)),
        "hold" => Ok((Some(When::Hold), keys)),
        _ => Err(format!("\"{text}\" starts with something other than Release: or Hold:")),
    }
}

/// A key with the modifiers that go with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chord {
    ctrl: bool,
    alt: bool,
    shift: bool,
    logo: bool,
    key: Keysym,
}

impl Chord {
    fn parse(text: &str) -> Result<Self, String> {
        let mut chord = Chord { ctrl: false, alt: false, shift: false, logo: false, key: Keysym::NoSymbol };
        let mut parts = text.split('+').map(str::trim).peekable();
        while let Some(part) = parts.next() {
            if parts.peek().is_some() {
                match part.to_ascii_lowercase().as_str() {
                    "ctrl" | "control" => chord.ctrl = true,
                    "alt" => chord.alt = true,
                    "shift" => chord.shift = true,
                    "super" | "meta" | "win" => chord.logo = true,
                    _ => return Err(format!("\"{part}\" in \"{text}\" is not Ctrl, Alt, Shift or Super")),
                }
            } else {
                // letters are written either way round; they are matched without Shift
                let name = if part.chars().count() == 1 { part.to_ascii_lowercase() } else { part.to_string() };
                let mut key = xkb::keysym_from_name(&name, xkb::KEYSYM_NO_FLAGS);
                if key == Keysym::NoSymbol {
                    key = xkb::keysym_from_name(&name, xkb::KEYSYM_CASE_INSENSITIVE);
                }
                if key == Keysym::NoSymbol {
                    return Err(format!("\"{part}\" in \"{text}\" is not the name of a key"));
                }
                chord.key = key;
            }
        }
        // a plain letter or digit as a shortcut would take that character away from every program
        let types_text = chord.key.key_char().is_some_and(|c| !c.is_control());
        if types_text && !(chord.ctrl || chord.alt || chord.logo) {
            return Err(format!("\"{text}\" needs Ctrl, Alt or Super, or programs could not type it"));
        }
        Ok(chord)
    }

    /// As a person writes it: "Super+Shift+Left".
    pub fn text(&self) -> String {
        let mut words: Vec<String> = [(self.logo, "Super"), (self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift")]
            .into_iter()
            .filter(|(held, _)| *held)
            .map(|(_, name)| name.to_owned())
            .collect();
        words.push(crate::shortcut_sheet::key_text(&xkb::keysym_get_name(self.key)));
        words.join("+")
    }

    pub fn matches(&self, mods: &ModifiersState, key: Keysym) -> bool {
        self.key == key && self.ctrl == mods.ctrl && self.alt == mods.alt && self.shift == mods.shift && self.logo == mods.logo
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Display {
    /// Not set: the size chosen elsewhere (`ZOHARA_DEFAULT_SCALE`), else 1.
    pub scale: Option<Number>,
    /// When the built-in screen turns with the laptop: "tablet" (the default, while tablet mode is on), "always" or
    /// "never". Not set: "tablet".
    pub auto_rotate: Option<String>,
}

/// A number written with or without a decimal point.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Number {
    Whole(i64),
    Part(f64),
}

impl Number {
    pub fn value(self) -> f64 {
        match self {
            Number::Whole(n) => n as f64,
            Number::Part(n) => n,
        }
    }
}

/// A size of everything the screen can be shown at: 1 to 3 in quarters.
pub fn usable_scale(scale: f64) -> bool {
    (1.0..=3.0).contains(&scale) && (scale * 4.0).fract() == 0.0
}

/// When the night light comes on by itself.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Schedule {
    #[default]
    Off,
    Sunset,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct NightLight {
    pub on: bool,
    /// In kelvin: 6500 is daylight, lower is warmer.
    pub temperature: u32,
    pub schedule: Schedule,
    /// "HH:MM", for `custom`.
    pub from: String,
    pub to: String,
    /// For `sunset`: where the sun is. Both or neither.
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}

impl Default for NightLight {
    fn default() -> Self {
        Self {
            on: false,
            temperature: crate::night::USUAL,
            schedule: Schedule::Off,
            from: "19:00".into(),
            to: "07:00".into(),
            latitude: None,
            longitude: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Appearance {
    /// A PNG or JPEG file, a video (mp4, webm, mkv, mov, gif), or a Plasma wallpaper folder. Empty or not set:
    /// `ZOHARA_WALLPAPER`.
    pub wallpaper: Option<String>,
    /// The most frames a second of a video wallpaper, 5 to 60. Not set: 60, so a video plays at its own rate.
    pub video_fps: Option<u8>,
    /// How fast a video wallpaper plays, 0.25 to 2. Not set: as in Plasma, else its own speed.
    pub video_speed: Option<f64>,
    /// A video wallpaper stops while a maximised or full-screen window covers its screen. Not set: yes.
    pub video_pause_covered: Option<bool>,
    /// A video wallpaper stops whenever the computer runs on its battery. Not set: no, it goes by the two below.
    pub video_pause_on_battery: Option<bool>,
    /// At this battery level and below a video wallpaper has 30 frames a second at most. Not set: 30; 0: never.
    pub video_battery_half: Option<u8>,
    /// At this level and below it stops, with a message, and a still picture is shown. Not set: 20; 0: never.
    pub video_battery_rest: Option<u8>,
    /// How it lies on a screen of another shape. Not set: it covers the screen.
    pub wallpaper_fit: Option<Fit>,
    /// `#rrggbb`: the colour where the picture does not reach. Not set: black.
    pub wallpaper_colour: Option<String>,
    /// A folder whose pictures take turns as the wallpaper (slideshow.rs). Empty or not set: none.
    pub slideshow: Option<String>,
    /// Seconds from one picture to the next. Not set: half an hour.
    pub slideshow_every: Option<u32>,
    /// The pictures come in no order. Not set: in the order of their names.
    pub slideshow_shuffle: Option<bool>,
    /// Windows and menus fade and move as they come and go. Not set: yes.
    pub animations: Option<bool>,
    /// How round the corners of framed windows are, in points; 0 is square. Not set: 8.
    pub corner_radius: Option<u8>,
    /// After a window is snapped to a half, the other windows are offered for the free half. Not set: yes.
    pub snap_assist: Option<bool>,
    /// While a modal dialog is open over its parent, the parent is dimmed behind it. Off unless set.
    pub dim_parent: bool,
    /// The windows that are not in use are dimmed. Off unless set.
    pub dim_inactive: bool,
    /// The size of all text, as a factor of the usual one (`text_size`). Not set: 1.
    pub text_scale: Option<f64>,
    /// How many times faster than usual windows and desktops move (0.25 to 4). Not set: 1.
    pub animation_speed: Option<Number>,
    /// How windows come and go: "rise", "drop", "from-left", "from-right", "fade" or "none"; minimising also "to-button",
    /// which it is when not set.
    pub open_animation: crate::animation::Way,
    pub close_animation: crate::animation::Way,
    pub minimise_animation: Option<crate::animation::Way>,
    /// How dark a dimmed window is (`dim_inactive`, `dim_parent`), 0.1 to 0.9. Not set: 0.4.
    pub dim_strength: Option<f64>,
    /// Framed windows throw a shadow. Not set: yes. The rest: how far it reaches in points (24), how dark it is from 0
    /// to 1 (0.35), and its colour (`"#000000"`).
    pub shadow: Option<bool>,
    pub shadow_size: Option<u8>,
    pub shadow_strength: Option<f64>,
    pub shadow_colour: Option<String>,
}

impl Appearance {
    pub fn snap_assist(&self) -> bool {
        self.snap_assist != Some(false)
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Keyboard {
    pub layout: String,
    pub variant: String,
    pub options: String,
    pub repeat_rate: i32,
    pub repeat_delay: i32,
    /// Num Lock at the start of the session. None: as it is.
    pub num_lock: Option<bool>,
    /// Each window keeps the layout it was left with; a new one starts with the first.
    pub per_window: bool,
    /// When the on-screen keyboard comes by itself: `auto`, `always` or `never`.
    pub on_screen: String,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self { layout: String::new(), variant: String::new(), options: String::new(), repeat_rate: 25, repeat_delay: 200, num_lock: None, per_window: false, on_screen: "auto".into() }
    }
}

/// Which changes show a card on the screen.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Notices {
    pub desktop: bool,
    pub caps_lock: bool,
    pub num_lock: bool,
    pub layout: bool,
    pub microphone: bool,
    pub keyboard_light: bool,
    pub touchpad: bool,
    pub touchscreen: bool,
    pub rotation_lock: bool,
    pub media: bool,
    /// "Charger connected" and "On battery".
    pub charger: bool,
}

impl Default for Notices {
    fn default() -> Self {
        Self { desktop: true, caps_lock: true, num_lock: true, layout: true, microphone: true, keyboard_light: true, touchpad: true, touchscreen: true, rotation_lock: true, media: true, charger: true }
    }
}

impl Notices {
    /// Whether the card of this key's change is wanted. Volume and the screen's light have no switch.
    pub fn after(&self, action: Action) -> bool {
        match action {
            Action::MicMute => self.microphone,
            Action::KeyboardLightUp | Action::KeyboardLightDown | Action::KeyboardLightToggle => self.keyboard_light,
            Action::MediaPlayPause | Action::MediaPause | Action::MediaNext | Action::MediaPrevious | Action::MediaStop => self.media,
            Action::TouchpadToggle | Action::TouchpadOn | Action::TouchpadOff => self.touchpad,
            Action::TouchscreenToggle => self.touchscreen,
            Action::RotationLock => self.rotation_lock,
            _ => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Tablet {
    /// Tablet mode: `auto` (the lid switch of libinput), `on` or `off`.
    pub mode: String,
}

impl Default for Tablet {
    fn default() -> Self {
        Self { mode: "auto".into() }
    }
}

/// The touch screen: on, unless `enabled` is false in the settings. A choice made later lasts for the session only.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Touchscreen {
    pub enabled: bool,
    /// A soft ring under each finger. Off unless set.
    pub show_touches: bool,
    /// app_id patterns of the programs in which a held finger is a right click; "*" for all. Empty: none.
    pub hold_right_click: Vec<String>,
}

impl Default for Touchscreen {
    fn default() -> Self {
        Self { enabled: true, show_touches: false, hold_right_click: Vec::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Pointing {
    /// A tap counts as a click (touchpads).
    pub tap: bool,
    /// The touchpad ignores touches while keys are typed (touchpads).
    pub disable_while_typing: bool,
    /// The touchpad is off while a mouse is plugged in (touchpads).
    pub off_with_mouse: bool,
    /// Two fingers, or a press in the bottom-right corner (touchpads).
    pub secondary_click: SecondaryClick,
    /// None: the device's own choice.
    pub acceleration: Option<Acceleration>,
    /// The left button is the main one (mouse and touchpad).
    pub left_handed: bool,
    /// Factor on the scroll amounts sent to programs, 0.1 to 10 (mouse and touchpad).
    pub scroll_speed: f64,
    pub natural_scroll: bool,
    pub speed: f64,
    /// Seconds without a movement before the pointer is hidden; 0: never. Mouse only.
    pub hide_after: u64,
    /// The pointer is hidden while keys are typed. Mouse only.
    pub hide_while_typing: bool,
    /// The pointer's theme, by the name of its folder. None: `XCURSOR_THEME`, or the system's. Mouse only.
    pub pointer_theme: Option<String>,
    /// The time two clicks may be apart to count as one double click, in milliseconds: title bars, the screenshot
    /// chooser and GTK programs. None: each as before. Mouse only.
    pub double_click_ms: Option<u32>,
    /// Left and right together make a middle button. None: the device's own choice (mouse and touchpad).
    pub middle_emulation: Option<bool>,
    /// Tap, then slide, drags. None here and below: the device's own choice. Touchpads only.
    pub tap_drag: Option<bool>,
    pub drag_lock: Option<DragLock>,
    pub tap_buttons: Option<TapButtons>,
    pub scroll_method: Option<ScrollBy>,
    pub disable_while_trackpointing: Option<bool>,
    pub three_finger_drag: bool,
}

impl Default for Pointing {
    fn default() -> Self {
        Self { tap: true, disable_while_typing: true, off_with_mouse: false, secondary_click: SecondaryClick::Corner, acceleration: None, left_handed: false, scroll_speed: 1.0, natural_scroll: false, speed: 0.0, hide_after: 0, hide_while_typing: false, middle_emulation: None, tap_drag: None, drag_lock: None, tap_buttons: None, scroll_method: None, disable_while_trackpointing: None, three_finger_drag: false, double_click_ms: None, pointer_theme: None }
    }
}

/// The lock screen: what the shell may say while the screen is locked, and whether it has the power buttons.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Lock {
    /// `count`, `programs` or `off`. Only counts or program names: never the text of a notification.
    pub notifications: String,
    /// The power button on the lock screen.
    pub power: bool,
    /// The person's own line on the lock screen; only the first 120 characters are shown.
    pub message: String,
    /// `controls`, `full` or `off`: what the lock screen offers for a media player.
    pub media: String,
    /// An eye button beside the typed password: held, it shows the characters. Off unless set.
    pub reveal: bool,
}

impl Default for Lock {
    fn default() -> Self {
        Self { notifications: "count".into(), power: true, message: String::new(), media: "controls".into(), reveal: false }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Power {
    /// Seconds without a key, movement or touch before the screens go off. 0: never.
    pub screen_off_after: u64,
    /// Seconds without input before the machine suspends, on mains and on battery. 0: never.
    pub suspend_after: u64,
    pub suspend_after_on_battery: u64,
    /// Suspend when the lid closes (not with a second screen). `logind`'s own lid setting acts as well.
    pub suspend_on_lid_close: bool,
    /// `sleep`, `hibernate`, `menu`, `lock`, `shutdown` or `nothing`: see `power_keys::PowerButton`.
    pub power_button: String,
    /// `sleep` or `sleep-then-hibernate`: see `sleep::sleep_method`.
    pub sleep_mode: String,
    /// Set only when written: then it wins over `suspend_on_lid_close`.
    pub lid_close: Option<String>,
    /// `sleep`, `hibernate`, `shutdown` or `nothing` when the battery runs out: see `critical::CriticalBattery`.
    pub critical_battery: String,
    /// The level, 1 to 20 per cent, at or below which the battery counts as running out.
    pub critical_battery_percent: u64,
    /// Seconds before `screen_off_after` in which the screens are covered at half strength. 0: never.
    pub dim_before_off: u64,
    /// How dark that dim is, 0.1 to 0.9. Not set: 0.5.
    pub dim_strength: Option<f64>,
    /// Lock once the screens went off by idle time and `lock_delay` more seconds passed with nobody back.
    pub lock_when_idle: bool,
    pub lock_delay: u64,
    /// On battery, the level at or below which the saver starts (0: never): see `power_events.rs`.
    pub battery_saver_percent: u64,
    /// The saver's brightness, in percent of what it was.
    pub battery_saver_brightness: u64,
    /// Percent taken off the brightness when the charger goes (0: nothing).
    pub dim_on_battery: u64,
    /// Seconds without input before the keyboard light goes out (0: only with the screens).
    pub keyboard_light_off_after: u64,
}

impl Default for Power {
    fn default() -> Self {
        Self {
            screen_off_after: 600,
            suspend_after: 0,
            suspend_after_on_battery: 900,
            suspend_on_lid_close: true,
            power_button: "sleep".into(),
            sleep_mode: "sleep".into(),
            lid_close: None,
            critical_battery: "sleep".into(),
            critical_battery_percent: 3,
            dim_before_off: 15,
            dim_strength: None,
            lock_when_idle: true,
            lock_delay: 30,
            battery_saver_percent: 20,
            battery_saver_brightness: 70,
            dim_on_battery: 0,
            keyboard_light_off_after: 0,
        }
    }
}

impl Power {
    /// What the power button does. Checked when read, so an unknown word cannot get here.
    pub fn button(&self) -> PowerButton {
        PowerButton::parse(&self.power_button).unwrap_or(PowerButton::Sleep)
    }

    /// Whether a sleep is to turn into hibernation later.
    pub fn then_hibernates(&self) -> bool {
        self.sleep_mode == "sleep-then-hibernate"
    }

    /// The saver level, 0 (never) to 50 per cent.
    pub fn saver_percent(&self) -> u8 {
        self.battery_saver_percent.min(50) as u8
    }

    /// What the lid does: `lid_close` when it is written, else the old switch (false means nothing).
    pub fn lid(&self) -> LidClose {
        match &self.lid_close {
            Some(word) => LidClose::parse(word).unwrap_or(LidClose::Sleep),
            None if self.suspend_on_lid_close => LidClose::Sleep,
            None => LidClose::Nothing,
        }
    }

    /// What a battery that runs out does. Checked when read, so an unknown word cannot get here.
    pub fn critical(&self) -> CriticalBattery {
        CriticalBattery::parse(&self.critical_battery).unwrap_or(CriticalBattery::Sleep)
    }

    /// The level at or below which the battery runs out, clamped to 1 to 20 per cent.
    pub fn critical_percent(&self) -> u8 {
        self.critical_battery_percent.clamp(1, 20) as u8
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Programs {
    pub terminal: Option<String>,
}

/// One screen, by its name (`HDMI-A-1`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct ScreenEntry {
    enabled: Option<bool>,
    mode: Option<String>,
    position: Option<[i32; 2]>,
    scale: Option<Number>,
    rotate: Option<u32>,
    flipped: Option<bool>,
    mirror: Option<String>,
}

/// How pointer movement speeds up: adaptive (faster for quick moves) or flat (the same at any speed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Acceleration {
    Adaptive,
    Flat,
}

/// How the touchpad makes its secondary (right) click.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecondaryClick {
    TwoFingers,
    Corner,
}

/// Whether a tap-and-drag holds on while the finger is lifted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DragLock {
    Off,
    Timeout,
    Sticky,
}

/// What a tap with one, two and three fingers presses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TapButtons {
    LeftRightMiddle,
    LeftMiddleRight,
}

/// How a touchpad scrolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScrollBy {
    TwoFinger,
    Edge,
    None,
}

/// A pointing stick: a value left out is the mouse's.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Trackpoint {
    pub speed: Option<f64>,
    pub acceleration: Option<Acceleration>,
    pub natural_scroll: Option<bool>,
    pub middle_emulation: Option<bool>,
}

/// How the window under the pointer gets the keyboard. `hover` is read as `follows-mouse`, as it was written before.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Focus {
    #[default]
    Click,
    #[serde(alias = "hover")]
    FollowsMouse,
}

/// Where a new window opens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    /// As it always has: a little further down and across for each new window.
    #[default]
    Cascade,
    Center,
}

/// `[windows] drag_snap`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DragSnap {
    #[default]
    All,
    /// Halves and quarters at the left and right edges; the top does nothing.
    Sides,
    Off,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Windows {
    /// Shaking a dragged title bar minimises the others, and shaking again brings them back. Not set: yes.
    pub shake: Option<bool>,
    pub focus: Focus,
    /// Milliseconds the pointer rests on a window before it takes the keyboard (`follows-mouse`). Not set: 150.
    pub focus_delay: Option<u64>,
    /// Milliseconds the pointer rests on a window before it is raised (`follows-mouse` only). Not set: never.
    pub raise_delay: Option<u64>,
    /// The size of a window is shown in points while it is resized. Not set: yes. Moving shows no label.
    pub show_size: Option<bool>,
    /// The size is shown while a window is moved too. Off unless set.
    pub show_size_moving: bool,
    /// Where a new window opens: `placement` is read as well, as it is in the config reference.
    #[serde(alias = "placement")]
    pub place: Place,
    /// A program's window opens at the size and place it was last closed at. Off unless set.
    pub remember: bool,
    /// Resting on a maximise button, or Super+Z, offers the snap layouts; a drag to the top of the screen shows them too.
    /// Not set: yes.
    pub snap_layouts: Option<bool>,
    /// What a window dragged to the edge of the screen does: halves, quarters and the whole screen, only the sides, or
    /// nothing. The snap layouts at the top are `snap_layouts`.
    pub drag_snap: DragSnap,
    /// Pixels of push at an edge shared with another screen before the pointer goes over. 0 (the default) is off.
    pub edge_resistance: u32,
    /// A dragged window held at the left or right edge of the screens goes to that desktop. Off unless set.
    pub drag_to_desktop: bool,
    /// What Alt+Tab shows: live pictures in a grid, or rows. Not set: thumbnails.
    pub switcher: SwitcherLook,
    /// The choice rests on a window for half a second and that window is shown, the others dimmed (thumbnails only).
    /// Not set: yes.
    pub switcher_peek: Option<bool>,
    /// The taskbar lists only the windows of the desktop shown, and those on all desktops. Off unless set.
    pub taskbar_this_desktop: bool,
    /// A right click, or a finger held, on the bare wallpaper opens the desktop menu. Not set: yes.
    pub desktop_menu: Option<bool>,
}

/// What the window switcher shows: `[windows] switcher`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SwitcherLook {
    /// Cells with a live picture and the title of each window.
    #[default]
    Thumbnails,
    /// The rows of titles, as before.
    List,
}

impl Windows {
    pub fn shake(&self) -> bool {
        self.shake != Some(false)
    }

    /// How long the pointer rests before the keyboard follows it.
    pub fn focus_delay(&self) -> std::time::Duration {
        std::time::Duration::from_millis(self.focus_delay.unwrap_or(150).min(MOST_DELAY_MS))
    }

    /// How long the pointer rests before the window is raised, or None when it is never raised by resting.
    pub fn raise_delay(&self) -> Option<std::time::Duration> {
        self.raise_delay.map(|ms| std::time::Duration::from_millis(ms.min(MOST_DELAY_MS)))
    }

    pub fn show_size(&self) -> bool {
        self.show_size != Some(false)
    }

    pub fn snap_layouts(&self) -> bool {
        self.snap_layouts != Some(false)
    }

    pub fn switcher_peek(&self) -> bool {
        self.switcher_peek != Some(false)
    }

    pub fn desktop_menu(&self) -> bool {
        self.desktop_menu != Some(false)
    }
}

/// What a program's system bell does: `[sounds] bell`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Bell {
    /// A short sound from the sound theme, at most a few a second.
    #[default]
    Sound,
    /// The title bar of the window that rang flashes.
    Flash,
    Off,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Sounds {
    pub bell: Bell,
}

/// How many desktops there are, their names in order (a name not given is "Desktop" and its number), and whether they
/// come and go by themselves. Names have their control characters taken out and are kept short.
/// What becomes of a screenshot (`shots`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Screenshots {
    /// Empty: `Screenshots` in the pictures folder. One that cannot be used is said so when a picture is taken.
    pub folder: String,
    pub copy: bool,
    pub card: bool,
}

impl Default for Screenshots {
    fn default() -> Self {
        Self { folder: String::new(), copy: true, card: true }
    }
}

/// Screen recording and instant replay (`record`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Recording {
    /// Empty: `Screen recordings` in the videos folder. One that cannot be used is said so when a recording starts.
    pub folder: String,
    pub fps: u32,
    pub computer_sound: bool,
    pub microphone: bool,
    pub pointer: bool,
    pub clicks: bool,
    pub countdown: u32,
    /// "auto" or "software".
    pub encoder: String,
    pub card: bool,
    pub replay: bool,
    pub replay_seconds: u32,
    pub min_free_mb: u64,
}

impl Default for Recording {
    fn default() -> Self {
        Self {
            folder: String::new(),
            fps: 30,
            computer_sound: true,
            microphone: false,
            pointer: true,
            clicks: false,
            countdown: 3,
            encoder: "auto".into(),
            card: true,
            replay: false,
            replay_seconds: 30,
            min_free_mb: 500,
        }
    }
}

impl Recording {
    fn check(&self) -> Result<(), String> {
        if !matches!(self.fps, 30 | 60) {
            return Err("recording.fps is 30 or 60".into());
        }
        if self.countdown > 10 {
            return Err("recording.countdown is 0 to 10 seconds".into());
        }
        if !matches!(self.encoder.as_str(), "auto" | "software") {
            return Err("recording.encoder is \"auto\" or \"software\"".into());
        }
        if !(10..=120).contains(&self.replay_seconds) {
            return Err("recording.replay_seconds is 10 to 120".into());
        }
        if !(100..=100_000).contains(&self.min_free_mb) {
            return Err("recording.min_free_mb is 100 to 100000".into());
        }
        Ok(())
    }
}

/// The colour picker (`colour_picker`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ColourPick {
    /// How a picked colour is copied: `hex` (`#RRGGBB`) or `rgb` (`rgb(r, g, b)`).
    pub form: String,
}

impl Default for ColourPick {
    fn default() -> Self {
        Self { form: "hex".into() }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Desktops {
    pub count: usize,
    pub names: Vec<String>,
    pub dynamic: bool,
    /// How a change of desktop looks: "slide" or "cube".
    pub switch_style: SwitchStyle,
    /// Where the overview shows the desktops: "side" (down the left) or "top".
    pub overview_strip: StripAt,
    /// With the cube: a panel down the left of the overview with the windows of every desktop.
    pub cube_side_panel: bool,
}

/// `[desktops] overview_strip`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StripAt {
    #[default]
    Side,
    Top,
}

/// `[desktops] switch_style`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SwitchStyle {
    #[default]
    Slide,
    Cube,
}

impl Default for Desktops {
    fn default() -> Self {
        Self { count: crate::desktops::DEFAULT, names: Vec::new(), dynamic: false, switch_style: SwitchStyle::Slide, overview_strip: StripAt::Side, cube_side_panel: true }
    }
}

/// What an outer corner of the screens does when the pointer is pushed into it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub enum CornerAction {
    #[default]
    #[serde(rename = "none")]
    Nothing,
    #[serde(rename = "show-desktop")]
    ShowDesktop,
    #[serde(rename = "start-menu")]
    StartMenu,
    #[serde(rename = "quick-settings")]
    QuickSettings,
    #[serde(rename = "lock")]
    Lock,
    #[serde(rename = "overview")]
    Overview,
}

impl CornerAction {
    pub fn action(self) -> Option<Action> {
        match self {
            Self::Nothing => None,
            Self::ShowDesktop => Some(Action::ShowDesktop),
            Self::StartMenu => Some(Action::StartMenu),
            Self::QuickSettings => Some(Action::QuickSettings),
            Self::Lock => Some(Action::Lock),
            Self::Overview => Some(Action::Overview),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Corners {
    pub top_left: CornerAction,
    pub top_right: CornerAction,
    pub bottom_left: CornerAction,
    pub bottom_right: CornerAction,
}

impl Corners {
    pub fn get(&self, spot: crate::corners::Spot) -> CornerAction {
        use crate::corners::Spot;
        match spot {
            Spot::TopLeft => self.top_left,
            Spot::TopRight => self.top_right,
            Spot::BottomLeft => self.bottom_left,
            Spot::BottomRight => self.bottom_right,
        }
    }
}

/// How the new windows of a program start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Start {
    Maximised,
    Left,
    Right,
}

/// More screens or rules than anyone has.
const MOST_SCREENS: usize = 16;
const MOST_RULES: usize = 64;
/// The most push an edge can hold back, in pixels.
const MOST_RESISTANCE: u32 = 200;

fn plain_name(name: &str, longest: usize) -> bool {
    !name.is_empty() && name.len() <= longest && !name.chars().any(char::is_control)
}

fn screen_rules(entries: &BTreeMap<String, ScreenEntry>) -> Result<Rules, String> {
    if entries.len() > MOST_SCREENS {
        return Err(format!("at most {MOST_SCREENS} screens can be listed"));
    }
    let mut rules = Rules::new();
    for (name, e) in entries {
        if !plain_name(name, 64) {
            return Err("a screen's name is empty, too long or odd".into());
        }
        let mode = match &e.mode {
            Some(text) => Some(parse_mode(text).ok_or_else(|| format!("screens.{name}.mode: \"{text}\" is not like 1920x1080 or 1920x1080@60"))?),
            None => None,
        };
        let scale = e.scale.map(Number::value);
        if scale.is_some_and(|s| !usable_scale(s)) {
            return Err(format!("screens.{name}.scale must be 1 to 3 in steps of 0.25"));
        }
        if e.position.is_some_and(|p| p.iter().any(|v| v.unsigned_abs() > 32_767)) {
            return Err(format!("screens.{name}.position is too far away"));
        }
        let turn = match (e.rotate, e.flipped) {
            (None, None) => None,
            (rotate, flipped) => {
                let turn = crate::screens::turn_of(rotate.unwrap_or(0), flipped.unwrap_or(false));
                Some(turn.ok_or_else(|| format!("screens.{name}.rotate must be 0, 90, 180 or 270"))?)
            }
        };
        if e.mirror.as_deref().is_some_and(|m| !plain_name(m, 64)) {
            return Err(format!("screens.{name}.mirror is empty, too long or odd"));
        }
        rules.insert(name.clone(), Wish { enabled: e.enabled, mode, position: e.position.map(|[x, y]| (x, y)), scale, turn, mirror: e.mirror.clone() });
    }
    Ok(rules)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum Keys {
    One(String),
    Several(Vec<String>),
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct File {
    display: Display,
    appearance: Appearance,
    wallpapers: BTreeMap<String, Choice>,
    night_light: NightLight,
    keyboard: Keyboard,
    tablet: Tablet,
    touchscreen: Touchscreen,
    notices: Notices,
    touchpad: Pointing,
    mouse: Pointing,
    trackpoint: Trackpoint,
    programs: Programs,
    power: Power,
    lock: Lock,
    windows: Windows,
    sounds: Sounds,
    colour_pick: ColourPick,
    screenshots: Screenshots,
    recording: Recording,
    desktops: Desktops,
    corners: Corners,
    gestures: BTreeMap<String, toml::Value>,
    accessibility: BTreeMap<String, toml::Value>,
    screens: BTreeMap<String, ScreenEntry>,
    window_rules: BTreeMap<String, toml::Value>,
    shortcuts: BTreeMap<String, Keys>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub display: Display,
    pub appearance: Appearance,
    /// The `[appearance]` wallpaper for every screen, and `[wallpapers]` for single ones.
    pub wallpapers: Choices,
    /// The folder of pictures that take turns, and how.
    pub slideshow: crate::slideshow::Wish,
    pub night_light: NightLight,
    pub keyboard: Keyboard,
    pub tablet: Tablet,
    pub touchscreen: Touchscreen,
    pub notices: Notices,
    pub touchpad: Pointing,
    pub mouse: Pointing,
    pub trackpoint: Trackpoint,
    pub programs: Programs,
    pub power: Power,
    pub lock: Lock,
    pub windows: Windows,
    pub sounds: Sounds,
    pub screenshots: Screenshots,
    pub recording: Recording,
    pub colour_pick: ColourPick,
    pub desktops: Desktops,
    pub corners: Corners,
    pub gestures: Gestures,
    pub accessibility: Access,
    pub screens: Rules,
    /// Exact app ids before patterns, then in the order of the file's keys; the first rule that matches a window is used.
    pub window_rules: Vec<window_rule::Rule>,
    pub shortcuts: Vec<(Chord, Action)>,
    /// The shortcuts written "Release:" or "Hold:". The person's own only: there are none by default.
    pub timed: Vec<(Chord, When, Action)>,
    /// The entries that were left out, and why. The rest of the file is used.
    pub left_out: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self::from_text("").expect("the built-in settings are valid")
    }
}

impl Config {
    pub fn from_text(text: &str) -> Result<Self, String> {
        let mut file: File = toml::from_str(text).map_err(|e| e.to_string())?;
        if file.display.scale.is_some_and(|s| !usable_scale(s.value())) {
            return Err("display.scale must be 1 to 3 in steps of 0.25".into());
        }
        if !matches!(file.display.auto_rotate.as_deref().unwrap_or("tablet"), "tablet" | "always" | "never") {
            return Err("display.auto_rotate is \"tablet\", \"always\" or \"never\"".into());
        }
        let every = Choice { picture: file.appearance.wallpaper.clone(), fit: file.appearance.wallpaper_fit, colour: file.appearance.wallpaper_colour.clone() };
        every.checked("appearance.wallpaper_")?;
        if file.wallpapers.len() > MOST_WALLPAPERS {
            return Err(format!("wallpapers takes at most {MOST_WALLPAPERS} screens"));
        }
        for (name, one) in &file.wallpapers {
            if !plain_name(name, 64) {
                return Err("the name of a screen in wallpapers is empty, too long or odd".into());
            }
            one.checked(&format!("wallpapers.{name}."))?;
        }
        let wallpapers = Choices { every, screens: std::mem::take(&mut file.wallpapers) };
        let folder = file.appearance.slideshow.as_deref().map(str::trim).filter(|f| !f.is_empty());
        if folder.is_some_and(|f| f.len() > 4096 || !f.starts_with('/')) {
            return Err("appearance.slideshow is the full path of a folder".into());
        }
        if file.appearance.video_fps.is_some_and(|f| !(5..=60).contains(&f)) {
            return Err("appearance.video_fps is 5 to 60".into());
        }
        if file.appearance.video_speed.is_some_and(|s| !(0.25..=2.0).contains(&s)) {
            return Err("appearance.video_speed is 0.25 to 2".into());
        }
        if file.appearance.video_battery_half.max(file.appearance.video_battery_rest).is_some_and(|p| p > 100) {
            return Err("appearance.video_battery_half and video_battery_rest are 0 to 100".into());
        }
        let every_seconds = file.appearance.slideshow_every.unwrap_or(crate::slideshow::USUAL_EVERY);
        if !crate::slideshow::EVERY.contains(&every_seconds) {
            return Err("appearance.slideshow_every is 5 to 86400 seconds".into());
        }
        let slideshow = crate::slideshow::Wish {
            folder: folder.map(std::path::PathBuf::from),
            every: every_seconds,
            shuffle: file.appearance.slideshow_shuffle == Some(true),
        };
        let night = &file.night_light;
        if crate::night::clock(&night.from).is_none() || crate::night::clock(&night.to).is_none() {
            return Err("night_light.from and night_light.to must be times as \"HH:MM\"".into());
        }
        if night.latitude.is_some() != night.longitude.is_some() {
            return Err("night_light.latitude and night_light.longitude are set together".into());
        }
        if night.latitude.is_some_and(|l| !(-90.0..=90.0).contains(&l)) || night.longitude.is_some_and(|l| !(-180.0..=180.0).contains(&l)) {
            return Err("night_light.latitude is -90 to 90 and longitude -180 to 180".into());
        }
        if !(0..=100).contains(&file.keyboard.repeat_rate) || !(100..=2000).contains(&file.keyboard.repeat_delay) {
            return Err("keyboard.repeat_rate must be 0 to 100 and repeat_delay 100 to 2000".into());
        }
        if !matches!(file.keyboard.on_screen.as_str(), "auto" | "always" | "never") {
            return Err("keyboard.on_screen is \"auto\", \"always\" or \"never\"".into());
        }
        if !matches!(file.tablet.mode.as_str(), "auto" | "on" | "off") {
            return Err("tablet.mode is \"auto\", \"on\" or \"off\"".into());
        }
        for (name, p) in [("touchpad", &file.touchpad), ("mouse", &file.mouse)] {
            if !(-1.0..=1.0).contains(&p.speed) {
                return Err(format!("{name}.speed must be between -1 and 1"));
            }
            if !(0.1..=10.0).contains(&p.scroll_speed) {
                return Err(format!("{name}.scroll_speed must be between 0.1 and 10"));
            }
        }
        // the pointer is one: it is hidden by the mouse's settings only
        if file.touchpad.pointer_theme.is_some() {
            return Err("touchpad.pointer_theme is set under [mouse]".into());
        }
        if file.touchpad.hide_after != 0 || file.touchpad.hide_while_typing {
            return Err("touchpad.hide_after and touchpad.hide_while_typing are set under [mouse]".into());
        }
        let m = &file.mouse;
        let only_touchpad = [
            ("tap_drag", m.tap_drag.is_some()),
            ("drag_lock", m.drag_lock.is_some()),
            ("tap_buttons", m.tap_buttons.is_some()),
            ("scroll_method", m.scroll_method.is_some()),
            ("disable_while_trackpointing", m.disable_while_trackpointing.is_some()),
            ("three_finger_drag", m.three_finger_drag),
        ];
        if let Some((key, _)) = only_touchpad.iter().find(|(_, set)| *set) {
            return Err(format!("mouse.{key} is a touchpad setting: it is set under [touchpad]"));
        }
        if file.trackpoint.speed.is_some_and(|s| !(-1.0..=1.0).contains(&s)) {
            return Err("trackpoint.speed must be between -1 and 1".into());
        }
        if file.touchpad.double_click_ms.is_some() {
            return Err("touchpad.double_click_ms is set under [mouse]".into());
        }
        if file.mouse.double_click_ms.is_some_and(|ms| !(100..=2000).contains(&ms)) {
            return Err("mouse.double_click_ms must be 100 to 2000".into());
        }
        let held = &file.touchscreen.hold_right_click;
        if held.len() > 64 || held.iter().any(|p| p.len() > 255) {
            return Err("touchscreen.hold_right_click takes at most 64 patterns of at most 255 bytes".into());
        }
        let hide = file.mouse.hide_after;
        if hide != 0 && !(1..=86_400).contains(&hide) {
            return Err("mouse.hide_after must be 0 (never) or 1 to 86400 seconds".into());
        }
        crate::render::shadow::check(&file.appearance)?;
        if file.appearance.text_scale.is_some_and(|t| !crate::text_size::usable(t)) {
            return Err(format!("appearance.text_scale must be {} to {}", crate::text_size::LEAST, crate::text_size::MOST));
        }
        if [file.appearance.open_animation, file.appearance.close_animation].contains(&crate::animation::Way::ToButton) {
            return Err("\"to-button\" is only for appearance.minimise_animation".into());
        }
        if file.appearance.animation_speed.is_some_and(|s| !(0.25..=4.0).contains(&s.value())) {
            return Err("appearance.animation_speed must be 0.25 to 4".into());
        }
        for (key, strength) in [("appearance", file.appearance.dim_strength), ("power", file.power.dim_strength)] {
            if strength.is_some_and(|s| !(0.1..=0.9).contains(&s)) {
                return Err(format!("{key}.dim_strength must be 0.1 to 0.9"));
            }
        }
        if file.mouse.pointer_theme.as_deref().is_some_and(|name| !crate::cursor::usable_name(name)) {
            return Err("mouse.pointer_theme is the name of a folder, not a path".into());
        }
        if file.windows.edge_resistance > MOST_RESISTANCE {
            return Err(format!("windows.edge_resistance must be 0 (off) to {MOST_RESISTANCE} pixels"));
        }
        let off = file.power.screen_off_after;
        if off != 0 && !(5..=86_400).contains(&off) {
            return Err("power.screen_off_after must be 0 (never) or 5 to 86400 seconds".into());
        }
        let dim = file.power.dim_before_off;
        if dim != 0 && !(3..=600).contains(&dim) {
            return Err("power.dim_before_off must be 0 (never) or 3 to 600 seconds".into());
        }
        if PowerButton::parse(&file.power.power_button).is_none() {
            return Err("power.power_button is \"sleep\", \"hibernate\", \"menu\", \"lock\", \"shutdown\" or \"nothing\"".into());
        }
        if !["sleep", "sleep-then-hibernate"].contains(&file.power.sleep_mode.as_str()) {
            return Err("power.sleep_mode is \"sleep\" or \"sleep-then-hibernate\"".into());
        }
        if file.power.lid_close.as_deref().is_some_and(|word| LidClose::parse(word).is_none()) {
            return Err("power.lid_close is \"sleep\", \"lock\" or \"nothing\"".into());
        }
        if file.power.battery_saver_percent > 50 {
            return Err("power.battery_saver_percent must be 0 (never) or 1 to 50".into());
        }
        if !(30..=100).contains(&file.power.battery_saver_brightness) {
            return Err("power.battery_saver_brightness must be 30 to 100".into());
        }
        if file.power.dim_on_battery > 60 {
            return Err("power.dim_on_battery must be 0 (off) to 60".into());
        }
        let dark = file.power.keyboard_light_off_after;
        if dark != 0 && !(5..=3_600).contains(&dark) {
            return Err("power.keyboard_light_off_after must be 0 or 5 to 3600 seconds".into());
        }
        if file.power.lock_delay > 3_600 {
            return Err("power.lock_delay must be 0 to 3600 seconds".into());
        }
        if CriticalBattery::parse(&file.power.critical_battery).is_none() {
            return Err("power.critical_battery is \"sleep\", \"hibernate\", \"shutdown\" or \"nothing\"".into());
        }
        if !(1..=20).contains(&file.power.critical_battery_percent) {
            return Err("power.critical_battery_percent must be 1 to 20".into());
        }
        for (name, after) in [("suspend_after", file.power.suspend_after), ("suspend_after_on_battery", file.power.suspend_after_on_battery)] {
            if after != 0 && !(10..=86_400).contains(&after) {
                return Err(format!("power.{name} must be 0 (never) or 10 to 86400 seconds"));
            }
        }
        if !matches!(file.lock.notifications.as_str(), "count" | "programs" | "off") {
            return Err("lock.notifications is \"count\", \"programs\" or \"off\"".into());
        }
        if crate::lock_settings::Media::parse(&file.lock.media).is_none() {
            return Err("lock.media is \"controls\", \"full\" or \"off\"".into());
        }
        file.recording.check()?;
        if !matches!(file.colour_pick.form.as_str(), "hex" | "rgb") {
            return Err("colour_pick.form is \"hex\" or \"rgb\"".into());
        }
        if !(1..=crate::desktops::MOST).contains(&file.desktops.count) {
            return Err(format!("desktops.count must be 1 to {}", crate::desktops::MOST));
        }
        file.desktops.names = crate::desktops::clean_names(&file.desktops.names);
        let screens = screen_rules(&file.screens)?;
        if file.window_rules.len() > MOST_RULES {
            return Err(format!("window_rules takes at most {MOST_RULES} rules"));
        }
        // a bad rule is named and left out; it does not stop the file
        let mut left_out = Vec::new();
        let mut rules = Vec::new();
        for (id, value) in &file.window_rules {
            match window_rule::parse(id, value) {
                Ok(rule) => rules.push(rule),
                Err(why) => left_out.push(format!("window_rules.\"{}\" left out: {why}", window_rule::short(id))),
            }
        }
        // the more exact rule first; else in the order of the keys
        rules.sort_by_key(window_rule::Rule::rank);
        let mut chosen = Vec::new();
        let mut timed = Vec::new();
        for (name, keys) in &file.shortcuts {
            let action = Action::named(name).ok_or_else(|| format!("there is no action called \"{name}\""))?;
            let keys = match keys {
                Keys::One(k) => std::slice::from_ref(k),
                Keys::Several(k) => k.as_slice(),
            };
            for k in keys {
                let (when, k) = timed_keys(k)?;
                let chord = Chord::parse(k)?;
                let Some(when) = when else {
                    chosen.push((chord, action));
                    continue;
                };
                // the power button and the lock must act at once, also while a program or a chooser has the keys, and the
                // switcher is held open by its own keys
                if chord.key == Keysym::XF86_PowerOff || matches!(action, Action::Lock | Action::NextWindow | Action::NextProgramWindow) {
                    return Err(format!("shortcuts.{name}: \"{k}\" cannot wait for a release or a hold"));
                }
                timed.push((chord, when, action));
            }
        }
        // the person's keys come first; the usual ones stay for the actions they did not mention
        let mut shortcuts = chosen;
        for (action, keys) in USUAL {
            let chord = Chord::parse(keys)?;
            let replaced = file.shortcuts.keys().any(|n| Action::named(n) == Some(*action));
            if !replaced && !shortcuts.iter().any(|(c, _)| *c == chord) {
                shortcuts.push((chord, *action));
            }
        }
        let (gestures, wrong) = Gestures::read(&file.gestures);
        left_out.extend(wrong);
        let (accessibility, wrong) = Access::read(&file.accessibility);
        left_out.extend(wrong);
        for why in &left_out {
            eprintln!("{why}");
        }
        Ok(Self {
            left_out,
            gestures,
            accessibility,
            display: file.display,
            appearance: file.appearance,
            wallpapers,
            slideshow,
            night_light: file.night_light,
            keyboard: file.keyboard,
            tablet: file.tablet,
            touchscreen: file.touchscreen,
            notices: file.notices,
            touchpad: file.touchpad,
            mouse: file.mouse,
            trackpoint: file.trackpoint,
            programs: file.programs,
            power: file.power,
            lock: file.lock,
            windows: file.windows,
            sounds: file.sounds,
            screenshots: file.screenshots,
            recording: file.recording,
            colour_pick: file.colour_pick,
            desktops: file.desktops,
            corners: file.corners,
            screens,
            window_rules: rules,
            shortcuts,
            timed,
        })
    }

    /// The double-click time the person chose.
    pub fn double_click(&self) -> Option<std::time::Duration> {
        self.mouse.double_click_ms.map(|ms| std::time::Duration::from_millis(ms.into()))
    }

    /// The hold and the release bind of these keys.
    pub fn timed_for(&self, mods: &ModifiersState, key: Keysym) -> (Option<Action>, Option<Action>) {
        let of = |wanted| self.timed.iter().find(|(c, when, _)| *when == wanted && c.matches(mods, key)).map(|(_, _, a)| *a);
        (of(When::Hold), of(When::Release))
    }

    pub fn action_for(&self, mods: &ModifiersState, key: Keysym) -> Option<Action> {
        self.shortcuts.iter().find(|(c, _)| c.matches(mods, key)).map(|(_, a)| *a)
    }
}

/// Watches the settings file.
pub struct Source {
    path: Option<PathBuf>,
    seen: Option<(SystemTime, u64)>,
}

impl Source {
    pub fn new() -> Self {
        let dir = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
        // "never looked" differs from "no file", so the first look always reports
        Self { path: dir.map(|d| d.join("zohara/compositor.toml")), seen: Some((SystemTime::UNIX_EPOCH, u64::MAX)) }
    }

    pub fn path(&self) -> Option<&std::path::Path> {
        self.path.as_deref()
    }

    /// The new settings when the file changed since the last look: `Ok(None)` when nothing changed.
    pub fn changed(&mut self) -> Result<Option<Config>, String> {
        let Some(path) = &self.path else { return Ok(None) };
        let now = std::fs::metadata(path)
            .ok()
            .filter(std::fs::Metadata::is_file)
            .map(|m| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()));
        if now == self.seen {
            return Ok(None);
        }
        self.seen = now;
        let Some((_, length)) = now else {
            // the file was removed (or never there): the built-in settings
            return Ok(Some(Config::default()));
        };
        if length > MOST_BYTES {
            return Err(format!("{} is too big to be a settings file", path.display()));
        }
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Config::from_text(&text).map(Some).map_err(|e| format!("{}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mods(ctrl: bool, alt: bool, shift: bool, logo: bool) -> ModifiersState {
        ModifiersState { ctrl, alt, shift, logo, ..Default::default() }
    }

    #[test]
    fn only_the_level_keys_repeat() {
        assert!(Action::VolumeUp.repeats_when_held() && Action::BrightnessDown.repeats_when_held());
        assert!(!Action::VolumeMute.repeats_when_held() && !Action::MediaNext.repeats_when_held() && !Action::Lock.repeats_when_held());
    }

    #[test]
    fn the_bar_keys_have_their_keys_and_a_persons_own_shortcut_wins() {
        let logo = mods(false, false, false, true);
        let usual = Config::from_text("").unwrap();
        assert_eq!(usual.action_for(&logo, Keysym::t), Some(Action::TaskbarKeys));
        assert_eq!(usual.action_for(&logo, Keysym::b), Some(Action::TrayKeys));
        assert_eq!(usual.action_for(&logo, Keysym::s), Some(Action::StartMenu));
        let own = Config::from_text("[shortcuts]\nterminal = \"Super+T\"\nstart-menu = \"Super+G\"\n").unwrap();
        assert_eq!(own.action_for(&logo, Keysym::t), Some(Action::Terminal));
        assert_eq!(own.action_for(&logo, Keysym::b), Some(Action::TrayKeys));
        assert_eq!(own.action_for(&logo, Keysym::g), Some(Action::StartMenu));
        assert_eq!(own.action_for(&logo, Keysym::s), None, "naming an action replaces its usual keys");
    }

    #[test]
    fn the_magnifier_and_the_filter_work_on_the_lock_screen() {
        assert!(Action::MagnifyIn.works_locked() && Action::ColourFilter.works_locked());
        assert!(Action::NextLayout.works_locked());
        assert!(!Action::Terminal.works_locked());
    }

    #[test]
    fn the_magnifier_keys_are_on_super_equal_minus_and_zero() {
        let c = Config::default();
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::equal), Some(Action::MagnifyIn));
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::plus), Some(Action::MagnifyIn));
        assert_eq!(c.action_for(&mods(false, false, true, true), Keysym::equal), Some(Action::MagnifyIn), "Super+Shift+equal");
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::minus), Some(Action::MagnifyOut));
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::_0), Some(Action::MagnifyReset));
        assert_eq!(c.action_for(&mods(false, false, false, false), Keysym::equal), None);
    }

    #[test]
    fn usual_keys_without_a_file() {
        let c = Config::default();
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::Return), Some(Action::Terminal));
        assert_eq!(c.action_for(&mods(false, true, false, false), Keysym::F4), Some(Action::Close));
        assert_eq!(c.action_for(&mods(false, true, true, false), Keysym::Tab), Some(Action::NextWindow));
        assert_eq!(c.action_for(&mods(false, false, false, false), Keysym::Print), Some(Action::Screenshot));
        assert_eq!(c.action_for(&mods(false, false, false, false), Keysym::q), None);
    }

    #[test]
    fn super_alt_digits_are_the_taskbar_programs_and_do_not_take_the_desktops() {
        let c = Config::default();
        // Super+1 to 4 stay the desktops; Super+Alt+1 to 9 are the taskbar's programs
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::_1), Some(Action::Desktop(0)));
        assert_eq!(c.action_for(&mods(false, true, false, true), Keysym::_1), Some(Action::Taskbar(0)));
        assert_eq!(c.action_for(&mods(false, true, false, true), Keysym::_9), Some(Action::Taskbar(8)));
        // the place can be moved like any action: its usual key is replaced
        let moved = Config::from_text("[shortcuts]\ntaskbar-3 = \"Super+Alt+7\"\n").unwrap();
        assert_eq!(moved.action_for(&mods(false, true, false, true), Keysym::_7), Some(Action::Taskbar(2)));
        assert_eq!(super::taskbar_named("taskbar-0"), None);
        assert_eq!(super::taskbar_named("taskbar-10"), None);
        assert_eq!(super::taskbar_named("taskbar-9"), Some(Action::Taskbar(8)));
    }

    #[test]
    fn power_menu_has_its_key_and_can_be_moved() {
        let c = Config::default();
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::x), Some(Action::PowerMenu));
        let moved = Config::from_text("[shortcuts]\npower-menu = \"Super+P\"\n").unwrap();
        assert_eq!(moved.action_for(&mods(false, false, false, true), Keysym::p), Some(Action::PowerMenu));
    }

    #[test]
    fn the_displays_panel_is_super_p_and_can_be_moved() {
        let c = Config::default();
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::p), Some(Action::Displays));
        let moved = Config::from_text("[shortcuts]\ndisplays = \"Super+Shift+D\"\n").unwrap();
        assert_eq!(moved.action_for(&mods(false, false, true, true), Keysym::d), Some(Action::Displays));
        assert_eq!(moved.action_for(&mods(false, false, false, true), Keysym::p), None, "its usual key is replaced");
        assert!(Config::from_text("[shortcuts]\ndisplays = \"Super+Nothing\"\n").is_err());
    }

    #[test]
    fn the_text_size_is_read_between_four_fifths_and_twice() {
        assert_eq!(Config::default().appearance.text_scale, None, "absent: one");
        let c = Config::from_text("[appearance]\ntext_scale = 1.25\n").unwrap();
        assert_eq!(c.appearance.text_scale, Some(1.25));
        assert!(Config::from_text("[appearance]\ntext_scale = 2.5\n").unwrap_err().contains("text_scale"));
        assert!(Config::from_text("[appearance]\ntext_scale = 0.5\n").is_err());
        assert!(Config::from_text("[appearance]\ntext_scale = nan\n").is_err());
    }

    #[test]
    fn the_accessibility_page_has_its_key_and_can_be_moved() {
        let c = Config::default();
        assert_eq!(c.action_for(&mods(true, false, false, true), Keysym::a), Some(Action::Accessibility));
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::a), Some(Action::QuickSettings), "Super+A stays");
        let moved = Config::from_text("[shortcuts]\naccessibility = \"Super+Ctrl+U\"\n").unwrap();
        assert_eq!(moved.action_for(&mods(true, false, false, true), Keysym::u), Some(Action::Accessibility));
        assert_eq!(moved.action_for(&mods(true, false, false, true), Keysym::a), None);
    }

    #[test]
    fn quick_settings_has_its_key_and_can_be_moved() {
        let c = Config::default();
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::a), Some(Action::QuickSettings));
        let moved = Config::from_text("[shortcuts]\nquick-settings = \"Super+S\"\n").unwrap();
        assert_eq!(moved.action_for(&mods(false, false, false, true), Keysym::s), Some(Action::QuickSettings));
        assert_eq!(moved.action_for(&mods(false, false, false, true), Keysym::a), None);
        assert!(Config::from_text("[shortcuts]\nquick-settings = \"Super+Nothing\"\n").is_err());
    }

    #[test]
    fn last_desktop_is_super_backspace_and_can_be_moved() {
        let c = Config::default();
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::BackSpace), Some(Action::LastDesktop));
        let moved = Config::from_text("[shortcuts]\nlast-desktop = \"Super+Z\"\n").unwrap();
        assert_eq!(moved.action_for(&mods(false, false, false, true), Keysym::z), Some(Action::LastDesktop));
        assert_eq!(moved.action_for(&mods(false, false, false, true), Keysym::BackSpace), None);
    }

    #[test]
    fn dims_snapping_and_the_pointers_theme_are_read_and_checked() {
        let c = Config::from_text("[appearance]\ndim_strength = 0.7\n[power]\ndim_strength = 0.2\n[mouse]\npointer_theme = \"Bibata-Modern\"\n[windows]\ndrag_snap = \"sides\"\n").unwrap();
        assert_eq!((c.appearance.dim_strength, c.power.dim_strength), (Some(0.7), Some(0.2)));
        assert_eq!((c.mouse.pointer_theme.as_deref(), c.windows.drag_snap), (Some("Bibata-Modern"), DragSnap::Sides));
        assert_eq!(Config::default().windows.drag_snap, DragSnap::All);
        for wrong in ["[appearance]\ndim_strength = 1.0", "[power]\ndim_strength = 0.0", "[mouse]\npointer_theme = \"../x\"", "[windows]\ndrag_snap = \"up\""] {
            assert!(Config::from_text(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn windows_come_and_go_the_way_the_file_says() {
        use crate::animation::Way;
        let read = |text: &str| Config::from_text(&format!("[appearance]\n{text}\n")).map(|c| c.appearance);
        assert_eq!(read("").unwrap().open_animation, Way::Rise);
        let a = read("open_animation = \"from-left\"\nclose_animation = \"none\"\nminimise_animation = \"fade\"").unwrap();
        assert_eq!((a.open_animation, a.close_animation, a.minimise_animation), (Way::FromLeft, Way::None, Some(Way::Fade)));
        assert_eq!(read("minimise_animation = \"to-button\"").unwrap().minimise_animation, Some(Way::ToButton));
        assert!(read("open_animation = \"to-button\"").is_err() && read("close_animation = \"to-button\"").is_err());
        assert!(read("open_animation = \"spin\"").is_err());
    }

    #[test]
    fn the_animation_speed_is_read_and_kept_within_its_range() {
        assert_eq!(Config::default().appearance.animation_speed, None);
        let speed = |text: &str| Config::from_text(&format!("[appearance]\nanimation_speed = {text}\n")).map(|c| c.appearance.animation_speed.unwrap().value());
        assert_eq!(speed("2"), Ok(2.0));
        assert_eq!(speed("0.25"), Ok(0.25));
        for wrong in ["0", "0.1", "5", "nan", "\"fast\""] {
            assert!(speed(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn desktop_names_are_read_and_checked() {
        let c = Config::from_text("[desktops]\nnames = [\"Work\", \"Home\"]\n").unwrap();
        assert_eq!(c.desktops.names, vec!["Work".to_owned(), "Home".to_owned()]);
        assert_eq!(c.desktops.count, 4, "four when absent");
        assert!(!c.desktops.dynamic);
        assert!(Config::default().desktops.names.is_empty());
        assert!(Config::from_text("[desktops]\nnames = [\"\"]\n").is_ok(), "an empty name is the number");
        assert!(Config::from_text("[desktops]\nnames = [\"a\\nb\"]\n").is_ok(), "control characters are taken out");
        assert_eq!(Config::from_text("[desktops]\nnames = [\"a\\u0007b\"]\n").unwrap().desktops.names, vec!["ab".to_owned()]);
        assert_eq!(Config::from_text("[desktops]\nnames = [\" Work \"]\n").unwrap().desktops.names, vec!["Work".to_owned()]);
        assert_eq!(Config::from_text("[desktops]\nnames = [\"123456789012345678901234567\"]\n").unwrap().desktops.names[0].chars().count(), 24);
        assert!(Config::from_text("[desktops]\nnaems = [\"x\"]\n").is_err(), "unknown keys are refused");
    }

    #[test]
    fn desktop_count_and_dynamic_are_read_and_checked() {
        let c = Config::from_text("[desktops]\ncount = 9\ndynamic = true\n").unwrap();
        assert_eq!((c.desktops.count, c.desktops.dynamic), (9, true));
        assert!(Config::from_text("[desktops]\ncount = 0\n").is_err(), "one at least");
        assert!(Config::from_text("[desktops]\ncount = 17\n").is_err(), "sixteen at most");
        assert_eq!(Config::from_text("[desktops]\ncount = 16\n").unwrap().desktops.count, 16);
    }

    #[test]
    fn corners_are_read_and_default_to_nothing() {
        let c = Config::from_text("[corners]\ntop_left = \"show-desktop\"\nbottom_right = \"lock\"\n").unwrap();
        assert_eq!(c.corners.top_left, CornerAction::ShowDesktop);
        assert_eq!(c.corners.bottom_right.action(), Some(Action::Lock));
        assert_eq!(c.corners.top_right, CornerAction::Nothing);
        assert_eq!(Config::default().corners, Corners::default());
        assert_eq!(CornerAction::StartMenu.action(), Some(Action::StartMenu));
        assert_eq!(CornerAction::QuickSettings.action(), Some(Action::QuickSettings));
        assert_eq!(CornerAction::Nothing.action(), None);
        assert!(Config::from_text("[corners]\ntop_left = \"close\"\n").is_err());
        assert!(Config::from_text("[corners]\ntop = \"lock\"\n").is_err());
    }

    #[test]
    fn the_overview_is_on_super_w_and_a_corner() {
        let c = Config::from_text("").unwrap();
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::w), Some(Action::Overview));
        let corner = Config::from_text("[corners]\ntop_right = \"overview\"\n").unwrap();
        assert_eq!(corner.corners.top_right.action(), Some(Action::Overview));
        assert!(Config::from_text("[shortcuts]\noverview = \"Super+W\"\n").is_ok());
    }

    #[test]
    fn clipboard_is_super_v_and_can_be_moved() {
        let c = Config::default();
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::v), Some(Action::Clipboard));
        let moved = Config::from_text("[shortcuts]\nclipboard = \"Super+Shift+V\"\n").unwrap();
        assert_eq!(moved.action_for(&mods(false, false, true, true), Keysym::v), Some(Action::Clipboard));
        assert_eq!(moved.action_for(&mods(false, false, false, true), Keysym::v), None);
        assert!(Config::from_text("[shortcuts]\nclipboard = \"Super+Nothing\"\n").is_err());
    }

    #[test]
    fn the_on_screen_keyboard_is_super_control_o_and_can_be_moved() {
        let c = Config::default();
        assert_eq!(c.action_for(&mods(true, false, false, true), Keysym::o), Some(Action::OnScreenKeyboard));
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::o), Some(Action::RotationLock), "Super+O is the rotation lock");
        assert_eq!(Action::named("on-screen-keyboard"), Some(Action::OnScreenKeyboard));
        let moved = Config::from_text("[shortcuts]\non-screen-keyboard = \"Super+Alt+K\"\n").unwrap();
        assert_eq!(moved.action_for(&mods(false, true, false, true), Keysym::k), Some(Action::OnScreenKeyboard));
        assert_eq!(moved.action_for(&mods(true, false, false, true), Keysym::o), None);
    }

    #[test]
    fn emoji_is_super_period_and_can_be_moved() {
        let c = Config::default();
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::period), Some(Action::Emoji));
        let moved = Config::from_text("[shortcuts]\nemoji = \"Super+Shift+E\"\n").unwrap();
        assert_eq!(moved.action_for(&mods(false, false, true, true), Keysym::e), Some(Action::Emoji));
        assert_eq!(moved.action_for(&mods(false, false, false, true), Keysym::period), None);
        assert!(Config::from_text("[shortcuts]\nemoji = \"Super+Nothing\"\n").is_err());
    }

    #[test]
    fn the_night_light_schedule_is_read_and_checked() {
        let c = Config::from_text("[night_light]\nschedule = \"custom\"\nfrom = \"22:30\"\nto = \"6:45\"\n").unwrap();
        assert_eq!(c.night_light.schedule, Schedule::Custom);
        assert_eq!((c.night_light.from.as_str(), c.night_light.to.as_str()), ("22:30", "6:45"));
        let s = Config::from_text("[night_light]\nschedule = \"sunset\"\nlatitude = 51.5\nlongitude = -0.1\n").unwrap();
        assert_eq!((s.night_light.schedule, s.night_light.latitude), (Schedule::Sunset, Some(51.5)));
        assert_eq!(Config::default().night_light.schedule, Schedule::Off);
        assert!(Config::from_text("[night_light]\nschedule = \"always\"\n").is_err());
        assert!(Config::from_text("[night_light]\nfrom = \"25:00\"\n").is_err());
        assert!(Config::from_text("[night_light]\nlatitude = 51.5\n").is_err(), "a latitude needs a longitude");
        assert!(Config::from_text("[night_light]\nschedule = \"sunset\"\nlatitude = 91\nlongitude = 0\n").is_err());
    }

    #[test]
    fn notifications_is_shift_n_and_night_light_keeps_n() {
        let c = Config::default();
        assert_eq!(c.action_for(&mods(false, false, true, true), Keysym::n), Some(Action::Notifications));
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::n), Some(Action::NightLight));
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::a), Some(Action::QuickSettings));
        assert!(Config::from_text("[shortcuts]\nnotifications = \"Super+Nothing\"\n").is_err());
    }

    #[test]
    fn a_chosen_key_replaces_the_usual_ones_of_that_action_only() {
        let c = Config::from_text("[shortcuts]\nterminal = \"Super+T\"\nclose = [\"Super+W\", \"Ctrl+Alt+K\"]\n").unwrap();
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::t), Some(Action::Terminal));
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::Return), None);
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::q), None);
        assert_eq!(c.action_for(&mods(true, true, false, false), Keysym::k), Some(Action::Close));
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::m), Some(Action::Minimise));
    }

    #[test]
    fn a_chosen_key_wins_over_a_usual_one() {
        let c = Config::from_text("[shortcuts]\nterminal = \"Super+M\"\n").unwrap();
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::m), Some(Action::Terminal));
    }

    #[test]
    fn the_next_layout_key_is_super_space_unless_chosen() {
        let c = Config::default();
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::space), Some(Action::NextLayout));
        let chosen = Config::from_text("[shortcuts]\nnext-layout = \"Ctrl+Alt+L\"\n").unwrap();
        assert_eq!(chosen.action_for(&mods(false, false, false, true), Keysym::space), None);
        assert_eq!(chosen.action_for(&mods(true, true, false, false), Keysym::l), Some(Action::NextLayout));
    }

    #[test]
    fn sizes_in_quarters() {
        for good in ["1", "2", "1.25", "1.5", "1.75", "2.0", "3"] {
            let c = Config::from_text(&format!("[display]\nscale = {good}\n")).unwrap();
            assert_eq!(c.display.scale.unwrap().value(), good.parse::<f64>().unwrap());
        }
        assert_eq!(Config::default().display.scale, None);
    }

    #[test]
    fn a_screen_may_be_named_by_make_model_serial() {
        let c = Config::from_text("[screens.\"DEL U2719D CN0ABC\"]\nposition = [0, 0]\n[screens.\"DP-1\"]\nenabled = false\n").unwrap();
        assert_eq!(c.screens["DEL U2719D CN0ABC"].position, Some((0, 0)));
        assert_eq!(c.screens["DP-1"].enabled, Some(false));
        assert!(Config::from_text(&format!("[screens.\"{}\"]\n", "x".repeat(65))).is_err());
    }

    #[test]
    fn screens_and_window_rules_are_read() {
        let c = Config::from_text(
            "[screens.\"HDMI-A-1\"]\nmode = \"1920x1080@60\"\nposition = [1280, 0]\nscale = 1.5\n[screens.eDP-1]\nenabled = false\n[window_rules]\n\"org.kde.dolphin\" = \"maximised\"\nfoot = \"left\"\n",
        )
        .unwrap();
        let hdmi = &c.screens["HDMI-A-1"];
        assert_eq!((hdmi.mode, hdmi.position, hdmi.scale), (Some((1920, 1080, Some(60_000))), Some((1280, 0)), Some(1.5)));
        assert_eq!(c.screens["eDP-1"].enabled, Some(false));
        assert!(c.window_rules.iter().any(|r| r.app_id == "org.kde.dolphin" && r.start == Some(Start::Maximised)));
        let turned = Config::from_text("[screens.A]\nrotate = 90\nflipped = true\n[screens.B]\nmirror = \"A\"\n[screens.C]\nflipped = true\n").unwrap();
        assert_eq!(turned.screens["A"].turn, Some(smithay::utils::Transform::Flipped90));
        assert_eq!(turned.screens["B"].mirror.as_deref(), Some("A"));
        assert_eq!(turned.screens["C"].turn, Some(smithay::utils::Transform::Flipped));
        assert_eq!(turned.screens["B"].turn, None);
        assert!(c.window_rules.iter().any(|r| r.app_id == "foot" && r.start == Some(Start::Left)));
        assert!(Config::default().screens.is_empty() && Config::default().window_rules.is_empty());
        for bad in [
            "[screens.A]\nmode = \"big\"\n",
            "[screens.A]\nscale = 1.1\n",
            "[screens.A]\nposition = [100000, 0]\n",
            "[screens.A]\nposition = [1]\n",
            "[screens.A]\nrotate = 45\n",
            "[screens.A]\nrotate = -90\n",
            "[screens.A]\nmirror = \"\"\n",
        ] {
            assert!(Config::from_text(bad).is_err(), "accepted: {bad}");
        }
        // a bad rule is left out and the good ones stay
        let some = Config::from_text("[window_rules]\nfoot = \"floating\"\nbar = \"left\"\n\"\" = \"left\"\nbaz = { exec = \"rm\" }\n").unwrap();
        assert_eq!(some.window_rules.len(), 1);
        assert_eq!(some.window_rules[0].app_id, "bar");
    }

    #[test]
    fn the_dim_and_idle_lock_keys_are_read_with_their_defaults() {
        let p = Config::default().power;
        assert_eq!((p.dim_before_off, p.lock_when_idle, p.lock_delay), (15, true, 30));
        let p = Config::from_text("[power]\ndim_before_off = 0\nlock_when_idle = false\nlock_delay = 3600\n").unwrap().power;
        assert_eq!((p.dim_before_off, p.lock_when_idle, p.lock_delay), (0, false, 3600));
    }

    #[test]
    fn out_of_range_dim_and_lock_values_are_refused_by_name() {
        for (bad, key) in [
            ("[power]\ndim_before_off = 2\n", "dim_before_off"),
            ("[power]\ndim_before_off = 601\n", "dim_before_off"),
            ("[power]\nlock_delay = 3601\n", "lock_delay"),
        ] {
            let err = Config::from_text(bad).unwrap_err();
            assert!(err.contains(key), "{bad}: {err}");
        }
    }

    #[test]
    fn the_battery_and_light_settings_have_their_defaults_and_bounds() {
        let p = Config::default().power;
        assert_eq!((p.battery_saver_percent, p.battery_saver_brightness, p.dim_on_battery, p.keyboard_light_off_after), (20, 70, 0, 0));
        assert!(Config::default().notices.charger);
        assert!(!Config::from_text("[notices]\ncharger = false\n").unwrap().notices.charger);
        let ok = "[power]\nbattery_saver_percent = 0\nbattery_saver_brightness = 100\ndim_on_battery = 60\nkeyboard_light_off_after = 5\n";
        assert_eq!(Config::from_text(ok).unwrap().power.saver_percent(), 0);
        for (key, value) in [
            ("battery_saver_percent", 51),
            ("battery_saver_brightness", 29),
            ("battery_saver_brightness", 101),
            ("dim_on_battery", 61),
            ("keyboard_light_off_after", 4),
            ("keyboard_light_off_after", 3601),
        ] {
            let error = Config::from_text(&format!("[power]\n{key} = {value}\n")).unwrap_err();
            assert!(error.to_string().contains(key), "{error}");
        }
    }

    #[test]
    fn the_power_button_and_lid_settings_are_read_with_their_defaults() {
        let p = Config::default().power;
        assert_eq!((p.button(), p.lid()), (PowerButton::Sleep, LidClose::Sleep));
        let p = Config::from_text("[power]\npower_button = \"shutdown\"\nlid_close = \"lock\"\n").unwrap().power;
        assert_eq!((p.button(), p.lid()), (PowerButton::Shutdown, LidClose::Lock));
        assert_eq!(Config::from_text("[power]\npower_button = \"menu\"\n").unwrap().power.button(), PowerButton::Menu);
        assert_eq!(Config::from_text("[power]\npower_button = \"hibernate\"\n").unwrap().power.button(), PowerButton::Hibernate);
        assert!(!Config::default().power.then_hibernates());
        assert!(Config::from_text("[power]\nsleep_mode = \"sleep-then-hibernate\"\n").unwrap().power.then_hibernates());
    }

    #[test]
    fn the_old_lid_switch_still_means_nothing_and_lid_close_wins_when_both_are_written() {
        let old_off = Config::from_text("[power]\nsuspend_on_lid_close = false\n").unwrap().power;
        assert_eq!(old_off.lid(), LidClose::Nothing);
        let both = Config::from_text("[power]\nsuspend_on_lid_close = false\nlid_close = \"sleep\"\n").unwrap().power;
        assert_eq!(both.lid(), LidClose::Sleep, "lid_close is written: it wins");
        let both = Config::from_text("[power]\nsuspend_on_lid_close = true\nlid_close = \"nothing\"\n").unwrap().power;
        assert_eq!(both.lid(), LidClose::Nothing);
        assert_eq!(Config::from_text("[power]\nlid_close = \"lock\"\n").unwrap().power.lid(), LidClose::Lock);
    }

    #[test]
    fn the_battery_that_runs_out_has_its_defaults_and_bounds() {
        let p = Config::default().power;
        assert_eq!((p.critical(), p.critical_percent()), (CriticalBattery::Sleep, 3));
        let p = Config::from_text("[power]\ncritical_battery = \"hibernate\"\ncritical_battery_percent = 20\n").unwrap().power;
        assert_eq!((p.critical(), p.critical_percent()), (CriticalBattery::Hibernate, 20));
        assert_eq!(Config::from_text("[power]\ncritical_battery = \"nothing\"\n").unwrap().power.critical(), CriticalBattery::Nothing);
        for (text, key) in [
            ("[power]\ncritical_battery = \"suspend\"\n", "critical_battery"),
            ("[power]\ncritical_battery_percent = 0\n", "critical_battery_percent"),
            ("[power]\ncritical_battery_percent = 21\n", "critical_battery_percent"),
        ] {
            let err = Config::from_text(text).unwrap_err().to_string();
            assert!(err.contains(key), "{text}: {err}");
        }
    }

    #[test]
    fn unknown_power_button_and_lid_words_are_refused_by_name() {
        for (bad, key) in [
            ("[power]\npower_button = \"reboot\"\n", "power_button"),
            ("[power]\nsleep_mode = \"hibernate\"\n", "sleep_mode"),
            ("[power]\nlid_close = \"suspend\"\n", "lid_close"),
        ] {
            let err = Config::from_text(bad).unwrap_err();
            assert!(err.contains(key), "{bad}: {err}");
        }
    }

    #[test]
    fn suspend_times_are_read() {
        let p = Config::from_text("[power]\nsuspend_after = 1800\nsuspend_after_on_battery = 0\nsuspend_on_lid_close = false\n").unwrap().power;
        assert_eq!((p.suspend_after, p.suspend_after_on_battery, p.suspend_on_lid_close, p.screen_off_after), (1800, 0, false, 600));
    }

    #[test]
    fn the_rotation_lock_is_super_o_and_auto_rotate_is_tablet_always_or_never() {
        let c = Config::default();
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::o), Some(Action::RotationLock));
        assert_eq!(c.action_for(&mods(true, false, false, true), Keysym::o), Some(Action::OnScreenKeyboard));
        assert_eq!(Action::named("rotation-lock"), Some(Action::RotationLock));
        assert_eq!(c.display.auto_rotate, None, "not set: tablet is what the code takes");
        assert!(c.notices.after(Action::RotationLock));
        assert!(!Config::from_text("[notices]\nrotation_lock = false\n").unwrap().notices.after(Action::RotationLock));
        for word in ["tablet", "always", "never"] {
            assert!(Config::from_text(&format!("[display]\nauto_rotate = \"{word}\"\n")).is_ok(), "{word}");
        }
        for bad in ["sometimes", "Always", "", "90"] {
            assert!(Config::from_text(&format!("[display]\nauto_rotate = \"{bad}\"\n")).is_err(), "{bad}");
        }
    }

    #[test]
    fn each_notice_has_its_own_switch_and_is_on_unless_set_off() {
        let c = Config::default();
        for action in [Action::MicMute, Action::KeyboardLightUp, Action::MediaNext, Action::TouchpadToggle, Action::VolumeUp] {
            assert!(c.notices.after(action));
        }
        let c = Config::from_text("[notices]\nmedia = false\n").unwrap();
        assert!(!c.notices.after(Action::MediaStop) && c.notices.after(Action::MicMute) && c.notices.desktop);
        assert!(Config::from_text("[notices]\nbattery = false\n").is_err());
    }

    #[test]
    fn the_touch_screen_is_on_unless_the_settings_turn_it_off_and_has_a_notice_switch() {
        assert!(Config::default().touchscreen.enabled);
        assert!(!Config::from_text("[touchscreen]\nenabled = false\n").unwrap().touchscreen.enabled);
        assert!(Config::from_text("[touchscreen]\nenabled = \"no\"\n").is_err());
        assert!(Config::from_text("[touchscreen]\nmode = \"off\"\n").is_err());
        assert_eq!(Action::named("touchscreen-toggle"), Some(Action::TouchscreenToggle));
        let c = Config::default();
        assert!(c.notices.after(Action::TouchscreenToggle));
        assert!(!Config::from_text("[notices]\ntouchscreen = false\n").unwrap().notices.after(Action::TouchscreenToggle));
        // no key by default: the tile and the control socket do it
        assert!(!USUAL.iter().any(|(action, _)| *action == Action::TouchscreenToggle));
    }

    #[test]
    fn the_media_light_and_touchpad_keys_work_on_the_lock_screen() {
        let c = Config::default();
        let none = mods(false, false, false, false);
        for (key, action) in [
            (Keysym::XF86_AudioPlay, Action::MediaPlayPause),
            (Keysym::XF86_AudioNext, Action::MediaNext),
            (Keysym::XF86_KbdBrightnessUp, Action::KeyboardLightUp),
            (Keysym::XF86_TouchpadToggle, Action::TouchpadToggle),
        ] {
            assert_eq!(c.action_for(&none, key), Some(action));
            assert!(action.works_locked());
        }
    }

    #[test]
    fn tablet_mode_is_auto_on_or_off() {
        assert_eq!(Config::default().tablet.mode, "auto");
        assert_eq!(Config::from_text("[tablet]\nmode = \"on\"\n").unwrap().tablet.mode, "on");
        assert_eq!(Config::from_text("[tablet]\nmode = \"off\"\n").unwrap().tablet.mode, "off");
        assert!(Config::from_text("[tablet]\nmode = \"sometimes\"\n").is_err());
    }

    #[test]
    fn the_on_screen_keyboard_comes_by_itself_only_as_auto_always_or_never() {
        assert_eq!(Config::default().keyboard.on_screen, "auto");
        assert!(Config::from_text("[keyboard]\non_screen = \"never\"\n").is_ok());
        assert_eq!(Config::from_text("[keyboard]\non_screen = \"always\"\n").unwrap().keyboard.on_screen, "always");
        assert!(Config::from_text("[keyboard]\non_screen = \"sometimes\"\n").is_err());
    }

    #[test]
    fn the_lock_screen_says_counts_by_default_and_has_its_power_buttons() {
        let usual = Config::default().lock;
        assert_eq!((usual.notifications.as_str(), usual.power), ("count", true));
        let set = Config::from_text("[lock]\nnotifications = \"programs\"\npower = false\n").unwrap().lock;
        assert_eq!((set.notifications.as_str(), set.power), ("programs", false));
        assert!(Config::from_text("[lock]\nnotifications = \"text\"\n").is_err());
        assert!(Config::from_text("[lock]\nnotifications = \"off\"\n").is_ok());
        assert!(Config::from_text("[lock]\nsound = true\n").is_err());
        assert_eq!((Config::default().lock.media.as_str(), Config::default().lock.message.as_str()), ("controls", ""));
        let own = Config::from_text("[lock]\nmedia = \"full\"\nmessage = \"Ring 123\"\n").unwrap().lock;
        assert_eq!((own.media.as_str(), own.message.as_str()), ("full", "Ring 123"));
        assert!(Config::from_text("[lock]\nmedia = \"loud\"\n").is_err());
    }

    #[test]
    fn touchpad_typing_pause_is_on_unless_turned_off() {
        assert!(Config::default().touchpad.disable_while_typing);
        assert!(!Config::from_text("[touchpad]\ndisable_while_typing = false\n").unwrap().touchpad.disable_while_typing);
        assert!(Config::from_text("[touchpad]\ndisable_while_typing = \"no\"\n").is_err());
    }

    #[test]
    fn touchpad_off_with_a_mouse_is_off_unless_turned_on() {
        assert!(!Config::default().touchpad.off_with_mouse);
        assert!(Config::from_text("[touchpad]\noff_with_mouse = true\n").unwrap().touchpad.off_with_mouse);
        assert!(Config::from_text("[touchpad]\noff_with_mouse = 1\n").is_err());
    }

    #[test]
    fn scroll_speed_is_one_unless_changed_within_a_tenth_to_ten() {
        assert_eq!(Config::default().mouse.scroll_speed, 1.0);
        assert_eq!(Config::from_text("[touchpad]\nscroll_speed = 2.5\n").unwrap().touchpad.scroll_speed, 2.5);
        assert_eq!(Config::from_text("[mouse]\nscroll_speed = 10\n").unwrap().mouse.scroll_speed, 10.0);
        for bad in ["[mouse]\nscroll_speed = 0\n", "[mouse]\nscroll_speed = 0.05\n", "[touchpad]\nscroll_speed = 10.5\n", "[touchpad]\nscroll_speed = nan\n"] {
            assert!(Config::from_text(bad).is_err(), "accepted: {bad}");
        }
    }

    #[test]
    fn the_pointer_is_never_hidden_unless_chosen() {
        let d = Config::default().mouse;
        assert_eq!((d.hide_after, d.hide_while_typing), (0, false));
        let m = Config::from_text("[mouse]\nhide_after = 30\nhide_while_typing = true\n").unwrap().mouse;
        assert_eq!((m.hide_after, m.hide_while_typing), (30, true));
        assert_eq!(Config::from_text("[mouse]\nhide_after = 0\n").unwrap().mouse.hide_after, 0);
        for bad in ["[mouse]\nhide_after = 100000\n", "[mouse]\nhide_after = -1\n", "[mouse]\nhide_while_typing = \"yes\"\n"] {
            assert!(Config::from_text(bad).is_err(), "accepted: {bad}");
        }
        for bad in ["[touchpad]\nhide_after = 30\n", "[touchpad]\nhide_while_typing = true\n"] {
            let why = Config::from_text(bad).unwrap_err();
            assert!(why.contains("[mouse]"), "{why}");
        }
    }

    #[test]
    fn left_handed_is_off_unless_turned_on() {
        assert!(!Config::default().mouse.left_handed);
        assert!(Config::from_text("[mouse]\nleft_handed = true\n").unwrap().mouse.left_handed);
        assert!(Config::from_text("[touchpad]\nleft_handed = \"yes\"\n").is_err());
    }

    #[test]
    fn acceleration_is_the_devices_own_unless_chosen() {
        assert_eq!(Config::default().mouse.acceleration, None);
        assert_eq!(Config::from_text("[mouse]\nacceleration = \"flat\"\n").unwrap().mouse.acceleration, Some(Acceleration::Flat));
        assert_eq!(Config::from_text("[touchpad]\nacceleration = \"adaptive\"\n").unwrap().touchpad.acceleration, Some(Acceleration::Adaptive));
        let why = Config::from_text("[mouse]\nacceleration = \"fast\"\n").unwrap_err();
        assert!(why.contains("acceleration"), "{why}");
    }

    #[test]
    fn num_lock_is_as_it_is_unless_chosen() {
        assert_eq!(Config::default().keyboard.num_lock, None);
        assert_eq!(Config::from_text("[keyboard]\nnum_lock = true\n").unwrap().keyboard.num_lock, Some(true));
        assert_eq!(Config::from_text("[keyboard]\nnum_lock = false\n").unwrap().keyboard.num_lock, Some(false));
        let why = Config::from_text("[keyboard]\nnum_lock = \"on\"\n").unwrap_err();
        assert!(why.contains("num_lock"), "{why}");
    }

    #[test]
    fn the_device_choices_are_unset_until_written() {
        let usual = Config::default();
        for p in [&usual.touchpad, &usual.mouse] {
            assert_eq!((p.middle_emulation, p.tap_drag, p.drag_lock, p.tap_buttons, p.scroll_method), (None, None, None, None, None));
            assert_eq!((p.disable_while_trackpointing, p.three_finger_drag), (None, false));
        }
        assert_eq!(usual.trackpoint, Trackpoint::default());
    }

    #[test]
    fn every_word_of_the_device_choices_is_read_and_a_wrong_one_named() {
        let pad = |line: &str| Config::from_text(&format!("[touchpad]\n{line}\n")).map(|c| c.touchpad);
        for (word, lock) in [("off", DragLock::Off), ("timeout", DragLock::Timeout), ("sticky", DragLock::Sticky)] {
            assert_eq!(pad(&format!("drag_lock = \"{word}\"")).unwrap().drag_lock, Some(lock));
        }
        for (word, map) in [("left-right-middle", TapButtons::LeftRightMiddle), ("left-middle-right", TapButtons::LeftMiddleRight)] {
            assert_eq!(pad(&format!("tap_buttons = \"{word}\"")).unwrap().tap_buttons, Some(map));
        }
        for (word, method) in [("two-finger", ScrollBy::TwoFinger), ("edge", ScrollBy::Edge), ("none", ScrollBy::None)] {
            assert_eq!(pad(&format!("scroll_method = \"{word}\"")).unwrap().scroll_method, Some(method));
        }
        let p = pad("tap_drag = false\ndisable_while_trackpointing = false\nthree_finger_drag = true\nmiddle_emulation = true").unwrap();
        assert_eq!((p.tap_drag, p.disable_while_trackpointing, p.three_finger_drag, p.middle_emulation), (Some(false), Some(false), true, Some(true)));
        for (line, key) in [("drag_lock = \"on\"", "drag_lock"), ("tap_buttons = \"left\"", "tap_buttons"), ("scroll_method = \"wheel\"", "scroll_method"), ("tap_drag = 1", "tap_drag"), ("three_finger_drag = \"yes\"", "three_finger_drag")] {
            let why = pad(line).unwrap_err();
            assert!(why.contains(key), "{why}");
        }
    }

    #[test]
    fn a_touchpad_choice_under_mouse_is_refused_and_the_trackpoint_is_checked() {
        for line in ["tap_drag = true", "drag_lock = \"off\"", "tap_buttons = \"left-right-middle\"", "scroll_method = \"edge\"", "disable_while_trackpointing = true", "three_finger_drag = true"] {
            let why = Config::from_text(&format!("[mouse]\n{line}\n")).unwrap_err();
            assert!(why.contains(line.split(' ').next().unwrap()), "{why}");
        }
        assert_eq!(Config::from_text("[mouse]\nmiddle_emulation = true\n").unwrap().mouse.middle_emulation, Some(true));
        let stick = Config::from_text("[trackpoint]\nspeed = -0.5\nacceleration = \"flat\"\nnatural_scroll = true\nmiddle_emulation = false\n").unwrap().trackpoint;
        assert_eq!((stick.speed, stick.acceleration, stick.natural_scroll, stick.middle_emulation), (Some(-0.5), Some(Acceleration::Flat), Some(true), Some(false)));
        assert!(Config::from_text("[trackpoint]\nspeed = 1.5\n").unwrap_err().contains("trackpoint.speed"));
        assert!(Config::from_text("[trackpoint]\nhide_after = 3\n").is_err());
    }

    #[test]
    fn shift_with_a_volume_or_brightness_key_is_the_fine_step() {
        let config = Config::default();
        let shift = ModifiersState { shift: true, ..Default::default() };
        for (key, action, word) in [
            (Keysym::XF86_AudioRaiseVolume, Action::VolumeUpFine, "volume-up-fine"),
            (Keysym::XF86_AudioLowerVolume, Action::VolumeDownFine, "volume-down-fine"),
            (Keysym::XF86_MonBrightnessUp, Action::BrightnessUpFine, "brightness-up-fine"),
            (Keysym::XF86_MonBrightnessDown, Action::BrightnessDownFine, "brightness-down-fine"),
        ] {
            assert_eq!(config.action_for(&shift, key), Some(action));
            assert_eq!(action.media(), Some(word));
            assert!(action.works_locked());
            assert_eq!(Action::named(word), Some(action));
        }
        // a person's own use of those keys wins over the new default
        let own = Config::from_text("[shortcuts]\nterminal = \"Shift+XF86AudioRaiseVolume\"\n").unwrap();
        assert_eq!(own.action_for(&shift, Keysym::XF86_AudioRaiseVolume), Some(Action::Terminal));
    }

    #[test]
    fn a_release_or_hold_shortcut_is_kept_apart_and_a_wrong_one_refused() {
        assert!(Config::default().timed.is_empty());
        let config = Config::from_text("[shortcuts]\nterminal = [\"Release:Super+X\", \"hold:Super+F5\"]\n").unwrap();
        let logo = ModifiersState { logo: true, ..Default::default() };
        assert_eq!(config.timed_for(&logo, Keysym::x), (None, Some(Action::Terminal)));
        assert_eq!(config.timed_for(&logo, Keysym::F5), (Some(Action::Terminal), None));
        // the plain bind of the same keys stays, for a short press
        assert_eq!(config.action_for(&logo, Keysym::x), Some(Action::PowerMenu));
        for bad in ["\"Tap:Super+X\"", "\"Release:XF86PowerOff\"", "\"Hold:Super+XF86PowerOff\"", "\"Release:x\""] {
            assert!(Config::from_text(&format!("[shortcuts]\nterminal = {bad}\n")).is_err(), "{bad}");
        }
        assert!(Config::from_text("[shortcuts]\nnext-window = \"Release:Super+X\"\n").is_err());
        for bad in ["\"Release:Super+L\"", "\"Hold:Super+L\""] {
            assert!(Config::from_text(&format!("[shortcuts]\nlock = {bad}\n")).is_err(), "{bad}");
        }
        assert!(Config::from_text("[keyboard]\nper_window = true\n").unwrap().keyboard.per_window);
        assert!(!Config::default().keyboard.per_window);
    }

    #[test]
    fn the_touch_choices_and_the_double_click_time_have_bounds() {
        let usual = Config::default();
        assert!(!usual.touchscreen.show_touches && usual.touchscreen.hold_right_click.is_empty() && usual.touchscreen.enabled);
        assert_eq!(usual.double_click(), None);
        let set = Config::from_text("[touchscreen]\nshow_touches = true\nhold_right_click = [\"*\"]\n[mouse]\ndouble_click_ms = 1200\n").unwrap();
        assert!(set.touchscreen.show_touches && set.touchscreen.hold_right_click == ["*"]);
        assert_eq!(set.double_click(), Some(std::time::Duration::from_millis(1200)));
        for ms in [100, 2000] {
            assert!(Config::from_text(&format!("[mouse]\ndouble_click_ms = {ms}\n")).is_ok());
        }
        for bad in ["[mouse]\ndouble_click_ms = 99\n", "[mouse]\ndouble_click_ms = 2001\n", "[touchpad]\ndouble_click_ms = 500\n", "[touchscreen]\nhold_right_click = \"*\"\n"] {
            assert!(Config::from_text(bad).is_err(), "{bad}");
        }
        let many = format!("[touchscreen]\nhold_right_click = [{}]\n", "\"a\",".repeat(65));
        assert!(Config::from_text(&many).is_err());
    }

    #[test]
    fn secondary_click_is_the_corner_unless_two_fingers_are_chosen() {
        assert_eq!(Config::default().touchpad.secondary_click, SecondaryClick::Corner);
        assert_eq!(Config::from_text("[touchpad]\nsecondary_click = \"two_fingers\"\n").unwrap().touchpad.secondary_click, SecondaryClick::TwoFingers);
        let why = Config::from_text("[touchpad]\nsecondary_click = \"diagonal\"\n").unwrap_err();
        assert!(why.contains("secondary_click"), "{why}");
    }

    #[test]
    fn recording_settings_are_read_checked_and_quiet_by_default() {
        let usual = Config::default().recording;
        assert!(!usual.microphone && !usual.replay && !usual.clicks && usual.computer_sound && usual.pointer);
        assert_eq!((usual.fps, usual.countdown, usual.replay_seconds, usual.min_free_mb), (30, 3, 30, 500));
        let set = Config::from_text("[recording]\nfps = 60\nmicrophone = true\nfolder = \"~/v\"\ncountdown = 0\nencoder = \"software\"\n").unwrap().recording;
        assert!(set.microphone && set.fps == 60 && set.folder == "~/v" && set.countdown == 0 && set.encoder == "software");
        for bad in ["fps = 25", "countdown = 11", "encoder = \"gpu\"", "replay_seconds = 5", "min_free_mb = 0", "microfone = true"] {
            assert!(Config::from_text(&format!("[recording]\n{bad}\n")).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_recording_keys_are_bound_and_clash_with_nothing() {
        let config = Config::default();
        for (keys, action) in [("Super+Shift+R", Action::Record), ("Super+Alt+R", Action::RecordScreen), ("Super+Alt+G", Action::ReplaySave), ("Super+R", Action::Run), ("Super+H", Action::VoiceTyping)] {
            let chord = Chord::parse(keys).unwrap();
            let bound: Vec<Action> = config.shortcuts.iter().filter(|(c, _)| *c == chord).map(|(_, a)| *a).collect();
            assert_eq!(bound, [action], "{keys}");
        }
    }

    #[test]
    fn screenshot_settings_are_read_and_default_to_copy_and_card() {
        let usual = Config::default().screenshots;
        assert!(usual.folder.is_empty() && usual.copy && usual.card);
        let set = Config::from_text("[screenshots]\nfolder = \"~/s\"\ncopy = false\ncard = false\n").unwrap().screenshots;
        assert_eq!((set.folder.as_str(), set.copy, set.card), ("~/s", false, false));
        // a folder that names nothing does not stop the file; the screenshot says so
        assert!(Config::from_text("[screenshots]\nfolder = \"nowhere\"\n").is_ok());
        assert!(Config::from_text("[screenshots]\ncpoy = true\n").is_err());
    }

    #[test]
    fn alt_print_is_the_window_in_use_and_print_stays_the_screen() {
        let c = Config::default();
        assert_eq!(c.action_for(&mods(false, true, false, false), Keysym::Print), Some(Action::ScreenshotWindow));
        assert_eq!(c.action_for(&mods(false, false, false, false), Keysym::Print), Some(Action::Screenshot));
        assert!(!Action::ScreenshotWindow.works_locked());
    }

    #[test]
    fn mistakes_are_refused_with_a_reason() {
        for bad in [
            "[display]\nscale = 0\n",
            "[display]\nscale = 1.1\n",
            "[display]\nscale = 3.25\n",
            "[display]\nscale = \"2\"\n",
            "[keyboard]\nrepeat_delay = 1\n",
            "[mouse]\nspeed = 3.0\n",
            "[shortcuts]\nfly = \"Super+F\"\n",
            "[shortcuts]\nclose = \"Hyper+F\"\n",
            "[shortcuts]\nclose = \"Super+Nothing\"\n",
            "[shortcuts]\nclose = \"q\"\n",
            "[shortcuts]\nclose = \"Shift+q\"\n",
            "[display]\nscail = 2\n",
            "[power]\nscreen_off_after = 1\n",
            "[appearance]\nshadow_size = 65\n",
            "[appearance]\nshadow_strength = 1.5\n",
            "[appearance]\nshadow_strength = nan\n",
            "[appearance]\nshadow_colour = \"black\"\n",
            "[power]\nsuspend_after = 5\n",
            "[power]\nsuspend_after_on_battery = 100000\n",
            "[power]\nsuspend_on_lid_close = 1\n",
            "[power]\npower_button = 1\n",
            "not toml [",
        ] {
            assert!(Config::from_text(bad).is_err(), "accepted: {bad}");
        }
    }

    #[test]
    fn the_sound_and_light_keys_are_there_and_work_locked() {
        let c = Config::default();
        let none = mods(false, false, false, false);
        for (key, action) in [
            (Keysym::XF86_AudioRaiseVolume, Action::VolumeUp),
            (Keysym::XF86_AudioMute, Action::VolumeMute),
            (Keysym::XF86_MonBrightnessDown, Action::BrightnessDown),
        ] {
            assert_eq!(c.action_for(&none, key), Some(action));
            assert!(action.works_locked());
        }
        assert!(!Action::Terminal.works_locked() && !Action::Close.works_locked() && !Action::Screenshot.works_locked());
        // the power button is acted on while locked, but only the settings say what that does
        assert_eq!(c.action_for(&none, Keysym::XF86_PowerOff), Some(Action::PowerButton));
        assert!(Action::PowerButton.works_locked());
    }
}

#[cfg(test)]
mod window_settings_tests {
    use super::*;

    #[test]
    fn a_slideshow_needs_a_full_path_and_a_sensible_pace() {
        let read = |lines: &str| Config::from_text(&format!("[appearance]\n{lines}")).map(|c| c.slideshow);
        let got = read("slideshow = \"/walls\"\nslideshow_shuffle = true").unwrap();
        assert_eq!((got.folder, got.every, got.shuffle), (Some("/walls".into()), 1800, true));
        assert_eq!(read("slideshow = \"\"").unwrap().folder, None);
        assert!(read("slideshow = \"walls\"").is_err());
        assert!(read("slideshow_every = 4").is_err());
        assert!(read("slideshow_every = 90000").is_err());
    }

    #[test]
    fn follows_the_mouse_and_its_delays_are_read() {
        let w = Config::from_text("[windows]\nfocus = \"follows-mouse\"\nfocus_delay = 300\nraise_delay = 500\nshow_size = false\n").unwrap().windows;
        assert_eq!(w.focus, Focus::FollowsMouse);
        assert_eq!(w.focus_delay(), std::time::Duration::from_millis(300));
        assert_eq!(w.raise_delay(), Some(std::time::Duration::from_millis(500)));
        assert!(!w.show_size());
        assert!(!w.show_size_moving);
        assert!(Config::from_text("[windows]\nshow_size_moving = true\n").unwrap().windows.show_size_moving);
        // the old word still works, and the defaults are 150 ms, no raising and a size shown
        assert_eq!(Config::from_text("[windows]\nfocus = \"hover\"\n").unwrap().windows.focus, Focus::FollowsMouse);
        let d = Config::from_text("").unwrap().windows;
        assert_eq!((d.focus_delay(), d.raise_delay(), d.show_size()), (std::time::Duration::from_millis(150), None, true));
        assert!(Config::from_text("[windows]\nfocus_delay = -1\n").is_err());
        assert!(Config::from_text("[windows]\nfocus = \"tap\"\n").is_err());
        // a long delay is kept to ten seconds
        assert_eq!(Config::from_text("[windows]\nfocus_delay = 99999\n").unwrap().windows.focus_delay(), std::time::Duration::from_secs(10));
    }

    #[test]
    fn placement_is_read_under_either_name() {
        assert_eq!(Config::from_text("[windows]\nplacement = \"center\"\n").unwrap().windows.place, Place::Center);
        assert_eq!(Config::from_text("[windows]\nplace = \"center\"\n").unwrap().windows.place, Place::Center);
    }

    #[test]
    fn force_close_has_a_key_that_can_be_moved() {
        let c = Config::from_text("").unwrap();
        assert!(c.shortcuts.iter().any(|(_, a)| *a == Action::ForceClose));
        assert!(Config::from_text("[shortcuts]\nforce-close = \"Super+Shift+K\"\n").is_ok());
    }

    #[test]
    fn dimming_unused_windows_and_the_picked_colours_form() {
        assert!(!Config::from_text("").unwrap().appearance.dim_inactive);
        assert!(Config::from_text("[appearance]\ndim_inactive = true\n").unwrap().appearance.dim_inactive);
        assert_eq!(Config::from_text("").unwrap().colour_pick.form, "hex");
        assert_eq!(Config::from_text("[colour_pick]\nform = \"rgb\"\n").unwrap().colour_pick.form, "rgb");
        assert!(Config::from_text("[colour_pick]\nform = \"hsl\"\n").is_err());
        let c = Config::default();
        let held = ModifiersState { shift: true, logo: true, ..Default::default() };
        assert_eq!(c.action_for(&held, Keysym::c), Some(Action::PickColour));
    }

    #[test]
    fn dim_parent_is_off_unless_set() {
        assert!(!Config::from_text("").unwrap().appearance.dim_parent);
        assert!(Config::from_text("[appearance]\ndim_parent = true\n").unwrap().appearance.dim_parent);
    }

    #[test]
    fn window_settings_have_the_usual_defaults() {
        let w = Config::from_text("").unwrap().windows;
        assert!(w.shake());
        assert_eq!(w.focus, Focus::Click);
        assert_eq!(w.place, Place::Cascade);
        assert!(!w.remember);
        assert!(w.snap_layouts());
    }

    #[test]
    fn the_stretch_shortcuts_are_there_and_can_be_moved() {
        let c = Config::from_text("").unwrap();
        assert!(c.shortcuts.iter().any(|(_, a)| *a == Action::MaximiseVertical));
        assert!(c.shortcuts.iter().any(|(_, a)| *a == Action::MaximiseHorizontal));
        assert!(Config::from_text("[shortcuts]\nmaximise-vertical = \"Super+Z\"\n").is_ok());
        assert!(Config::from_text("[shortcuts]\nmaximise-diagonal = \"Super+Z\"\n").is_err());
    }

    #[test]
    fn window_settings_are_read_and_checked() {
        let w = Config::from_text("[windows]\nshake = false\nfocus = \"hover\"\nplace = \"center\"\nremember = true\n").unwrap().windows;
        assert!(!w.shake());
        assert_eq!(w.focus, Focus::FollowsMouse);
        assert_eq!(w.place, Place::Center);
        assert!(w.remember);
        assert!(Config::from_text("[windows]\nremember = \"yes\"\n").is_err());
        assert!(Config::from_text("[windows]\nfocus = \"tap\"\n").is_err());
        assert!(Config::from_text("[windows]\nplace = \"random\"\n").is_err());
        assert!(Config::from_text("[windows]\nshake = \"yes\"\n").is_err());
        assert!(!Config::from_text("[windows]\nsnap_layouts = false\n").unwrap().windows.snap_layouts());
        assert!(Config::from_text("[windows]\nsnap_layouts = \"yes\"\n").is_err());
        // off unless set; at most MOST_RESISTANCE pixels
        assert_eq!(Config::default().windows.edge_resistance, 0);
        assert_eq!(Config::from_text("[windows]\nedge_resistance = 24\n").unwrap().windows.edge_resistance, 24);
        assert!(Config::from_text("[windows]\nedge_resistance = 201\n").is_err());
        assert!(Config::from_text("[windows]\nedge_resistance = -1\n").is_err());
        // the window switcher: thumbnails and the peek unless set; only the two looks and yes or no
        assert_eq!(Config::default().windows.switcher, SwitcherLook::Thumbnails);
        assert!(Config::default().windows.switcher_peek());
        assert_eq!(Config::from_text("[windows]\nswitcher = \"list\"\n").unwrap().windows.switcher, SwitcherLook::List);
        assert!(!Config::from_text("[windows]\nswitcher_peek = false\n").unwrap().windows.switcher_peek());
        assert!(Config::from_text("[windows]\nswitcher = \"tiles\"\n").is_err());
        assert!(Config::from_text("[windows]\nswitcher_peek = \"yes\"\n").is_err());
        // the desktop menu and the lock screen's eye: on for the menu, off for the eye unless set
        assert!(Config::default().windows.desktop_menu());
        assert!(!Config::from_text("[windows]\ndesktop_menu = false\n").unwrap().windows.desktop_menu());
        assert!(Config::from_text("[windows]\ndesktop_menu = \"yes\"\n").is_err());
        assert!(!Config::default().lock.reveal);
        assert!(Config::from_text("[lock]\nreveal = true\n").unwrap().lock.reveal);
        assert!(Config::from_text("[lock]\nreveal = \"yes\"\n").is_err());
        // the bell: sound unless set
        assert_eq!(Config::default().sounds.bell, Bell::Sound);
        assert_eq!(Config::from_text("[sounds]\nbell = \"flash\"\n").unwrap().sounds.bell, Bell::Flash);
        assert_eq!(Config::from_text("[sounds]\nbell = \"off\"\n").unwrap().sounds.bell, Bell::Off);
        assert!(Config::from_text("[sounds]\nbell = \"loud\"\n").is_err());
        assert!(Config::from_text("[sounds]\nvolume = 3\n").is_err());
    }

    #[test]
    fn alt_grave_cycles_the_windows_of_the_program_in_use() {
        let c = Config::from_text("").unwrap();
        let alt = ModifiersState { alt: true, ..Default::default() };
        assert_eq!(c.action_for(&alt, Keysym::grave), Some(Action::NextProgramWindow));
        let moved = Config::from_text("[shortcuts]\nnext-program-window = \"Super+grave\"\n").unwrap();
        let logo = ModifiersState { logo: true, ..Default::default() };
        assert_eq!(moved.action_for(&logo, Keysym::grave), Some(Action::NextProgramWindow));
        assert_eq!(moved.action_for(&alt, Keysym::grave), None);
    }
}
