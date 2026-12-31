//! Version 1 preset schema types matching `docs/PRESETS.md`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ui_sizes::{BarSizes, UiSizes};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub schema: u32,
    pub meta: PresetMeta,
    pub look: LookConfig,
    pub windows: WindowsConfig,
    #[serde(default)]
    pub bar: Vec<BarConfig>,
    pub launcher: LauncherConfig,
    /// The sizes of the parts that are not bars (the menu, the pointer ...), each on its own.
    #[serde(default, skip_serializing_if = "UiSizes::is_empty")]
    pub ui: UiSizes,
    /// Which graphics card apps prefer.
    #[serde(default, skip_serializing_if = "GpuConfig::is_empty")]
    pub gpu: GpuConfig,
    /// The sounds the shell plays.
    #[serde(default)]
    pub sounds: SoundConfig,
    /// How notifications are shown.
    #[serde(default)]
    pub notifications: NoticeConfig,
    // always written: the Settings app offers what it finds in the file the desktop comes with
    #[serde(default)]
    pub taskbar: crate::choices::TaskbarConfig,
    #[serde(default)]
    pub clock: crate::choices::ClockConfig,
    #[serde(default)]
    pub osd: crate::choices::OsdConfig,
}

/// `[notifications]`: how long a pop-up stays when its program does not say, and whether the text is left out while the
/// screen is locked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoticeConfig {
    #[serde(default = "default_true")]
    pub hide_when_locked: bool,
    /// 1 to 60.
    #[serde(default = "default_popup_seconds")]
    pub popup_seconds: u16,
    /// Do not disturb by schedule: from and to, `HH:MM`; over midnight is allowed. Both or neither.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiet_from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiet_to: Option<String>,
    /// Do not disturb while the window in use is full screen.
    #[serde(default = "default_true")]
    pub quiet_fullscreen: bool,
    /// Do not disturb while the screen, or a part of it, is shared: nothing pops up for those watching but what is
    /// critical. Written only when off, so that a saved preset stays readable where this key is not known.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub quiet_sharing: bool,
    #[serde(default)]
    pub corner: crate::choices::NoticeCorner,
    /// The most pop-ups on the screen at once.
    #[serde(default = "default_most_popups")]
    pub most: u8,
}
fn default_most_popups() -> u8 {
    4
}

fn default_popup_seconds() -> u16 {
    5
}

impl Default for NoticeConfig {
    fn default() -> Self {
        Self {
            hide_when_locked: true,
            popup_seconds: default_popup_seconds(),
            quiet_from: None,
            quiet_to: None,
            quiet_fullscreen: true,
            quiet_sharing: true,
            corner: Default::default(),
            most: default_most_popups(),
        }
    }
}

impl NoticeConfig {
    pub fn schedule(&self) -> crate::quiet::Schedule {
        let time = |t: &Option<String>| t.as_deref().and_then(crate::quiet::parse_time);
        crate::quiet::Schedule { from: time(&self.quiet_from), to: time(&self.quiet_to) }
    }
}

/// The sounds the shell plays. The notification sound is on unless the preset turns it off; it is silent in do not
/// disturb whatever this says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SoundConfig {
    #[serde(default = "default_true")]
    pub notifications: bool,
}

impl Default for SoundConfig {
    fn default() -> Self {
        Self {
            notifications: true,
        }
    }
}

/// The graphics card each app prefers on a laptop with two: app id (the name of its `.desktop` file without the
/// extension) to "auto" (also "hybrid"), "intel" or "nvidia". The names are checked when the preset is read; the shell
/// turns them into environment variables for programs started from it (a preference, not a lock).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GpuConfig {
    #[serde(default)]
    pub apps: BTreeMap<String, String>,
}

impl GpuConfig {
    pub fn is_empty(&self) -> bool {
        self.apps.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresetMeta {
    pub id: String,
    pub name: String,
    pub author: String,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeMode {
    Dark,
    Light,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FontConfig {
    pub family: String,
    pub size: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GlassConfig {
    pub opacity: f32,
    pub blur: bool,
    pub radius: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LookConfig {
    pub mode: ThemeMode,
    pub accent: String,
    pub font: FontConfig,
    pub icons: String,
    pub wallpaper: Option<String>,
    pub motion: f32,
    pub glass: GlassConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WindowButtonsSide {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TilingMode {
    Off,
    Tiling,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowsConfig {
    pub buttons: WindowButtonsSide,
    pub button_style: String,
    pub corner_radius: u16,
    pub open_animation: String,
    pub minimize_animation: String,
    pub tiling: TilingMode,
    pub gap: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BarScreen {
    All,
    Primary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BarLength {
    Fill,
    Fit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BarAlign {
    Start,
    Center,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BarVisibility {
    Always,
    AutoHide,
    DodgeWindows,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BarConfig {
    pub id: String,
    pub screen: BarScreen,
    pub edge: Edge,
    pub size: u16,
    pub length: BarLength,
    pub align: BarAlign,
    pub floating: bool,
    pub margin: u16,
    pub visibility: BarVisibility,
    #[serde(default)]
    pub part: Vec<PartSpec>,
    /// What is inside this bar, sized on its own: `[bar.sizes]` and `[bar.sizes.part.clock]`.
    #[serde(default, skip_serializing_if = "BarSizes::is_empty")]
    pub sizes: BarSizes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WeatherUnit {
    Celsius,
    Fahrenheit,
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum PartSpec {
    LauncherButton {
        #[serde(default)]
        icon: Option<String>,
    },
    Tasks {
        #[serde(default)]
        pinned: Vec<String>,
        #[serde(default = "default_true")]
        group: bool,
        /// A card with a picture of each window opens when the pointer rests on its button (`thumbnails = false` turns it off).
        #[serde(default = "default_true")]
        thumbnails: bool,
    },
    PinnedApps {
        #[serde(default)]
        apps: Vec<String>,
    },
    Spacer {
        #[serde(default = "default_true")]
        flex: bool,
    },
    Separator,
    Clock {
        #[serde(default = "default_true")]
        show_date: bool,
        #[serde(default = "default_true")]
        use_24h: bool,
        /// Extra time zones (IANA names such as `Europe/Berlin`), shown in the clock's tooltip.
        #[serde(default)]
        zones: Vec<String>,
    },
    Calendar {
        #[serde(default)]
        show_week_numbers: bool,
    },
    Tray {
        #[serde(default)]
        max_visible: Option<u16>,
        /// Icons never shown, by the name in their tip or the program's name for itself.
        #[serde(default)]
        hidden: Vec<String>,
        /// Pixels between the icons; none: 2.
        #[serde(default)]
        spacing: Option<u16>,
        /// The card with the other icons also opens when the pointer rests on the arrow.
        #[serde(default)]
        hover: bool,
    },
    QuickSettings {
        #[serde(default)]
        compact: bool,
    },
    Volume {
        #[serde(default = "default_true")]
        show_percentage: bool,
    },
    Network {
        #[serde(default = "default_true")]
        show_name: bool,
    },
    Battery {
        #[serde(default = "default_true")]
        show_percentage: bool,
    },
    Media {
        #[serde(default = "default_true")]
        show_art: bool,
    },
    Notifications {
        #[serde(default = "default_true")]
        show_count: bool,
    },
    /// The removable drives (USB sticks and cards): a button with a card, shown only while one is plugged in.
    Drives,
    /// The Task View button: toggles the window overview (Super+W). Put right after the start button.
    TaskView,
    /// The sign that the screen is shared, with Stop: shown only while something is.
    ScreenShare,
    /// The sign that the screen is recorded, with the time and Stop (and instant replay's, with Save): shown only while
    /// one of them runs.
    Recording,
    Workspaces {
        #[serde(default = "default_true")]
        show_names: bool,
    },
    WindowTitle {
        #[serde(default)]
        max_chars: Option<u16>,
    },
    AppMenu,
    ShowDesktop,
    /// The keyboard layout in use ("EN", "UR"), shown only with two or more; a click takes the next one.
    KeyboardLayout,
    Search {
        #[serde(default)]
        placeholder: Option<String>,
    },
    Island {
        #[serde(default = "default_true")]
        expand_on_hover: bool,
    },
    Dock {
        #[serde(default)]
        apps: Vec<String>,
        #[serde(default = "default_true")]
        magnify: bool,
    },
    DockFolder {
        name: String,
        #[serde(default)]
        apps: Vec<String>,
    },
    Weather {
        #[serde(default = "default_celsius")]
        unit: WeatherUnit,
    },
    SystemMonitor {
        #[serde(default = "default_true")]
        show_cpu: bool,
        #[serde(default = "default_true")]
        show_memory: bool,
    },
}

/// The names of all kinds of part, as a preset writes them.
pub const PART_NAMES: &[&str] = &[
    "launcher-button",
    "tasks",
    "pinned-apps",
    "spacer",
    "separator",
    "clock",
    "calendar",
    "tray",
    "quick-settings",
    "volume",
    "network",
    "battery",
    "media",
    "notifications",
    "drives",
    "task-view",
    "screen-share",
    "recording",
    "workspaces",
    "window-title",
    "app-menu",
    "show-desktop",
    "keyboard-layout",
    "search",
    "island",
    "dock",
    "dock-folder",
    "weather",
    "system-monitor",
];

impl PartSpec {
    /// The name a preset uses for this kind of part.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::LauncherButton { .. } => "launcher-button",
            Self::Tasks { .. } => "tasks",
            Self::PinnedApps { .. } => "pinned-apps",
            Self::Spacer { .. } => "spacer",
            Self::Separator => "separator",
            Self::Clock { .. } => "clock",
            Self::Calendar { .. } => "calendar",
            Self::Tray { .. } => "tray",
            Self::QuickSettings { .. } => "quick-settings",
            Self::Volume { .. } => "volume",
            Self::Network { .. } => "network",
            Self::Battery { .. } => "battery",
            Self::Media { .. } => "media",
            Self::Notifications { .. } => "notifications",
            Self::Drives => "drives",
            Self::TaskView => "task-view",
            Self::ScreenShare => "screen-share",
            Self::Recording => "recording",
            Self::Workspaces { .. } => "workspaces",
            Self::WindowTitle { .. } => "window-title",
            Self::AppMenu => "app-menu",
            Self::ShowDesktop => "show-desktop",
            Self::KeyboardLayout => "keyboard-layout",
            Self::Search { .. } => "search",
            Self::Island { .. } => "island",
            Self::Dock { .. } => "dock",
            Self::DockFolder { .. } => "dock-folder",
            Self::Weather { .. } => "weather",
            Self::SystemMonitor { .. } => "system-monitor",
        }
    }
}

/// The bars as they are built: a preset saved before the drive button existed has no `drives` part, so one is put after
/// the first status button. It shows only while a drive is plugged in. A preset that places it itself is left as it is.
pub fn with_drive_button(bars: &[BarConfig]) -> Vec<BarConfig> {
    let mut bars = bars.to_vec();
    if bars.iter().any(|b| b.part.contains(&PartSpec::Drives)) {
        return bars;
    }
    for bar in &mut bars {
        if let Some(at) = bar.part.iter().position(|p| matches!(p, PartSpec::QuickSettings { .. })) {
            bar.part.insert(at + 1, PartSpec::Drives);
            break;
        }
    }
    bars
}

/// The bars as they are built: a preset that does not place the sharing sign itself gets it before the tray or the
/// status button, on a bar that always stays when there is one, so that it can be seen. It takes no room while nothing
/// is shared.
pub fn with_share_sign(bars: &[BarConfig]) -> Vec<BarConfig> {
    with_sign(bars, PartSpec::ScreenShare)
}

/// The same for the sign that the screen is recorded.
pub fn with_record_sign(bars: &[BarConfig]) -> Vec<BarConfig> {
    with_sign(bars, PartSpec::Recording)
}

fn with_sign(bars: &[BarConfig], sign: PartSpec) -> Vec<BarConfig> {
    let mut bars = bars.to_vec();
    if bars.iter().any(|b| b.part.contains(&sign)) {
        return bars;
    }
    let status = |b: &BarConfig| b.part.iter().position(|p| matches!(p, PartSpec::Tray { .. } | PartSpec::QuickSettings { .. }));
    let always = |b: &BarConfig| b.visibility == BarVisibility::Always;
    let best = bars
        .iter()
        .position(|b| always(b) && status(b).is_some())
        .or_else(|| bars.iter().position(always))
        .or_else(|| bars.iter().position(|b| status(b).is_some()))
        .or_else(|| (!bars.is_empty()).then_some(0));
    if let Some(bar) = best.map(|i| &mut bars[i]) {
        let at = status(bar).unwrap_or(bar.part.len());
        bar.part.insert(at, sign);
    }
    bars
}

/// Whether the taskbar's own sharing sign can be counted on to be seen: it is on a bar that always stays and no window
/// fills a screen. When not, a small sign of its own is shown over everything.
pub fn share_sign_seen(bars: &[BarConfig], fullscreen: bool) -> bool {
    !fullscreen && sign_stays(&with_share_sign(bars), &PartSpec::ScreenShare)
}

/// The same for the recording's sign.
pub fn record_sign_seen(bars: &[BarConfig], fullscreen: bool) -> bool {
    !fullscreen && sign_stays(&with_record_sign(bars), &PartSpec::Recording)
}

fn sign_stays(bars: &[BarConfig], sign: &PartSpec) -> bool {
    bars.iter().any(|b| b.visibility == BarVisibility::Always && b.part.contains(sign))
}

/// The bars as they are built: a preset saved before the Task View button existed has none, so one is put right after
/// the start button of the first bar that has one. A preset that places it itself is left as it is, and a bar without a
/// start button gets none.
pub fn with_task_view(bars: &[BarConfig]) -> Vec<BarConfig> {
    let mut bars = bars.to_vec();
    if bars.iter().any(|b| b.part.contains(&PartSpec::TaskView)) {
        return bars;
    }
    for bar in &mut bars {
        if let Some(at) = bar.part.iter().position(|p| matches!(p, PartSpec::LauncherButton { .. })) {
            bar.part.insert(at + 1, PartSpec::TaskView);
            break;
        }
    }
    bars
}

fn default_true() -> bool {
    true
}

fn default_celsius() -> WeatherUnit {
    WeatherUnit::Celsius
}

/// The bars without what the person switched off: the desktop view button, the desktop numbers.
pub fn without_hidden(bars: &[BarConfig], task_view: bool, numbers: bool) -> Vec<BarConfig> {
    let mut bars = bars.to_vec();
    for bar in &mut bars {
        bar.part.retain(|p| match p {
            PartSpec::TaskView => task_view,
            PartSpec::Workspaces { .. } => numbers,
            _ => true,
        });
    }
    bars
}

/// The bars with the start button and the programs in the middle: they are taken together, in the order they have,
/// and put between two flexible spaces in place of the bar's own. What stood before the first of them stays at the start,
/// all else at the end. A bar without a start button or a list of programs is left as it is.
pub fn centred(bars: &[BarConfig]) -> Vec<BarConfig> {
    let middle = |p: &PartSpec| {
        matches!(
            p,
            PartSpec::LauncherButton { .. }
                | PartSpec::TaskView
                | PartSpec::Search { .. }
                | PartSpec::Workspaces { .. }
                | PartSpec::Tasks { .. }
                | PartSpec::PinnedApps { .. }
        )
    };
    let mut bars = bars.to_vec();
    for bar in &mut bars {
        if !bar.part.iter().any(|p| matches!(p, PartSpec::LauncherButton { .. } | PartSpec::Tasks { .. })) {
            continue;
        }
        let flex = |p: &PartSpec| matches!(p, PartSpec::Spacer { flex: true });
        let first = bar.part.iter().position(middle).unwrap_or(0);
        let (before, rest) = bar.part.split_at(first);
        let mut built: Vec<PartSpec> = before.iter().filter(|p| !flex(p)).cloned().collect();
        built.push(PartSpec::Spacer { flex: true });
        built.extend(rest.iter().filter(|p| middle(p)).cloned());
        built.push(PartSpec::Spacer { flex: true });
        built.extend(rest.iter().filter(|p| !middle(p) && !flex(p)).cloned());
        bar.part = built;
    }
    bars
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LauncherConfig {
    pub style: String,
    pub width: u16,
    pub recommended: bool,
    /// Programs started often from the Start menu come first among equally good search results. False records nothing.
    /// Written only when off, so that a saved preset stays readable where this key is not known.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub rank_by_use: bool,
    /// Emoji whose name starts with what is typed are offered under the search results. Written only when off.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub emoji: bool,
    /// The search of the web offered when nothing on this computer matches: a name `links::search` knows, or "off".
    #[serde(default = "default_search", skip_serializing_if = "is_default_search")]
    pub web_search: String,
    /// The person's own words for addresses, each `word=https://…`, with `{q}` for what follows the word.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<String>,
    /// `kill name` in the search box offers to end that program. Written only when off.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub end_programs: bool,
}

fn default_search() -> String {
    "duckduckgo".to_owned()
}

fn is_default_search(engine: &str) -> bool {
    engine == "duckduckgo"
}

fn is_true(on: &bool) -> bool {
    *on
}

#[cfg(test)]
mod drive_button_tests {
    use super::*;

    fn bar(part: Vec<PartSpec>) -> BarConfig {
        BarConfig {
            id: "b".into(),
            screen: BarScreen::Primary,
            edge: Edge::Bottom,
            size: 48,
            length: BarLength::Fill,
            align: BarAlign::Center,
            floating: false,
            margin: 0,
            visibility: BarVisibility::Always,
            part,
            sizes: Default::default(),
        }
    }

    #[test]
    fn a_saved_preset_without_the_drive_button_gets_one_by_the_status_button() {
        let status = PartSpec::QuickSettings { compact: false };
        let built = with_drive_button(&[bar(vec![status.clone()]), bar(vec![status.clone()])]);
        assert_eq!(built[0].part, vec![status.clone(), PartSpec::Drives]);
        assert_eq!(built[1].part, vec![status.clone()], "one is enough");
        // placed by the preset itself, or no status button: left as it is
        let own = [bar(vec![PartSpec::Drives, status])];
        assert_eq!(with_drive_button(&own), own.to_vec());
        let none = [bar(vec![PartSpec::Drives])];
        assert_eq!(with_drive_button(&none), none.to_vec());
        let plain = [bar(vec![PartSpec::AppMenu])];
        assert_eq!(with_drive_button(&plain), plain.to_vec());
    }

    #[test]
    fn the_sharing_sign_stands_before_the_tray_on_a_bar_that_stays() {
        let status = PartSpec::QuickSettings { compact: false };
        let tray = PartSpec::Tray { max_visible: None, hidden: Vec::new(), spacing: None, hover: false };
        let mut hiding = bar(vec![status.clone()]);
        hiding.visibility = BarVisibility::AutoHide;
        let built = with_share_sign(&[hiding.clone(), bar(vec![PartSpec::Spacer { flex: true }, tray.clone(), status.clone()])]);
        assert_eq!(built[0], hiding);
        assert_eq!(built[1].part, vec![PartSpec::Spacer { flex: true }, PartSpec::ScreenShare, tray, status.clone()]);
        // no status on a bar that stays: it goes at its end; only a hiding bar: it goes there
        assert_eq!(with_share_sign(&[hiding.clone(), bar(vec![PartSpec::AppMenu])])[1].part, vec![PartSpec::AppMenu, PartSpec::ScreenShare]);
        assert_eq!(with_share_sign(std::slice::from_ref(&hiding))[0].part, vec![PartSpec::ScreenShare, status.clone()]);
        // placed by the preset itself: left as it is
        let own = [bar(vec![status, PartSpec::ScreenShare])];
        assert_eq!(with_share_sign(&own), own.to_vec());
        assert!(with_share_sign(&[]).is_empty());
        let shown = [bar(vec![PartSpec::Spacer { flex: true }])];
        assert!(share_sign_seen(&shown, false));
        assert!(!share_sign_seen(&shown, true), "a window fills the screen");
        assert!(!share_sign_seen(&[hiding], false));
        assert!(!share_sign_seen(&[], false));
    }

    #[test]
    fn the_recording_sign_stands_beside_the_sharing_one() {
        let status = PartSpec::QuickSettings { compact: false };
        let built = with_record_sign(&with_share_sign(&[bar(vec![PartSpec::AppMenu, status.clone()])]));
        assert_eq!(built[0].part, vec![PartSpec::AppMenu, PartSpec::ScreenShare, PartSpec::Recording, status]);
        assert_eq!(with_record_sign(&built), built, "once");
        assert!(record_sign_seen(&built, false) && !record_sign_seen(&built, true));
    }

    #[test]
    fn the_task_view_button_comes_after_the_start_button_once() {
        let start = PartSpec::LauncherButton { icon: None };
        let built = with_task_view(&[bar(vec![PartSpec::Separator, start.clone(), PartSpec::Separator]), bar(vec![start.clone()])]);
        assert_eq!(built[0].part, vec![PartSpec::Separator, start.clone(), PartSpec::TaskView, PartSpec::Separator]);
        assert_eq!(built[1].part, vec![start.clone()], "one is enough");
        // placed by the preset itself: left as it is
        let own = [bar(vec![start.clone(), PartSpec::TaskView])];
        assert_eq!(with_task_view(&own), own.to_vec());
        // no start button on the bar: none is added
        let plain = [bar(vec![PartSpec::Spacer { flex: true }])];
        assert_eq!(with_task_view(&plain), plain.to_vec());
    }

    #[test]
    fn a_switched_off_part_leaves_the_bar_and_no_other() {
        let start = PartSpec::LauncherButton { icon: None };
        let numbers = PartSpec::Workspaces { show_names: false };
        let own = [bar(vec![start.clone(), PartSpec::TaskView, numbers.clone()])];
        assert_eq!(without_hidden(&own, true, false)[0].part, vec![start.clone(), PartSpec::TaskView]);
        assert_eq!(without_hidden(&own, false, true)[0].part, vec![start, numbers]);
    }

    #[test]
    fn the_start_button_and_programs_go_to_the_middle() {
        let start = PartSpec::LauncherButton { icon: None };
        let tasks = PartSpec::Tasks { pinned: vec![], group: true, thumbnails: true };
        let (flex, status) = (PartSpec::Spacer { flex: true }, PartSpec::QuickSettings { compact: false });
        let built = centred(&[bar(vec![PartSpec::Separator, start.clone(), tasks.clone(), flex.clone(), status.clone()])]);
        assert_eq!(built[0].part, vec![PartSpec::Separator, flex.clone(), start, tasks, flex.clone(), status.clone()]);
        assert_eq!(centred(&built), built, "once or twice is the same");
        let plain = [bar(vec![flex, status])];
        assert_eq!(centred(&plain), plain.to_vec());
    }

    #[test]
    fn task_view_has_its_own_name() {
        assert_eq!(PartSpec::TaskView.kind(), "task-view");
        assert!(PART_NAMES.contains(&"task-view"));
    }
}
