//! Surface runner binary (S2+): loads a preset TOML and spawns all bar surfaces
//! and the Start menu overlay.
//!
//! CLI flags:
//!   --event-log <path>       Append surface/menu events (one per line).
//!   --parts-dump <path>      Write the initial part-type list (one per line) on startup.
//!   --reload-preset <path>   Preset TOML to load on SIGUSR1.
//!   --reload-dump <path>     Write the reloaded part-type list (one per line) after SIGUSR1.
//!   --apps-dir <path>        Directory of .desktop files for the Start menu (default: XDG_DATA_HOME/applications).
//!   --ctl-fifo <path>        Named pipe / file accepting control commands:
//!                            open, close, toggle, search <q>, pin <id>, folder <cat>, launch <id>, power <act>.
//!
//! # Safety
//! The SIGUSR1 handler uses a `static AtomicBool` flag (see docs/UNSAFE.md).

use std::cell::RefCell;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

use gtk4::Application;
use gtk4::glib;
use gtk4::prelude::*;
use shell_adapter::AppsService;
use shell_model::preset::Edge;
use shell_services::apps::DesktopAppsService;
use shell_surface::{StartMenuOverlay, SurfaceManager};

static RELOAD_REQUESTED: AtomicBool = AtomicBool::new(false);

// SAFETY: We set only an AtomicBool inside the signal handler, which is
// async-signal-safe. The static is never freed. See docs/UNSAFE.md.
#[allow(unsafe_code)]
extern "C" fn sigusr1_handler(_: libc::c_int) {
    RELOAD_REQUESTED.store(true, Ordering::Relaxed);
}

fn arg_val(args: &[String], flag: &str) -> Option<PathBuf> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| PathBuf::from(&w[1]))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    let Some(preset_path) = args.get(1).cloned() else {
        eprintln!(
            "Usage: zohara-surface-runner <preset.toml> \
             [--event-log <path>] [--parts-dump <path>] \
             [--reload-preset <path>] [--reload-dump <path>] \
             [--apps-dir <path>] [--ctl-fifo <path>]"
        );
        std::process::exit(2);
    };

    let event_log = arg_val(&args, "--event-log");
    let parts_dump = arg_val(&args, "--parts-dump");
    let reload_preset = arg_val(&args, "--reload-preset");
    let reload_dump = arg_val(&args, "--reload-dump");
    let apps_dir = arg_val(&args, "--apps-dir");
    let ctl_fifo = arg_val(&args, "--ctl-fifo");

    // SAFETY: Called once at process startup before any threads exist.
    #[allow(unsafe_code)]
    unsafe {
        libc::signal(
            libc::SIGUSR1,
            sigusr1_handler as *const () as libc::sighandler_t,
        );
    }

    let preset_src = std::fs::read_to_string(&preset_path).unwrap_or_else(|e| {
        eprintln!("Failed to read preset {preset_path}: {e}");
        std::process::exit(1);
    });
    let parsed = preset::parse(&preset_src).unwrap_or_else(|e| {
        eprintln!("Invalid preset {preset_path}: {e}");
        std::process::exit(1);
    });

    let app = Application::builder()
        .application_id("org.zohara.surface.runner")
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();

    app.connect_activate(move |app| {
        let cb: Option<shell_surface::SurfaceEventCallback> = event_log.clone().map(|log_path| {
            Rc::new(move |ev: &str| {
                if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&log_path) {
                    let _ = writeln!(f, "{ev}");
                }
            }) as shell_surface::SurfaceEventCallback
        });

        let resolved_apps_dir = apps_dir.clone().unwrap_or_else(|| {
            let base = std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    let home = std::env::var_os("HOME")
                        .map(PathBuf::from)
                        .unwrap_or_else(|| PathBuf::from("."));
                    home.join(".local/share")
                });
            base.join("applications")
        });

        let apps_svc: Rc<dyn AppsService> =
            Rc::new(DesktopAppsService::with_dirs(vec![resolved_apps_dir]));

        // the menu belongs to a preset: it is made again when another preset is loaded
        let mgr_slot: Rc<RefCell<Option<Rc<RefCell<SurfaceManager>>>>> =
            Rc::new(RefCell::new(None));
        let make_menu = {
            let app = app.clone();
            let apps = Rc::clone(&apps_svc);
            let cb = cb.clone();
            let mgr_slot = Rc::clone(&mgr_slot);
            let pins = Rc::new(shell_services::start_pins::StartPins::in_memory());
            move |p: &preset::Preset| -> Rc<StartMenuOverlay> {
                let (bar_edge, bar_thickness) = p
                    .bar
                    .first()
                    .map(|b| {
                        let gap = if b.floating { b.margin } else { 0 };
                        (b.edge, i32::from(b.size) + i32::from(gap))
                    })
                    .unwrap_or((Edge::Bottom, 48));
                let menu = StartMenuOverlay::new(
                    &app,
                    &p.launcher,
                    &p.look,
                    &p.ui.menu,
                    bar_edge,
                    bar_thickness,
                    Rc::clone(&apps),
                    Rc::clone(&pins),
                    cb.clone(),
                );
                // S5 bar-menu coordination: reveal bar before menu opens; hide bar after menu closes.
                let (shown, hidden) = (Rc::clone(&mgr_slot), Rc::clone(&mgr_slot));
                menu.set_bar_coordination(
                    Some(Rc::new(move || {
                        if let Some(m) = shown.borrow().as_ref() {
                            m.borrow().reveal_all();
                        }
                    })),
                    Some(Rc::new(move || {
                        if let Some(m) = hidden.borrow().as_ref() {
                            m.borrow().allow_hide_all();
                        }
                    })),
                );
                menu
            }
        };
        let menu: Rc<RefCell<Rc<StartMenuOverlay>>> = Rc::new(RefCell::new(make_menu(&parsed)));

        let toggle_menu: Rc<dyn Fn()> = {
            let m = Rc::clone(&menu);
            Rc::new(move || m.borrow().toggle())
        };

        let mgr = SurfaceManager::new_with_launcher(
            app.clone(),
            parsed.bar.clone(),
            parsed.look.clone(),
            cb.clone(),
            Some(toggle_menu),
        );
        mgr.borrow_mut().set_apps(Rc::clone(&apps_svc));
        *mgr_slot.borrow_mut() = Some(Rc::clone(&mgr));

        if let Some(ref dump_path) = parts_dump {
            write_parts_dump(&mgr.borrow().part_names(), dump_path);
        }

        if let Some(ref emit) = cb {
            emit("ready");
        }

        // Control FIFO reader thread (if --ctl-fifo given).
        // Re-opens the FIFO on EOF so successive single-write opens each work.
        if let Some(ref fifo_path) = ctl_fifo {
            let (tx, rx) = mpsc::channel::<String>();
            let path = fifo_path.clone();
            std::thread::spawn(move || {
                while let Ok(file) = File::open(&path) {
                    for line in BufReader::new(file).lines().map_while(Result::ok) {
                        if tx.send(line).is_err() {
                            return; // main loop dropped: exit
                        }
                    }
                    // EOF: writer disconnected; loop back and wait for next writer
                }
            });

            let menu_slot = Rc::clone(&menu);
            let mgr_ctl = Rc::clone(&mgr);
            glib::timeout_add_local(std::time::Duration::from_millis(50), move || {
                while let Ok(cmd) = rx.try_recv() {
                    let cmd = cmd.trim();
                    let menu_ctl = Rc::clone(&menu_slot.borrow());
                    if cmd == "open" {
                        menu_ctl.open();
                    } else if cmd == "close" {
                        menu_ctl.close();
                    } else if cmd == "toggle" {
                        menu_ctl.toggle();
                    } else if let Some(q) = cmd.strip_prefix("search ") {
                        menu_ctl.handle().set_search(q);
                    } else if cmd == "search" {
                        menu_ctl.handle().set_search("");
                    } else if let Some(id) = cmd.strip_prefix("pin ") {
                        menu_ctl.handle().pin_app(id.trim());
                    } else if cmd == "all-apps" {
                        menu_ctl.handle().open_all_apps();
                    } else if let Some(cat) = cmd.strip_prefix("folder ") {
                        menu_ctl.handle().open_folder(cat.trim());
                    } else if let Some(id) = cmd.strip_prefix("launch ") {
                        menu_ctl.handle().launch_app(id.trim());
                    } else if let Some(act) = cmd.strip_prefix("power ") {
                        menu_ctl.handle().trigger_power(act.trim());
                    } else if cmd == "island-popup" {
                        mgr_ctl
                            .borrow()
                            .set_part_popup_visible("zohara-island", true);
                    } else if cmd == "island-popup-close" {
                        mgr_ctl
                            .borrow()
                            .set_part_popup_visible("zohara-island", false);
                    } else if cmd == "dock-popup" {
                        mgr_ctl.borrow().set_part_popup_visible("zohara-dock", true);
                    } else if cmd == "dock-popup-close" {
                        mgr_ctl
                            .borrow()
                            .set_part_popup_visible("zohara-dock", false);
                    }
                }
                glib::ControlFlow::Continue
            });
        }

        // Poll RELOAD_REQUESTED flag every 100 ms via a glib timer.
        // Keep mgr alive by moving into an Rc<RefCell<Option<...>>> held by the closure.
        let mgr_hold: Rc<RefCell<Option<_>>> = Rc::new(RefCell::new(Some(Rc::clone(&mgr))));
        let reload_preset_path = reload_preset.clone();
        let reload_dump_path = reload_dump.clone();
        let menu_reload = Rc::clone(&menu);
        glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
            if !RELOAD_REQUESTED.swap(false, Ordering::Relaxed) {
                return glib::ControlFlow::Continue;
            }

            let mgr_rc = match mgr_hold.borrow().as_ref() {
                Some(m) => Rc::clone(m),
                None => return glib::ControlFlow::Break,
            };

            if let Some(ref path) = reload_preset_path {
                let src = match std::fs::read_to_string(path) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("zohara-surface-runner: reload preset read error: {e}");
                        return glib::ControlFlow::Continue;
                    }
                };
                let new_preset = match preset::parse(&src) {
                    Ok(p) => p,
                    Err(e) => {
                        eprintln!("zohara-surface-runner: reload preset parse error: {e}");
                        return glib::ControlFlow::Continue;
                    }
                };
                mgr_rc
                    .borrow_mut()
                    .update(new_preset.bar.clone(), new_preset.look.clone());
                // the borrow ends before the old menu goes: closing it calls back into the bars
                let old = std::mem::replace(&mut *menu_reload.borrow_mut(), make_menu(&new_preset));
                old.close();
                old.destroy();

                if let Some(ref dump_path) = reload_dump_path {
                    write_parts_dump(&mgr_rc.borrow().part_names(), dump_path);
                }
            }

            glib::ControlFlow::Continue
        });
    });

    app.run_with_args::<String>(&[]);
}

fn write_parts_dump(names: &[String], path: &PathBuf) {
    match OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(path)
    {
        Ok(mut f) => {
            for name in names {
                let _ = writeln!(f, "{name}");
            }
        }
        Err(e) => eprintln!("zohara-surface-runner: parts-dump write error: {e}"),
    }
}
