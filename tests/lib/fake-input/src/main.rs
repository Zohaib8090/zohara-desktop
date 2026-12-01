use std::env;
use wayland_client::{Connection, Dispatch, QueueHandle, protocol::wl_registry};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;

struct State {
    fake_input: Option<OrgKdeKwinFakeInput>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
            && interface == "org_kde_kwin_fake_input"
        {
            let fi = registry.bind::<OrgKdeKwinFakeInput, _, _>(name, version.min(4), qh, ());
            state.fake_input = Some(fi);
        }
    }
}

impl Dispatch<OrgKdeKwinFakeInput, ()> for State {
    fn event(
        _: &mut Self,
        _: &OrgKdeKwinFakeInput,
        _: <OrgKdeKwinFakeInput as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: fake-input click <x> <y> | key <evdev_keycode>");
        std::process::exit(2);
    }

    let conn = Connection::connect_to_env().expect("connect to WAYLAND_DISPLAY");
    let display = conn.display();
    let mut event_queue = conn.new_event_queue();
    let qh = event_queue.handle();

    let mut state = State { fake_input: None };
    let _registry = display.get_registry(&qh, ());
    event_queue.roundtrip(&mut state).expect("roundtrip");

    let fi = state
        .fake_input
        .clone()
        .expect("org_kde_kwin_fake_input not advertised (is KWIN_WAYLAND_NO_PERMISSION_CHECKS=1 set?)");

    fi.authenticate("zohara-test".into(), "F4 private test host".into());

    match args[1].as_str() {
        "click" => {
            let x: f64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0.0);
            let y: f64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(0.0);
            fi.pointer_motion_absolute(x, y);
            event_queue.roundtrip(&mut state).expect("motion roundtrip");
            std::thread::sleep(std::time::Duration::from_millis(30));
            fi.button(0x110, 1); // BTN_LEFT pressed
            event_queue.roundtrip(&mut state).expect("press roundtrip");
            std::thread::sleep(std::time::Duration::from_millis(30));
            fi.button(0x110, 0); // BTN_LEFT released
        }
        "move" => {
            let x: f64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0.0);
            let y: f64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(0.0);
            fi.pointer_motion_absolute(x, y);
            event_queue.roundtrip(&mut state).expect("motion roundtrip");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        "key" => {
            let code: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
            fi.keyboard_key(code, 1);
            fi.keyboard_key(code, 0);
        }
        other => {
            eprintln!("Unknown command: {other}");
            std::process::exit(2);
        }
    }

    event_queue.roundtrip(&mut state).expect("flush roundtrip");
}
