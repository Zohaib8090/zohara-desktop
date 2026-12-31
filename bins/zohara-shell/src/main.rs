//! Zohara Desktop shell binary (S7+).
//!
//! Picks the real compositor adapter (`KWinAdapter`), loads the active preset
//! from `$XDG_CONFIG_HOME/zohara/desktop.toml`, syncs live windows into `Tasks`
//! parts, and reloads when presets are applied or undone (via `--ctl-fifo` or
//! external changes to `desktop.toml`).
//!
//! `--settings` opens the window that changes the desktop's sizes instead of the shell (with `--config-dir` and
//! `--event-log` as below). The shell starts it from the start menu ("Desktop sizes") or the control pipe.
//!
//! Flags:
//!   --test-mode              Fix clock to "12:00" and use deterministic app list.
//!   --event-log <path>       Append shell events (one per line).
//!   --taskbar <n>            Tells the running shell to start or show the nth program of the taskbar (1 to 9).
//!   --toggle <what>          Tells the running shell to open or close start-menu, quick-settings, accessibility (the
//!                            quick settings' accessibility page), notifications, clipboard, emoji, power-menu,
//!                            shortcuts or keyboard (the compositor's keys use it), then leaves. close-pickers closes the pickers
//!                            when the screen locks.
//!   --pick-colour            Asks the compositor to open the colour picker (Super+Shift+C does the same), then leaves.
//!   --wallpaper              Opens the window that chooses the wallpaper, and leaves when it is closed.
//!   --notice <caps|num> <on|off>
//!                            Names Caps Lock or Num Lock on the screen (the compositor uses it), then leaves.
//!   --ctl-fifo <path>        Named pipe accepting: apply <file>, undo, dump-geometry <file>, open, close, toggle,
//!                            notifications (open or close the list), notifications-clear, settings, quit.
//!   --apps-dir <path>        Override .desktop directory.
//!   --config-dir <path>      Override config directory (default: $XDG_CONFIG_HOME/zohara).

mod battery;
mod admin_agent;
mod sign_out;
mod settings_notice;
mod sizes_entry;
mod sound_player;
mod system;
mod tablet_css;

use std::cell::RefCell;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::{Duration, SystemTime};

use adapter_kwin::KWinAdapter;
use adapter_kwin::settings::PlasmaDesktopSettings;
use adapter_standard::StandardAdapter;
use gtk4::Application;
use gtk4::glib;
use gtk4::prelude::*;
use preset::store::PresetStore;
use shell_adapter::fakes::FakeAppsService;
use shell_adapter::{AdapterResult, AppsService, CompositorAdapter, DesktopSettings};
use shell_model::preset::{
    BarAlign, BarConfig, BarLength, BarScreen, BarVisibility, Edge, FontConfig, GlassConfig,
    LauncherConfig, LookConfig, PartSpec, Preset, PresetMeta, ThemeMode, TilingMode,
    WindowButtonsSide, WindowsConfig,
};
use shell_model::{DesktopValues, RestoreToken, WindowAction, WorkspaceAction};
use shell_parts::launcher_bus;
use shell_services::apps::DesktopAppsService;
use shell_services::start_pins::StartPins;
use shell_surface::{NotificationsUi, StartMenuOverlay, SurfaceEventCallback, SurfaceManager};

fn arg_val(args: &[String], flag: &str) -> Option<PathBuf> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| PathBuf::from(&w[1]))
}

fn default_config_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            home.join(".config")
        });
    base.join("zohara")
}

fn fallback_preset() -> Preset {
    Preset {
        schema: 1,
        meta: PresetMeta {
            id: "zohara-fallback".to_owned(),
            name: "Zohara Default".to_owned(),
            author: "Zohara".to_owned(),
            description: "Built-in fallback preset".to_owned(),
        },
        look: LookConfig {
            mode: ThemeMode::Dark,
            accent: "#3584e4".to_owned(),
            icons: "breeze-dark".to_owned(),
            motion: 1.0,
            wallpaper: None,
            font: FontConfig {
                family: "Sans".to_owned(),
                size: 11,
            },
            glass: GlassConfig {
                opacity: 0.85,
                blur: false,
                radius: 8,
            },
        },
        windows: WindowsConfig {
            buttons: WindowButtonsSide::Right,
            button_style: "fluent".to_owned(),
            corner_radius: 8,
            open_animation: "scale".to_owned(),
            minimize_animation: "glide".to_owned(),
            tiling: TilingMode::Off,
            gap: 4,
        },
        bar: vec![BarConfig {
            id: "main-bar".to_owned(),
            screen: BarScreen::Primary,
            edge: Edge::Bottom,
            size: 48,
            length: BarLength::Fill,
            align: BarAlign::Center,
            floating: false,
            margin: 0,
            visibility: BarVisibility::Always,
            part: vec![
                PartSpec::LauncherButton { icon: None },
                PartSpec::TaskView,
                PartSpec::Workspaces { show_names: false },
                PartSpec::Tasks {
                    pinned: vec![],
                    group: true,
                    thumbnails: true,
                },
                PartSpec::Spacer { flex: true },
                PartSpec::Tray { max_visible: None, hidden: Vec::new(), spacing: None, hover: false },
                PartSpec::QuickSettings { compact: false },
                PartSpec::Notifications { show_count: true },
                PartSpec::Drives,
                PartSpec::KeyboardLayout,
                PartSpec::Clock {
                    show_date: false,
                    use_24h: true,
                    zones: Vec::new(),
                },
            ],
            sizes: Default::default(),
        }],
        launcher: LauncherConfig {
            rank_by_use: true,
            emoji: true,
            web_search: "duckduckgo".into(),
            end_programs: true,
            links: Vec::new(),
            style: "grid".to_owned(),
            width: 520,
            recommended: true,
        },
        ui: Default::default(),
        gpu: Default::default(),
        sounds: Default::default(),
        taskbar: Default::default(),
        clock: Default::default(),
        osd: Default::default(),
        notifications: Default::default(),
    }
}

/// Translates `PresetStore`'s logical keys (`windows.buttons`, `look.accent`, `tiling.mode`)
/// into `PlasmaDesktopSettings`'s allow-listed keys without altering either crate's contract.
struct ShellDesktopSettings(PlasmaDesktopSettings);

impl DesktopSettings for ShellDesktopSettings {
    fn apply(&self, wanted: &DesktopValues) -> AdapterResult<RestoreToken> {
        let mut mapped = Vec::new();
        for (k, v) in &wanted.entries {
            match k.as_str() {
                "windows.buttons" => {
                    if v == "left" {
                        mapped.push(("windows.buttons_left".into(), "XIA".into()));
                        mapped.push(("windows.buttons_right".into(), "M".into()));
                    } else {
                        mapped.push(("windows.buttons_left".into(), "M".into()));
                        mapped.push(("windows.buttons_right".into(), "IAX".into()));
                    }
                }
                "look.accent" => mapped.push(("look.accent_color".into(), v.clone())),
                "tiling.mode" => mapped.push(("tiling.layout".into(), v.clone())),
                _ => mapped.push((k.clone(), v.clone())),
            }
        }
        self.0.apply(&DesktopValues { entries: mapped })
    }

    fn restore(&self, token: &RestoreToken) -> AdapterResult<()> {
        self.0.restore(token)
    }
}

/// The window list, and what applies desktop settings.
type Backend = (
    Rc<RefCell<Box<dyn CompositorAdapter>>>,
    Rc<dyn DesktopSettings>,
);

/// Where the compositor takes what it needs from the preset file, there is nothing for the shell to set.
struct NoDesktopSettings;

impl DesktopSettings for NoDesktopSettings {
    fn apply(&self, _wanted: &DesktopValues) -> AdapterResult<RestoreToken> {
        Ok(RestoreToken(String::new()))
    }

    fn restore(&self, _token: &RestoreToken) -> AdapterResult<()> {
        Ok(())
    }
}

fn file_mtime(path: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

/// The pinned programs of the preset's task list: the first list that has any.
fn pinned_of(preset: &Preset) -> Vec<String> {
    preset
        .bar
        .iter()
        .flat_map(|bar| bar.part.iter())
        .find_map(|part| match part {
            PartSpec::Tasks { pinned, .. } if !pinned.is_empty() => Some(pinned.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

/// Why the preset file is not used, in its reader's own words.
fn preset_trouble(e: &preset::store::StoreError) -> String {
    use preset::store::StoreError;
    match e {
        StoreError::Validation(why) | StoreError::Io(why) => why.clone(),
        other => other.to_string(),
    }
}

/// What stands in the file, or what the desktop does while there is none.
fn settings_text(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|_| preset::edit::to_text(&fallback_preset()))
}

fn check_settings(path: &std::path::Path) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    preset::parse(&text).map(|_| ()).map_err(|e| e.to_string())
}

/// Hands the parts what the person chose for them.
fn set_choices(p: &Preset) {
    shell_parts::choices::set(shell_parts::choices::Choices { taskbar: p.taskbar.clone(), clock: p.clock.clone(), osd: p.osd.clone() });
}

fn load_initial_preset(store: &PresetStore) -> Preset {
    match store.load_active() {
        Ok(Some(p)) => p,
        Ok(None) => fallback_preset(),
        Err(e) => {
            eprintln!("zohara-shell: invalid active preset, using fallback: {e}");
            fallback_preset()
        }
    }
}

fn main() {
    // the compositor's connection for window pictures comes in on standard input: kept before anything can start a program
    let args: Vec<String> = std::env::args().collect();
    shell_parts::guard::keep_picture_connection(&args);
    shell_parts::guard::keep_keys_connection(&args);
    let test_mode = args.iter().any(|a| a == "--test-mode");
    // the compositor starts the shell with its picture connection: only that shell is polkit's agent
    let agent_here = args.iter().any(|a| a == shell_parts::guard::PICTURES_ARG);
    let event_log = arg_val(&args, "--event-log");
    let ctl_fifo = arg_val(&args, "--ctl-fifo");
    let apps_dir = arg_val(&args, "--apps-dir");
    // a sound or screen-light key: do it and leave, without opening anything
    if let Some(at) = args.iter().position(|a| a == "--media") {
        let quiet = args.iter().any(|a| a == "--quiet");
        let done = args.get(at + 1).is_some_and(|what| system::media_key(what, quiet));
        std::process::exit(i32::from(!done));
    }
    // a key that names Caps Lock or Num Lock on the screen: `--notice caps on`
    if let Some(at) = args.iter().position(|a| a == "--notice") {
        let done = system::notice_key(&args[at + 1..]);
        std::process::exit(i32::from(!done));
    }
    // a key that starts or shows a program of the taskbar: `--taskbar 3` is the third (Super+Alt+3)
    if let Some(at) = args.iter().position(|a| a == "--taskbar") {
        let done = args
            .get(at + 1)
            .and_then(|n| n.parse::<u8>().ok())
            .filter(|n| (1..=9).contains(n))
            .is_some_and(system::taskbar_key);
        std::process::exit(i32::from(!done));
    }
    // the colour picker is the compositor's: it is asked for it, and tells the running shell what was picked
    if args.iter().any(|a| a == "--pick-colour") {
        std::process::exit(i32::from(!shell_services::control::pick_colour()));
    }
    // a key that opens or closes a part of the running shell: start-menu, quick-settings, notifications
    if let Some(at) = args.iter().position(|a| a == "--toggle") {
        let done = args.get(at + 1).is_some_and(|what| system::toggle_key(what));
        std::process::exit(i32::from(!done));
    }
    if args.iter().any(|a| a == "--run") {
        shell_surface::run::run_dialog();
        return;
    }
    if args.iter().any(|a| a == "--wallpaper") {
        shell_surface::wallpaper::choose();
        return;
    }
    let config_dir = arg_val(&args, "--config-dir").unwrap_or_else(default_config_dir);

    // for the Settings app: the bars and the look as they are now, or as the desktop comes when nothing was chosen
    if args.iter().any(|a| a == "--print-settings") {
        let path = PresetStore::new(&config_dir).active_path();
        print!("{}", settings_text(&path));
        return;
    }
    // for the Settings app: whether the shell would use this file; the reason goes to standard error
    if let Some(at) = args.iter().position(|a| a == "--check-settings") {
        let checked = args.get(at + 1).ok_or_else(|| "--check-settings needs a file".to_owned()).and_then(|file| check_settings(std::path::Path::new(file)));
        if let Err(why) = &checked {
            eprintln!("{why}");
        }
        std::process::exit(i32::from(checked.is_err()));
    }

    if args.iter().any(|a| a == "--settings") {
        let log: preset_ui::Log = Rc::new(move |ev: &str| {
            if let Some(path) = &event_log
                && let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path)
            {
                let _ = writeln!(f, "{ev}");
            }
        });
        let path = PresetStore::new(&config_dir).active_path();
        preset_ui::run(path, preset::edit::to_text(&fallback_preset()), log);
        return;
    }
    let open_sizes = sizes_entry::opener(&config_dir, event_log.as_deref());

    // under Plasma the window list and the desktop settings are KWin's; elsewhere the standard window list, and the
    // compositor reads the preset by itself
    let (adapter, desktop_settings): Backend = match KWinAdapter::connect() {
        Ok(a) => (
            Rc::new(RefCell::new(Box::new(a))),
            Rc::new(ShellDesktopSettings(PlasmaDesktopSettings::new())),
        ),
        Err(kwin) => match StandardAdapter::connect() {
            Ok(a) => (
                Rc::new(RefCell::new(Box::new(a))),
                Rc::new(NoDesktopSettings),
            ),
            Err(e) => {
                eprintln!("zohara-shell: no window list. KWin: {kwin}. Standard: {e}");
                std::process::exit(1);
            }
        },
    };
    let store = Rc::new(RefCell::new(PresetStore::new(&config_dir)));

    let initial_preset = load_initial_preset(&store.borrow());
    set_choices(&initial_preset);

    let app = Application::builder()
        .application_id("org.zohara.Shell")
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();

    // GTK has asked the portal for its settings by now, which it could not do afterwards
    app.connect_startup(|_| shell_parts::guard::close_to_others());
    app.connect_activate(move |app| {
        // the size of text for GTK programs follows the compositor (not in test mode: the session is not ours then)
        if !test_mode {
            shell_parts::text_size::watch();
        }
        let cb: Option<SurfaceEventCallback> = event_log.clone().map(|log_path| {
            Rc::new(move |ev: &str| {
                if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&log_path) {
                    let _ = writeln!(f, "{ev}");
                }
            }) as SurfaceEventCallback
        });

        let installed: Box<dyn AppsService> = match apps_dir.clone() {
            Some(dir) => Box::new(DesktopAppsService::with_dirs(vec![dir])),
            None if test_mode => Box::new(FakeAppsService::new(vec![])),
            // the programs of the whole system, not only the person's own
            None => Box::new(DesktopAppsService::system()),
        };
        // "Desktop sizes" stands in the start menu among the programs
        let apps_svc: Rc<dyn AppsService> =
            Rc::new(sizes_entry::WithSizes::new(installed, open_sizes.clone()));
        // the start menu's pins, kept apart from the menu, which is made again with each preset
        let start_pins = Rc::new(if test_mode { StartPins::in_memory() } else { StartPins::load() });

        // the graphics card each app prefers (programs started from the shell get the matching variables)
        apps_svc.set_gpu_preferences(initial_preset.gpu.apps.clone());

        let make_menu = {
            let app_m = app.clone();
            let apps_m = Rc::clone(&apps_svc);
            let pins_m = Rc::clone(&start_pins);
            // the power menu and "Settings" act, except under test where they are only logged
            let cb_m: Option<SurfaceEventCallback> = if test_mode {
                cb.clone()
            } else {
                let log = cb.clone();
                Some(Rc::new(move |ev: &str| {
                    system::menu_event(ev);
                    if let Some(log) = &log {
                        log(ev);
                    }
                }))
            };
            move |p: &Preset| -> Rc<StartMenuOverlay> {
                let (bar_edge, bar_thickness) = p
                    .bar
                    .first()
                    .map(|b| {
                        let gap = if b.floating { b.margin } else { 0 };
                        (b.edge, i32::from(b.size) + i32::from(gap))
                    })
                    .unwrap_or((Edge::Bottom, 48));
                StartMenuOverlay::new(
                    &app_m,
                    &p.launcher,
                    &p.look,
                    &p.ui.menu,
                    bar_edge,
                    bar_thickness,
                    Rc::clone(&apps_m),
                    Rc::clone(&pins_m),
                    cb_m.clone(),
                )
            }
        };

        let menu: Rc<RefCell<Rc<StartMenuOverlay>>> =
            Rc::new(RefCell::new(make_menu(&initial_preset)));

        let toggle_menu: Rc<dyn Fn()> = {
            let m = Rc::clone(&menu);
            Rc::new(move || m.borrow().toggle())
        };

        // the bar menu's entries act as the power menu's do (outside test mode they are only logged there)
        let bar_cb: Option<SurfaceEventCallback> = if test_mode {
            cb.clone()
        } else {
            let log = cb.clone();
            Some(Rc::new(move |ev: &str| {
                system::menu_event(ev);
                if let Some(log) = &log {
                    log(ev);
                }
            }))
        };
        let mgr = SurfaceManager::new_with_launcher(
            app.clone(),
            initial_preset.bar.clone(),
            initial_preset.look.clone(),
            bar_cb,
            Some(toggle_menu),
        );

        mgr.borrow_mut().set_apps(Rc::clone(&apps_svc));

        let wire_menu_bar_sync = {
            let mgr_sync = Rc::clone(&mgr);
            move |m: &StartMenuOverlay| {
                let mgr_r = Rc::clone(&mgr_sync);
                let mgr_h = Rc::clone(&mgr_sync);
                m.set_bar_coordination(
                    Some(Rc::new(move || mgr_r.borrow().reveal_all())),
                    Some(Rc::new(move || mgr_h.borrow().allow_hide_all())),
                );
            }
        };
        wire_menu_bar_sync(&menu.borrow());

        // notifications: ours to show, unless another program (Plasma) already answers for them
        let first_edge = |p: &Preset| p.bar.first().map_or(Edge::Bottom, |b| b.edge);
        let center = notifications::Center::new();
        let notices = NotificationsUi::new(
            app,
            Rc::clone(&center),
            &initial_preset.look,
            &initial_preset.ui.notifications,
            first_edge(&initial_preset),
            cb.clone(),
        );
        // a click on a card brings the window of its program forward; the shell's own cards have no program
        {
            let adapter_card = Rc::clone(&adapter);
            notices.set_on_program(Rc::new(move |entry: &str, app: &str| {
                let snapshot = adapter_card.borrow().snapshot();
                let listed: Vec<(shell_model::WindowId, &str)> = snapshot
                    .windows
                    .iter()
                    .map(|w| (w.id.clone(), w.app_id.as_ref().map_or("", |a| a.0.as_str())))
                    .collect();
                let Some(id) = notifications::window_for(entry, app, &listed) else {
                    return false;
                };
                let done = adapter_card.borrow().window(&id, WindowAction::Activate).is_ok();
                done
            }));
        }
        // a sound with each notification, unless the preset turns it off or do not disturb is on
        let sounds_on = Rc::new(std::cell::Cell::new(initial_preset.sounds.notifications));
        {
            let on = Rc::clone(&sounds_on);
            let pacer = RefCell::new(notifications::sound::Pacer::default());
            center.set_sound(Rc::new(move |cue| {
                // do not disturb is already looked at: critical ones and priority programs come through it
                if on.get()
                    && pacer.borrow_mut().allow(std::time::Instant::now())
                {
                    sound_player::play(cue);
                }
            }));
        }
        center.set_quiet_source(Rc::new(shell_services::system::quiet));
        center.set_presenting_source(Rc::new(shell_services::system::presenting));
        // the schedule of do not disturb, and whether a full-screen window or a shared screen turns it on
        let quiet_rules = Rc::new(std::cell::Cell::new((Default::default(), true, true)));
        let notice_settings = {
            let (center, ui) = (Rc::clone(&center), Rc::clone(&notices));
            let rules = Rc::clone(&quiet_rules);
            move |set: &shell_model::preset::NoticeConfig| {
                rules.set((set.schedule(), set.quiet_fullscreen, set.quiet_sharing));
                center.set_usual(Duration::from_secs(set.popup_seconds.into()));
                ui.set_hide_when_locked(set.hide_when_locked);
                ui.set_corner(set.corner);
                center.set_most(set.most.into());
            }
        };
        notice_settings(&initial_preset.notifications);
        center.serve_session();
        {
            let ui = Rc::clone(&notices);
            mgr.borrow_mut()
                .set_notifications(Rc::new(move || ui.toggle()), notices.count());
        }

        let quick = shell_surface::QuickSettings::new(
            app,
            &initial_preset.look,
            first_edge(&initial_preset),
            cb.clone(),
        );
        {
            let quick = Rc::clone(&quick);
            mgr.borrow_mut()
                .set_quick_settings(Rc::new(move || quick.toggle()));
        }

        // a click on the clock: the month and the focus timer
        let clock_card = shell_surface::ClockCard::new(
            app,
            &initial_preset.look,
            first_edge(&initial_preset),
            cb.clone(),
        );
        {
            let clock_card = Rc::clone(&clock_card);
            mgr.borrow_mut()
                .set_clock_card(Rc::new(move || clock_card.toggle()));
        }

        // the microphone, camera and screen signs when the bar's own may be covered
        let privacy_dot = shell_surface::PrivacyDot::new(app, &initial_preset.bar, cb.clone());
        // the same for the sign that the screen is shared, with its Stop
        let share_sign = shell_surface::ShareSign::new(app, &initial_preset.bar, cb.clone());

        // the card after a screenshot
        let shots = shell_surface::ShotCard::new(
            app,
            &initial_preset.look,
            first_edge(&initial_preset),
            Rc::clone(&center),
            cb.clone(),
        );

        {
            let shots = Rc::clone(&shots);
            quick.set_on_delay(Rc::new(move |seconds| shots.count(seconds)));
        }

        // Super+V: the clipboard history, which starts reading copies at once
        let clips = shell_surface::ClipboardPanel::new(
            app,
            &initial_preset.look,
            first_edge(&initial_preset),
            cb.clone(),
        );
        // the on-screen keyboard: Super+Ctrl+O, its quick settings tile, or a text field and a finger
        let keyboard = shell_surface::Keyboard::new(app);
        keyboard.apply(&initial_preset.look);
        // Super+period: the emoji picker; its notice of a copy is an OSD of its own
        let emoji = shell_surface::EmojiPanel::new(
            app,
            &initial_preset.look,
            shell_surface::Osd::new(app),
            cb.clone(),
        );

        // Super+X: the same events as the start menu's power entries, and only logged under test
        let power_cb: Option<SurfaceEventCallback> = if test_mode {
            cb.clone()
        } else {
            let log = cb.clone();
            Some(Rc::new(move |ev: &str| {
                system::menu_event(ev);
                if let Some(log) = &log {
                    log(ev);
                }
            }))
        };
        let power = shell_surface::PowerMenu::new(
            app,
            &initial_preset.look,
            first_edge(&initial_preset),
            power_cb,
        );

        // sign out, restart and shut down wait for the open programs to close, with a card that lists them
        let sign_card = shell_surface::SessionEndCard::new(
            app,
            &initial_preset.look,
            Rc::new(sign_out::go_back),
            Rc::new(sign_out::anyway),
        );
        {
            let adapter_list = Rc::clone(&adapter);
            let adapter_close = Rc::clone(&adapter);
            sign_out::install(
                Rc::new(move || adapter_list.borrow().snapshot().windows),
                Rc::new(move |wid: &shell_model::WindowId| {
                    let _ = adapter_close.borrow().window(wid, WindowAction::Close);
                }),
                Rc::clone(&sign_card),
            );
        }

        // Super+slash or Super+F1: the list of the shortcuts
        let shortcuts = shell_surface::ShortcutsPanel::new(app, &initial_preset.look, cb.clone());
        // a settings file with a mistake in it: the compositor's, and the shell's own
        if !test_mode {
            settings_notice::watch(settings_notice::Teller::new(Rc::clone(&center), cb.clone()));
        }
        let own_settings = settings_notice::Teller::new(Rc::clone(&center), cb.clone());
        own_settings.tell_own(
            &store.borrow().active_path(),
            store.borrow().load_active().as_ref().err().map(preset_trouble),
        );

        // polkit's password dialog: only for the shell the compositor started, never under test
        if agent_here && !test_mode {
            admin_agent::start(app);
        }

        // larger targets in tablet mode
        tablet_css::watch();

        if test_mode {
            mgr.borrow_mut().set_fixed_clock(Some("12:00".to_owned()));
        }

        // a program started from the shell shows its spinner, and a single-window program is brought forward
        {
            let adapter_list = Rc::clone(&adapter);
            let adapter_show = Rc::clone(&adapter);
            shell_parts::launch::install(
                Rc::new(move || {
                    let windows = adapter_list.borrow().snapshot().windows;
                    windows
                }),
                Rc::new(move |wid: &shell_model::WindowId| {
                    let _ = adapter_show.borrow().window(wid, WindowAction::Activate);
                }),
            );
        }

        {
            let adapter_click = Rc::clone(&adapter);
            mgr.borrow_mut()
                .set_on_window_click(Some(Rc::new(move |wid| {
                    let _ = adapter_click.borrow().window(&wid, WindowAction::Activate);
                })));
        }

        {
            let adapter_place = Rc::clone(&adapter);
            mgr.borrow_mut()
                .set_on_window_button(Some(Rc::new(move |wid, rect| {
                    let _ = adapter_place
                        .borrow()
                        .window(&wid, WindowAction::MinimizeTarget(Some(rect)));
                })));
        }

        // a click on the button of the window in use
        {
            let adapter_minimise = Rc::clone(&adapter);
            mgr.borrow_mut().set_on_window_minimise(Rc::new(move |wid| {
                let _ = adapter_minimise.borrow().window(&wid, WindowAction::Minimize(true));
            }));
        }

        // when the preset file was last seen changed
        let active_path = store.borrow().active_path();
        let last_mtime = Rc::new(RefCell::new(file_mtime(&active_path)));

        // Pin and Unpin in a task button's menu write the preset's `pinned` lists, and nothing else in the file
        {
            let (mgr_pin, apps_pin) = (Rc::downgrade(&mgr), Rc::clone(&apps_svc));
            let (path, seen, log) = (active_path.clone(), Rc::clone(&last_mtime), cb.clone());
            mgr.borrow_mut().set_on_pin(Rc::new(move |app: &str, pinned: bool| {
                let entries = apps_pin.list_apps();
                let key = |name: &str| shell_parts::icons::program_key(&entries, name);
                let known = file_mtime(&path) == *seen.borrow();
                let mut file = preset::edit::SizesFile::new(&path, preset::edit::to_text(&fallback_preset()));
                match file.change(|text| preset::edit::pin(text, app, pinned, &|a, b| key(a) == key(b))) {
                    Ok(changed) => {
                        // the bars show it at once; a change of someone else's is still read by the watch below
                        if changed && known {
                            *seen.borrow_mut() = file_mtime(&path);
                        }
                        if let Some(mgr) = mgr_pin.upgrade() {
                            mgr.borrow().pin_changed(app, pinned);
                        }
                        if let Some(log) = &log {
                            log(&format!("taskbar:{}:{app}", if pinned { "pinned" } else { "unpinned" }));
                        }
                    }
                    Err(e) => eprintln!("zohara-shell: {app} not {}: {e}", if pinned { "pinned" } else { "unpinned" }),
                }
            }));
        }

        // the pictures for the cards of the task buttons; without them the cards are not made
        let pictures = shell_parts::thumbs_bus::ThumbBus::start();
        mgr.borrow_mut().set_thumbs(pictures.clone());
        // the picker for screen sharing, when the compositor asks for it
        let share = shell_surface::SharePicker::new(app, &initial_preset.look, pictures, cb.clone());

        {
            let adapter_close = Rc::clone(&adapter);
            mgr.borrow_mut()
                .set_on_window_close(Some(Rc::new(move |wid| {
                    let _ = adapter_close.borrow().window(&wid, WindowAction::Close);
                })));
        }

        {
            let adapter_click = Rc::clone(&adapter);
            mgr.borrow_mut().set_on_desktop_click(Rc::new(move |id| {
                let _ = adapter_click
                    .borrow()
                    .workspace(WorkspaceAction::Activate(id));
            }));
            mgr.borrow()
                .set_desktops(adapter.borrow().snapshot().workspaces);
        }

        // Seed initial window list from KWinAdapter.
        {
            let wins = adapter.borrow().snapshot().windows;
            mgr.borrow().set_windows(wins);
        }

        if let Some(ref emit) = cb {
            emit("ready");
        }

        // Poll KWinAdapter snapshot/events -> update live window list in SurfaceManager.
        {
            let ad_poll = Rc::clone(&adapter);
            let rx_events = ad_poll.borrow().subscribe();
            let mgr_poll = Rc::clone(&mgr);
            type WinSig = Vec<(String, String, bool, bool)>;
            let last_sig: Rc<RefCell<WinSig>> = Rc::new(RefCell::new(Vec::new()));
            let quiet_rules = Rc::clone(&quiet_rules);
            let privacy_dot = Rc::clone(&privacy_dot);
            let share_sign = Rc::clone(&share_sign);
            let notices_poll = Rc::clone(&notices);
            let presented = std::cell::Cell::new(false);
            glib::timeout_add_local(Duration::from_millis(100), move || {
                while rx_events.try_recv().is_ok() {}
                let now = ad_poll.borrow().snapshot();
                mgr_poll.borrow().set_desktops(now.workspaces);
                let wins = now.windows;
                // full screen on the screen in use: the window that is in use fills its screen
                let fullscreen = wins.iter().any(|w| w.active && w.fullscreen && !w.minimized);
                // any full-screen window, in use or not, may cover a bar and its signs
                privacy_dot.set_fullscreen(wins.iter().any(|w| w.fullscreen && !w.minimized));
                share_sign.set_fullscreen(wins.iter().any(|w| w.fullscreen && !w.minimized));
                let (schedule, quiet_fullscreen, quiet_sharing): (shell_model::quiet::Schedule, bool, bool) = quiet_rules.get();
                // others watch the screen: nothing pops up for them to read
                let presenting = quiet_sharing && shell_services::control::sharing().shows_the_desktop();
                let minute = glib::DateTime::now_local()
                    .map_or(0, |t| (t.hour() * 60 + t.minute()).unsigned_abs() as u16);
                shell_services::system::set_quiet_automatic(shell_model::quiet::automatic(
                    schedule, minute, fullscreen, quiet_fullscreen,
                ) || presenting);
                shell_services::system::set_presenting(presenting);
                if presented.replace(presenting) != presenting {
                    notices_poll.quiet_changed();
                }
                // which window is in use is part of it: the bar's long pill follows the focus
                let sig: WinSig = wins
                    .iter()
                    .map(|w| (w.id.0.clone(), w.title.clone(), w.active, w.minimized))
                    .collect();
                if *last_sig.borrow() != sig {
                    *last_sig.borrow_mut() = sig;
                    mgr_poll.borrow().set_windows(wins);
                }
                glib::ControlFlow::Continue
            });
        }

        // a larger text makes the bars thicker, so that it has room (the compositor says the size)
        if !test_mode {
            let mgr_text = Rc::clone(&mgr);
            glib::timeout_add_local(Duration::from_secs(1), move || {
                let factor = shell_services::control::text_size().map_or(1.0, |t| t.factor);
                mgr_text.borrow_mut().set_text_factor(factor);
                glib::ControlFlow::Continue
            });
        }

        // Launcher badges and the windows that asked for attention: the bar is told when either changes.
        {
            use shell_model::marks::TaskMarks;
            use shell_services::control::{attention, attention_file, elsewhere, elsewhere_file};
            let marks = Rc::new(RefCell::new(TaskMarks::default()));
            let tell = {
                let (mgr_m, marks) = (Rc::clone(&mgr), Rc::clone(&marks));
                Rc::new(move || mgr_m.borrow().set_task_marks(marks.borrow().clone()))
            };
            let listed = {
                let (marks, tell) = (Rc::clone(&marks), Rc::clone(&tell));
                move || {
                    let now = attention();
                    if marks.borrow().attention != now {
                        marks.borrow_mut().attention = now;
                        tell();
                    }
                }
            };
            listed();
            let monitor = attention_file().and_then(|path| launcher_bus::watch_file(&path, listed));
            let away = {
                let (marks, tell) = (Rc::clone(&marks), Rc::clone(&tell));
                move || {
                    let now = elsewhere();
                    if marks.borrow().elsewhere != now {
                        marks.borrow_mut().elsewhere = now;
                        tell();
                    }
                }
            };
            away();
            let other_desktops = elsewhere_file().and_then(|path| launcher_bus::watch_file(&path, away));
            launcher_bus::watch(move |badges| {
                // the watch of the file lives as long as this does
                let _ = (&monitor, &other_desktops);
                if marks.borrow().badges != badges {
                    marks.borrow_mut().badges = badges;
                    tell();
                }
            });
        }

        let apply_ui_preset = {
            let mgr_u = Rc::clone(&mgr);
            let menu_u = Rc::clone(&menu);
            let apps_u = Rc::clone(&apps_svc);
            let notices_u = Rc::clone(&notices);
            let quick_u = Rc::clone(&quick);
            let clips_u = Rc::clone(&clips);
            let emoji_u = Rc::clone(&emoji);
            let keyboard_u = Rc::clone(&keyboard);
            let clock_u = Rc::clone(&clock_card);
            let privacy_u = Rc::clone(&privacy_dot);
            let sign_share_u = Rc::clone(&share_sign);
            let power_u = Rc::clone(&power);
            let shots_u = Rc::clone(&shots);
            let shortcuts_u = Rc::clone(&shortcuts);
            let share_u = Rc::clone(&share);
            let sounds_u = Rc::clone(&sounds_on);
            let sign_u = Rc::clone(&sign_card);
            let notice_settings = notice_settings.clone();
            move |p: &Preset| {
                set_choices(p);
                notice_settings(&p.notifications);
                notices_u.apply(&p.look, &p.ui.notifications, first_edge(p));
                quick_u.apply(&p.look, first_edge(p));
                power_u.apply(&p.look, first_edge(p));
                shots_u.apply(&p.look, first_edge(p));
                share_u.apply(&p.look);
                clips_u.apply(&p.look, first_edge(p));
                emoji_u.apply(&p.look);
                keyboard_u.apply(&p.look);
                clock_u.apply(&p.look, first_edge(p));
                sign_u.apply(&p.look);
                privacy_u.set_bars(&p.bar);
                shortcuts_u.apply(&p.look);
                sign_share_u.set_bars(&p.bar);
                apps_u.set_gpu_preferences(p.gpu.apps.clone());
                sounds_u.set(p.sounds.notifications);
                mgr_u.borrow_mut().update(p.bar.clone(), p.look.clone());
                let next_menu = make_menu(p);
                wire_menu_bar_sync(&next_menu);
                let old_menu = std::mem::replace(&mut *menu_u.borrow_mut(), next_menu);
                old_menu.destroy();
                keyboard_u.stand_on_the_bars();
            }
        };

        // Watch desktop.toml mtime for external apply/undo reloads.
        {
            let store_watch = Rc::clone(&store);
            let apply_watch = apply_ui_preset.clone();
            let cb_watch = cb.clone();
            let active_path_w = active_path.clone();
            let last_mtime_w = Rc::clone(&last_mtime);
            glib::timeout_add_local(Duration::from_millis(400), move || {
                let cur_mtime = file_mtime(&active_path_w);
                if cur_mtime != *last_mtime_w.borrow() {
                    *last_mtime_w.borrow_mut() = cur_mtime;
                    let loaded = store_watch.borrow().load_active();
                    own_settings.tell_own(&active_path_w, loaded.as_ref().err().map(preset_trouble));
                    match loaded {
                        Ok(Some(p)) => {
                            let id = p.meta.id.clone();
                            apply_watch(&p);
                            if let Some(ref emit) = cb_watch {
                                emit(&format!("preset:reloaded:{id}"));
                            }
                        }
                        Ok(None) => {}
                        // the sizes in use stay, and the person is told what is wrong
                        Err(e) => eprintln!("zohara-shell: preset not used: {e}"),
                    }
                }
                glib::ControlFlow::Continue
            });
        }

        if !test_mode {
            // for the power menu's Hibernate and firmware entries
            shell_services::logind::ask_in_background();
            system::watch_battery();
        }
        battery::start();

        // the sound and screen-light keys tell this shell what to show
        if let Some(socket) = system::listen() {
            let osd = shell_surface::Osd::new(app);
            let log = cb.clone();
            let menu_keys = Rc::clone(&menu);
            let quick_keys = Rc::clone(&quick);
            let clips_keys = Rc::clone(&clips);
            let emoji_keys = Rc::clone(&emoji);
            let power_keys = Rc::clone(&power);
            let keyboard_keys = Rc::clone(&keyboard);
            let notices_keys = Rc::clone(&notices);
            let bar_keys = Rc::clone(&mgr);
            let shots_keys = Rc::clone(&shots);
            let shortcuts_keys = Rc::clone(&shortcuts);
            let share_keys = Rc::clone(&share);
            // whose word a screenshot's report is
            let compositor = shell_parts::guard::compositor_pid();
            let pick_adapter = Rc::clone(&adapter);
            let pick_apps = Rc::clone(&apps_svc);
            let pick_store = Rc::clone(&store);
            let pick_log = log.clone();
            let pick_taskbar = move |n: usize| {
                use shell_model::taskbar::{Program, nth, program_order};
                use shell_parts::icons::program_key;
                let entries = pick_apps.list_apps();
                let pinned: Vec<String> = pick_store
                    .borrow()
                    .load_active()
                    .ok()
                    .flatten()
                    .map(|p| pinned_of(&p))
                    .unwrap_or_default()
                    .iter()
                    .map(|a| program_key(&entries, a))
                    .collect();
                let windows = pick_adapter.borrow().snapshot().windows;
                let keys: Vec<String> = windows
                    .iter()
                    .map(|w| program_key(&entries, w.app_id.as_ref().map_or("", |a| a.0.as_str())))
                    .collect();
                let running: Vec<&str> = keys.iter().map(String::as_str).collect();
                let order = program_order(&pinned, &running);
                let kind = match nth(&order, n).cloned() {
                    Some(Program::Show(app)) => {
                        if let Some((window, _)) = windows.iter().zip(&keys).find(|(_, key)| **key == app) {
                            let _ = pick_adapter.borrow().window(&window.id, WindowAction::Activate);
                        }
                        "show"
                    }
                    Some(Program::Launch(app)) => {
                        if let Err(err) = shell_parts::launch::start(
                            &*pick_apps,
                            &shell_model::AppId::from(app.as_str()),
                            false,
                        ) {
                            eprintln!("zohara-shell: taskbar: {err}");
                        }
                        "launch"
                    }
                    None => "none",
                };
                if let Some(log) = &pick_log {
                    log(&format!("taskbar:{n}:{kind}"));
                }
            };
            glib::timeout_add_local(Duration::from_millis(30), move || {
                // room for a screenshot's path as well as the numbers
                let mut buffer = [0u8; 8192];
                let mut latest = None;
                while let Some((n, sender)) = shell_parts::guard::receive(&socket, &mut buffer) {
                    let Ok(line) = std::str::from_utf8(&buffer[..n]) else { continue };
                    // what became of a screenshot: from the compositor alone, any program can write to this socket
                    if let Some(report) = shell_model::screenshot::Report::from_line(line) {
                        if sender.is_some() && sender == compositor {
                            shots_keys.tell(report);
                        } else if let Some(log) = &log {
                            log("shot:refused");
                        }
                        continue;
                    }
                    // a screen recording finished, or did not start: from the compositor alone too
                    if let Some(report) = shell_model::record::Report::from_line(line) {
                        if sender.is_some() && sender == compositor {
                            shots_keys.tell_recorded(report);
                        } else if let Some(log) = &log {
                            log("recorded:refused");
                        }
                        continue;
                    }
                    // a colour picked on the screen: from the compositor alone too, as it goes on the clipboard
                    if let Some((colour, form)) = shell_model::colour_pick::from_line(line) {
                        if sender.is_none() || sender != compositor || shell_services::control::locked() {
                            if let Some(log) = &log {
                                log("colour:refused");
                            }
                            continue;
                        }
                        let text = colour.text(form);
                        let notice = shell_model::colour_pick::notice(form, colour);
                        let (osd, log) = (Rc::clone(&osd), log.clone());
                        glib::spawn_future_local(async move {
                            let done = gtk4::gio::spawn_blocking(move || shell_services::shot::copy_text(&text)).await.unwrap_or(false);
                            let notice = if done { notice } else { "The colour could not be put on the clipboard.".to_owned() };
                            osd.show_text("color-select-symbolic", &notice);
                            if let Some(log) = &log {
                                log(&format!("colour:{notice}"));
                            }
                        });
                        continue;
                    }
                    // which screen or window to share: from the compositor alone, as above
                    if let Some(asked) = shell_model::share::Asked::from_line(line) {
                        if sender.is_none() || sender != compositor {
                            if let Some(log) = &log {
                                log("share:refused");
                            }
                            continue;
                        }
                        // a menu that is open would hold the keyboard
                        menu_keys.borrow().close();
                        quick_keys.close();
                        notices_keys.set_open(false);
                        clips_keys.close();
                        emoji_keys.close();
                        power_keys.close();
                        shots_keys.close();
                        bar_keys.borrow().close_keys();
                        share_keys.tell(asked);
                        continue;
                    }
                    // a program of the taskbar, by its place (Super+Alt+N)
                    if let Some(n) = shell_model::taskbar::parse_line(line) {
                        pick_taskbar(n);
                        continue;
                    }
                    // Caps Lock and Num Lock named on the screen
                    if let Some(notice) = system::Notice::from_line(line) {
                        let notice = if shell_services::control::locked() { notice.when_locked() } else { notice };
                        match notice {
                            system::Notice::Held(held) if held == [None; 4] => osd.hide_held(),
                            system::Notice::Held(held) => {
                                osd.show_held(notice.icon(), &notice.text(), system::any_locked(held))
                            }
                            // the battery card stays up (no timer) until the compositor takes it away
                            system::Notice::Critical(None) => osd.hide_battery(),
                            system::Notice::Critical(Some(_)) => osd.show_battery(notice.icon(), &notice.text()),
                            system::Notice::Charger { quiet: true, .. } => {}
                            _ => osd.show_text(notice.icon(), &notice.text()),
                        }
                        battery::act(&notice);
                        if let Some(log) = &log {
                            log(&notice.to_line());
                        }
                        continue;
                    }
                    // the start menu, quick settings and the notification list, as the keys ask
                    if let Some(toggle) = system::Toggle::from_line(line) {
                        // one card at a time: opening one closes the others. The keyboard is for typing into what is
                        // open, so it closes nothing
                        let typing = toggle == system::Toggle::Keyboard;
                        if toggle != system::Toggle::StartMenu && !typing {
                            menu_keys.borrow().close();
                        }
                        // the accessibility page is part of quick settings: it opens or closes the panel itself
                        if !matches!(toggle, system::Toggle::QuickSettings | system::Toggle::Accessibility) && !typing {
                            quick_keys.close();
                        }
                        if toggle != system::Toggle::Notifications && !typing {
                            notices_keys.set_open(false);
                        }
                        if toggle != system::Toggle::Clipboard && !typing {
                            clips_keys.close();
                        }
                        if toggle != system::Toggle::Emoji && !typing {
                            emoji_keys.close();
                        }
                        let asks = matches!(toggle, system::Toggle::AskRestart | system::Toggle::AskShutdown | system::Toggle::AskLogout);
                        if toggle != system::Toggle::PowerMenu && !asks && !typing {
                            power_keys.close();
                        }
                        if toggle != system::Toggle::Shortcuts && !typing {
                            shortcuts_keys.close();
                        }
                        // the screenshot card gives way, to the lock too; its entry stays in the list
                        if !typing {
                            shots_keys.close();
                        }
                        if toggle == system::Toggle::ClosePickers {
                            shots_keys.stop_count();
                        }
                        // anything else that opens takes the keyboard from the bar first
                        if !matches!(toggle, system::Toggle::TaskbarKeys | system::Toggle::TrayKeys) && !typing {
                            bar_keys.borrow().close_keys();
                        }
                        match toggle {
                            system::Toggle::StartMenu => menu_keys.borrow().toggle(),
                            system::Toggle::QuickSettings => quick_keys.toggle(),
                            system::Toggle::Accessibility => quick_keys.toggle_accessibility(),
                            system::Toggle::Notifications => notices_keys.toggle(),
                            system::Toggle::Clipboard => clips_keys.toggle(),
                            system::Toggle::Emoji => emoji_keys.toggle(),
                            // the lock has started: the keyboard goes with the pickers
                            system::Toggle::ClosePickers => keyboard_keys.hide(),
                            system::Toggle::PowerMenu => power_keys.toggle(),
                            system::Toggle::AskRestart => power_keys.confirm("restart"),
                            system::Toggle::AskShutdown => power_keys.confirm("shutdown"),
                            system::Toggle::AskLogout => power_keys.confirm("logout"),
                            system::Toggle::Keyboard => keyboard_keys.toggle(),
                            system::Toggle::TaskbarKeys => bar_keys.borrow().focus_keys(shell_surface::BarGroup::Tasks),
                            system::Toggle::TrayKeys => bar_keys.borrow().focus_keys(shell_surface::BarGroup::Status),
                            system::Toggle::Shortcuts => shortcuts_keys.toggle(),
                        }
                        continue;
                    }
                    latest = system::Level::from_line(line).or(latest);
                }
                if let Some(level) = latest {
                    if level.kind == system::Kind::Desktop {
                        osd.show_text(level.icon(), &format!("Desktop {}", level.percent));
                    } else {
                        let more = level.kind == system::Kind::Volume && (level.percent > 100 || shell_services::system::volume_boost());
                        let most = if more { shell_services::system::BOOSTED } else { 100 };
                        osd.show_with_output(level.icon(), level.percent, most, level.output.as_deref());
                    }
                    if let Some(log) = &log {
                        log(&level.to_line());
                    }
                }
                glib::ControlFlow::Continue
            });
        }

        // Optional control FIFO for tests and automation.
        if let Some(ref fifo_path) = ctl_fifo {
            let (tx, rx) = mpsc::channel::<String>();
            let path = fifo_path.clone();
            std::thread::spawn(move || {
                while let Ok(file) = File::open(&path) {
                    for line in BufReader::new(file).lines().map_while(Result::ok) {
                        if tx.send(line).is_err() {
                            return;
                        }
                    }
                }
            });

            let app_ctl = app.clone();
            let mgr_ctl = Rc::clone(&mgr);
            let menu_ctl = Rc::clone(&menu);
            let notices_ctl = Rc::clone(&notices);
            let quick_ctl = Rc::clone(&quick);
            let center_ctl = Rc::clone(&center);
            let store_ctl = Rc::clone(&store);
            let settings_ctl = Rc::clone(&desktop_settings);
            let cb_ctl = cb.clone();
            let open_sizes_ctl = open_sizes.clone();
            let default_look = initial_preset.look.clone();
            glib::timeout_add_local(Duration::from_millis(50), move || {
                while let Ok(cmd) = rx.try_recv() {
                    let cmd = cmd.trim();
                    if let Some(preset_file) = cmd.strip_prefix("apply ") {
                        let path = preset_file.trim();
                        match std::fs::read_to_string(path)
                            .map_err(|e| e.to_string())
                            .and_then(|s| preset::parse(&s).map_err(|e| e.0))
                        {
                            Ok(next_preset) => {
                                let id = next_preset.meta.id.clone();
                                let res = store_ctl.borrow_mut().apply(
                                    &next_preset,
                                    settings_ctl.as_ref(),
                                    |p| {
                                        apply_ui_preset(p);
                                        Ok(())
                                    },
                                );
                                match res {
                                    Ok(()) => {
                                        *last_mtime.borrow_mut() = file_mtime(&active_path);
                                        if let Some(ref emit) = cb_ctl {
                                            emit(&format!("preset:applied:{id}"));
                                        }
                                    }
                                    Err(e) => eprintln!("zohara-shell: apply error: {e}"),
                                }
                            }
                            Err(e) => eprintln!("zohara-shell: preset read/parse error: {e}"),
                        }
                    } else if cmd == "undo" {
                        let res = store_ctl.borrow_mut().undo(settings_ctl.as_ref(), |prev| {
                            match prev {
                                Some(p) => apply_ui_preset(p),
                                None => {
                                    mgr_ctl
                                        .borrow_mut()
                                        .update(Vec::new(), default_look.clone());
                                }
                            }
                            Ok(())
                        });
                        match res {
                            Ok(restored) => {
                                *last_mtime.borrow_mut() = file_mtime(&active_path);
                                let id = restored
                                    .map(|p| p.meta.id)
                                    .unwrap_or_else(|| "none".to_owned());
                                if let Some(ref emit) = cb_ctl {
                                    emit(&format!("preset:undone:{id}"));
                                }
                            }
                            Err(e) => eprintln!("zohara-shell: undo error: {e}"),
                        }
                    } else if let Some(dump_path) = cmd.strip_prefix("dump-geometry ") {
                        let p = PathBuf::from(dump_path.trim());
                        if let Err(e) = mgr_ctl.borrow().dump_geometry(&p) {
                            eprintln!("zohara-shell: dump-geometry error: {e}");
                        }
                    } else if cmd == "open" {
                        menu_ctl.borrow().open();
                    } else if cmd == "all-apps" {
                        menu_ctl.borrow().handle().open_all_apps();
                    } else if cmd == "close" {
                        menu_ctl.borrow().close();
                    } else if cmd == "toggle" {
                        menu_ctl.borrow().toggle();
                    } else if cmd == "quick-settings" {
                        quick_ctl.toggle();
                    } else if cmd == "notifications" {
                        notices_ctl.toggle();
                    } else if cmd == "notifications-clear" {
                        center_ctl.clear();
                    } else if cmd == "settings" {
                        open_sizes_ctl();
                    } else if cmd == "quit" {
                        app_ctl.quit();
                    }
                }
                glib::ControlFlow::Continue
            });
        }
    });

    // discovery and the Bluetooth agent stop with the shell
    app.connect_shutdown(|_| {
        shell_parts::bluez_bus::Bluez::shut_down();
        admin_agent::shut_down();
    });
    app.run_with_args::<String>(&[]);
}

#[cfg(test)]
mod tests {
    use super::{check_settings, settings_text};

    #[test]
    fn fallback_preset_validates() {
        let p = super::fallback_preset();
        assert!(preset::validate(&p).is_ok());
    }

    #[test]
    fn the_settings_app_gets_a_whole_file_and_an_answer_about_a_changed_one() {
        let dir = std::env::temp_dir().join(format!("zohara-print-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("desktop.toml");
        // nothing chosen yet: the desktop's own, which it would take back
        let own = settings_text(&file);
        std::fs::write(&file, &own).unwrap();
        assert_eq!(check_settings(&file), Ok(()));
        assert_eq!(settings_text(&file), own);
        std::fs::write(&file, own.replace("size = 48", "size = 4800")).unwrap();
        assert!(check_settings(&file).unwrap_err().contains("out of range"));
        assert!(check_settings(&dir.join("none.toml")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn typo_in_desktop_toml_falls_back_to_default_preset() {
        let dir = std::env::temp_dir().join(format!("zohara-shell-typo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("desktop.toml"), "schema = 1\n[meta]\nid = [\n").unwrap();

        let store = preset::store::PresetStore::new(&dir);
        let loaded = super::load_initial_preset(&store);
        assert_eq!(loaded.meta.id, "zohara-fallback");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
