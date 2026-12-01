// Parts adapted from Smithay's anvil example (https://github.com/Smithay/smithay, rev 840be4e6, anvil/src/udev.rs).
// MIT licence, (c) 2017 Victor Berger and Victoria Brekenfeld. See THIRD-PARTY-LICENSES.md.
//! The compositor on the real screen: a session from the system (logind or seatd), the graphics card through DRM/KMS,
//! and the keyboard, mouse and touch screen through libinput. Start it from a text console, not from inside another desktop.
//!
//! Only the main graphics card is used for now (on a laptop with two cards, the one the screen is wired to).

use std::{collections::{HashMap, HashSet}, path::Path, time::Duration};

use smithay::{
    backend::{
        allocator::{
            Fourcc,
            dmabuf::Dmabuf,
            format::FormatSet,
            gbm::{GbmAllocator, GbmBufferFlags, GbmDevice},
        },
        drm::{
            DrmDevice, DrmDeviceFd, DrmEvent, DrmNode, NodeType,
            compositor::FrameFlags,
            exporter::gbm::GbmFramebufferExporter,
            output::{DrmOutput, DrmOutputManager, DrmOutputRenderElements},
        },
        egl::EGLDevice,
        input::InputEvent,
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::{
            Bind, ExportMem, ImportDma, Offscreen,
            damage::OutputDamageTracker,
            gles::GlesRenderbuffer,
            gles::GlesRenderer,
            multigpu::{GpuManager, MultiRenderer, gbm::GbmGlesBackend},
        },
        session::{Event as SessionEvent, Session, libseat::LibSeatSession},
        udev::{UdevBackend, UdevEvent, primary_gpu},
    },
    output::{Mode as WlMode, Output, PhysicalProperties, Subpixel},
    reexports::{
        calloop::{
            EventLoop, LoopHandle,
            timer::{TimeoutAction, Timer},
        },
        drm::control::{ModeTypeFlags, connector, crtc},
        input::Libinput,
        rustix::fs::OFlags,
        wayland_server::{DisplayHandle, backend::GlobalId},
    },
    utils::{Buffer as BufferCoords, DeviceFd, Physical, Rectangle, Size, Transform},
    wayland::{dmabuf::DmabufFeedbackBuilder, image_copy_capture::CaptureFailureReason},
};
use smithay_drm_extras::drm_scanner::{DrmScanEvent, DrmScanner};
use zohara_shm_write::write_picture;

use crate::{
    config::Config,
    render::{self, Elements},
    state::State,
};

type Api = GbmGlesBackend<GlesRenderer, DrmDeviceFd>;
type Allocator = GbmAllocator<DrmDeviceFd>;
type Exporter = GbmFramebufferExporter<DrmDeviceFd>;
type Manager = DrmOutputManager<Allocator, Exporter, (), DrmDeviceFd>;
type Screen = DrmOutput<Allocator, Exporter, (), DrmDeviceFd>;
type Rend<'a> = MultiRenderer<'a, 'a, Api, Api>;

struct Device {
    manager: Manager,
    scanner: DrmScanner,
    render_node: DrmNode,
    screens: HashMap<crtc::Handle, (Output, Screen)>,
    /// What announces each screen to programs.
    announced: HashMap<crtc::Handle, GlobalId>,
    /// Screens whose picture on its way was made while locked.
    sent_locked: HashSet<crtc::Handle>,
}

pub struct DrmBackend {
    session: LibSeatSession,
    gpus: GpuManager<Api>,
    primary: DrmNode,
    devices: HashMap<DrmNode, Device>,
    libinput: Libinput,
    /// The main card, waiting to be set up as soon as this session is the one in front.
    waiting: Option<std::path::PathBuf>,
    /// True while another console is in front: nothing can be drawn then, and coming back draws everything again.
    paused: bool,
    /// Whether the input devices have been taken up yet.
    input_started: bool,
    /// The input devices, to set them up again when the settings change.
    devices_in: Vec<smithay::reexports::input::Device>,
}

/// Colour formats to try, best first.
const COLOR_FORMATS: &[Fourcc] = &[Fourcc::Abgr2101010, Fourcc::Argb2101010, Fourcc::Abgr8888, Fourcc::Argb8888];

pub fn init(event_loop: &mut EventLoop<'static, State>, state: &mut State) -> Result<(), Box<dyn std::error::Error>> {
    // a session from the system: this is what lets a normal user use the screen and the input devices
    let (session, notifier) = LibSeatSession::new().map_err(|e| format!("no session for the screen (start this from a text console, not from inside another desktop): {e}"))?;
    let seat = session.seat();

    let primary_path = primary_gpu(&seat)?.ok_or("no graphics card found")?;
    let primary = DrmNode::from_path(&primary_path)?;
    let gpus = GpuManager::new(GbmGlesBackend::<GlesRenderer, DrmDeviceFd>::default())?;

    // keyboard, mouse and touch: the devices can only be opened while this session is in front, so they are taken up then
    let libinput = Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(session.clone().into());

    state.drm = Some(DrmBackend { session: session.clone(), gpus, primary, devices: HashMap::new(), libinput: libinput.clone(), waiting: None, paused: false, input_started: false, devices_in: Vec::new() });

    // switching to another text console (Ctrl+Alt+F1...F12)
    let mut vt_session = session.clone();
    state.change_vt = Some(Box::new(move |n| {
        if let Err(e) = vt_session.change_vt(n) {
            eprintln!("zohara-session: could not switch to console {n}: {e}");
        }
    }));

    // our session is paused when the person switches away, and resumed when they come back
    event_loop.handle().insert_source(notifier, move |event, &mut (), state| {
        let Some(b) = state.drm.as_mut() else { return };
        match event {
            SessionEvent::PauseSession => {
                state.capture.give_up(None);
                b.paused = true;
                b.libinput.suspend();
                for d in b.devices.values_mut() {
                    d.manager.pause();
                    d.sent_locked.clear();
                }
                // another console is in front: nothing of ours is seen, so a waiting lock is in effect
                state.lock_screens_dark();
            }
            SessionEvent::ActivateSession => {
                b.paused = false;
                if b.libinput.resume().is_err() {
                    eprintln!("zohara-session: could not use the input devices again");
                }
                // started while another console was in front: the card and the input devices can only be used now
                if let Some(path) = b.waiting.take() {
                    start_input(state);
                    start_card(state, &path);
                    return;
                }
                for d in b.devices.values_mut() {
                    let _ = d.manager.lock().activate(false);
                }
                let wanted: Vec<(DrmNode, crtc::Handle)> = b.devices.iter().flat_map(|(n, d)| d.screens.keys().map(move |c| (*n, *c))).collect();
                for (node, crtc) in wanted {
                    state.handle.insert_idle(move |s| render_screen(s, node, crtc));
                }
            }
        }
    })?;

    // the card: now, or when this session comes to the front
    let udev = UdevBackend::new(&seat)?;
    if session.is_active() {
        start_input(state);
        start_card(state, &primary_path);
    } else {
        eprintln!("zohara-session: waiting for this console to be in front");
        state.drm.as_mut().unwrap().waiting = Some(primary_path.clone());
    }
    event_loop.handle().insert_source(udev, |event, _, state| match event {
        UdevEvent::Changed { device_id } => {
            if let Ok(node) = DrmNode::from_dev_id(device_id) {
                device_changed(state, node);
            }
        }
        // the main card is never added or removed while we run
        UdevEvent::Added { .. } | UdevEvent::Removed { .. } => {}
    })?;
    Ok(())
}

/// Takes up the keyboard, mouse and touch devices of this seat.
fn start_input(state: &mut State) {
    let Some(b) = state.drm.as_mut() else { return };
    if b.input_started {
        return;
    }
    b.input_started = true;
    let seat = b.session.seat();
    let mut libinput = b.libinput.clone();
    if libinput.udev_assign_seat(&seat).is_err() {
        eprintln!("zohara-session: could not use the input devices of seat {seat}");
        return;
    }
    let read = state.handle.insert_source(LibinputInputBackend::new(libinput), |event, _, state| {
        match &event {
            InputEvent::DeviceAdded { device } => state.add_device(device.clone()),
            InputEvent::DeviceRemoved { device } => {
                if let Some(b) = state.drm.as_mut() {
                    b.devices_in.retain(|d| d != device);
                }
            }
            _ => {}
        }
        state.process_input_event(event);
    });
    if let Err(e) = read {
        eprintln!("zohara-session: could not read the input devices: {e}");
    }
}

/// Sets up the main graphics card and its screens.
fn start_card(state: &mut State, path: &Path) {
    let Some(node) = state.drm.as_ref().map(|b| b.primary) else { return };
    if let Err(e) = device_added(state, node, path) {
        // without the card there is nothing to see: end, so that the login can offer something else
        eprintln!("zohara-session: could not use {}: {e}", path.display());
        state.failed = true;
        state.loop_signal.stop();
        return;
    }
    // the card opened but no screen could be started: the same
    if state.space.outputs().next().is_none() {
        eprintln!("zohara-session: no screen could be started");
        state.failed = true;
        state.loop_signal.stop();
    }
}

fn device_added(state: &mut State, node: DrmNode, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let b = state.drm.as_mut().unwrap();
    let fd = b.session.open(path, OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK).map_err(|e| format!("{e:?}"))?;
    let fd = DrmDeviceFd::new(DeviceFd::from(fd));
    let (drm, notifier) = DrmDevice::new(fd.clone(), true)?;
    let gbm = GbmDevice::new(fd)?;

    state.handle.insert_source(notifier, move |event, _meta, state| match event {
        DrmEvent::VBlank(crtc) => frame_shown(state, node, crtc),
        DrmEvent::Error(e) => eprintln!("zohara-session: graphics card error: {e}"),
    })?;

    // a card with no separate render node (a virtual machine) renders through its card node
    let render_node = node.node_with_type(NodeType::Render).and_then(Result::ok).unwrap_or(node);
    b.gpus.as_mut().add_node(render_node, gbm.clone())?;
    let renderer = b.gpus.single_renderer(&render_node)?;
    let software = EGLDevice::device_for_display(renderer.as_ref().egl_context().display()).map(|d| d.is_software()).unwrap_or(false);
    let render_formats: FormatSet = renderer.as_ref().egl_context().dmabuf_render_formats().iter().copied().collect();
    let picture_formats = renderer.dmabuf_formats();
    drop(renderer);
    eprintln!("zohara-session: graphics card {} ({})", path.display(), if software { "software drawing" } else { "hardware drawing" });
    // programs that draw with the graphics card hand over their pictures without copying them
    if !software && !state.protocols.offers_gpu_buffers() {
        match DmabufFeedbackBuilder::new(render_node.dev_id(), picture_formats).build() {
            Ok(feedback) => state.protocols.offer_gpu_buffers(&state.display_handle, &feedback),
            Err(e) => eprintln!("zohara-session: programs will draw through shared memory: {e}"),
        }
    }

    let allocator = GbmAllocator::new(gbm.clone(), GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT);
    let exporter = GbmFramebufferExporter::new(gbm.clone(), render_node.into());
    let manager = DrmOutputManager::new(drm, allocator, exporter, Some(gbm), COLOR_FORMATS.iter().copied(), render_formats);
    b.devices.insert(node, Device { manager, scanner: DrmScanner::new(), render_node, screens: HashMap::new(), announced: HashMap::new(), sent_locked: HashSet::new() });
    device_changed(state, node);
    Ok(())
}

impl State {
    /// Whether the graphics card can show a picture a program made on it.
    pub fn import_gpu_buffer(&mut self, buffer: &Dmabuf) -> bool {
        let Some(b) = self.drm.as_mut() else { return false };
        let Some(render_node) = b.devices.get(&b.primary).map(|d| d.render_node) else { return false };
        b.gpus.single_renderer(&render_node).is_ok_and(|mut r| r.import_dmabuf(buffer, None).is_ok())
    }
}

impl State {
    /// Switches the screens off (nobody is there).
    pub fn screens_off(&mut self) {
        self.capture.give_up(None);
        self.lock_screens_dark();
        let Some(b) = self.drm.as_mut().filter(|b| !b.paused) else { return };
        for d in b.devices.values_mut() {
            d.sent_locked.clear();
            for (_, screen) in d.screens.values_mut() {
                if let Err(e) = screen.with_compositor(|c| c.clear()) {
                    eprintln!("zohara-session: could not switch a screen off: {e}");
                }
            }
        }
    }

    pub fn screens_on(&mut self) {
        let Some(b) = self.drm.as_mut().filter(|b| !b.paused) else { return };
        let mut wanted = Vec::new();
        for (node, d) in b.devices.iter_mut() {
            for (crtc, (_, screen)) in d.screens.iter_mut() {
                // everything is drawn again: what was on the screen is gone
                screen.with_compositor(|c| c.reset_buffers());
                wanted.push((*node, *crtc));
            }
        }
        for (node, crtc) in wanted {
            self.handle.insert_idle(move |s| render_screen(s, node, crtc));
        }
    }

    /// Whether this screen is being drawn now.
    pub fn screen_is_drawn(&self, output: &Output) -> bool {
        !self.idle.screens_off
            && self.drm.as_ref().is_some_and(|b| !b.paused && b.devices.values().any(|d| d.screens.values().any(|(o, _)| o == output)))
    }

    fn add_device(&mut self, mut device: smithay::reexports::input::Device) {
        set_up_device(&mut device, &self.config);
        if let Some(b) = self.drm.as_mut() {
            b.devices_in.push(device);
        }
    }

    /// Mouse and touchpad settings, again.
    pub fn configure_devices(&mut self) {
        let Some(b) = self.drm.as_mut() else { return };
        for device in &mut b.devices_in {
            set_up_device(device, &self.config);
        }
    }
}

/// What a device cannot do is left alone.
fn set_up_device(device: &mut smithay::reexports::input::Device, config: &Config) {
    let touchpad = device.config_tap_finger_count() > 0;
    let wanted = if touchpad { &config.touchpad } else { &config.mouse };
    if touchpad {
        let _ = device.config_tap_set_enabled(wanted.tap);
    }
    if device.config_scroll_has_natural_scroll() {
        let _ = device.config_scroll_set_natural_scroll_enabled(wanted.natural_scroll);
    }
    if device.config_accel_is_available() {
        let _ = device.config_accel_set_speed(wanted.speed);
    }
}

/// Looks at which screens are connected, and sets up the new ones.
fn device_changed(state: &mut State, node: DrmNode) {
    let events: Vec<DrmScanEvent> = {
        let Some(d) = state.drm.as_mut().and_then(|b| b.devices.get_mut(&node)) else { return };
        match d.scanner.scan_connectors(d.manager.device()) {
            Ok(result) => result.iter().collect(),
            Err(e) => {
                eprintln!("zohara-session: could not look for screens: {e}");
                return;
            }
        }
    };
    for event in events {
        match event {
            DrmScanEvent::Connected { connector, crtc: Some(crtc) } => connector_connected(state, node, connector, crtc),
            DrmScanEvent::Disconnected { crtc: Some(crtc), .. } => screen_removed(state, node, crtc),
            _ => {}
        }
    }
}

fn connector_connected(state: &mut State, node: DrmNode, connector: connector::Info, crtc: crtc::Handle) {
    let scale = state.scale();
    let State { drm, space, display_handle, .. } = state;
    let Some(b) = drm.as_mut() else { return };
    let Some(d) = b.devices.get_mut(&node) else { return };
    let Some(&drm_mode) = connector
        .modes()
        .iter()
        .find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED))
        .or_else(|| connector.modes().first())
    else {
        return;
    };
    let wl_mode = WlMode::from(drm_mode);
    let (width_mm, height_mm) = connector.size().unwrap_or((0, 0));
    let name = format!("{}-{}", connector.interface().as_str(), connector.interface_id());
    let output = Output::new(
        name.clone(),
        PhysicalProperties { size: (width_mm as i32, height_mm as i32).into(), subpixel: Subpixel::Unknown, make: "Unknown".into(), model: "Unknown".into(), serial_number: "Unknown".into() },
    );
    let global = output.create_global::<State>(display_handle);

    // new screens go to the right of the ones already there
    let x: i32 = space.outputs().filter_map(|o| space.output_geometry(o)).map(|g| g.loc.x + g.size.w).max().unwrap_or(0);
    output.set_preferred(wl_mode);
    output.change_current_state(Some(wl_mode), Some(Transform::Normal), Some(crate::settings::output_scale(scale)), Some((x, 0).into()));
    space.map_output(&output, (x, 0));
    smithay::desktop::layer_map_for_output(&output).arrange();

    let mut renderer = match b.gpus.single_renderer(&d.render_node) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("zohara-session: no renderer for {name}: {e}");
            return;
        }
    };
    let screen = d.manager.lock().initialize_output::<_, Elements<Rend<'_>>>(
        crtc,
        drm_mode,
        &[connector.handle()],
        &output,
        None,
        &mut renderer,
        &DrmOutputRenderElements::default(),
    );
    match screen {
        Ok(screen) => {
            eprintln!("zohara-session: screen {name} {}x{}", wl_mode.size.w, wl_mode.size.h);
            d.screens.insert(crtc, (output, screen));
            d.announced.insert(crtc, global);
        }
        Err(e) => {
            eprintln!("zohara-session: could not start screen {name}: {e}");
            space.unmap_output(&output);
            withdraw(&state.handle, display_handle, global);
            return;
        }
    }
    drop(renderer);

    // the pointer starts in the middle of the first screen
    if d.screens.len() == 1 {
        let g = state.bounds();
        let middle = (g.loc.x as f64 + g.size.w as f64 / 2.0, g.loc.y as f64 + g.size.h as f64 / 2.0).into();
        state.pointer_to(middle, smithay::backend::input::InputTime::now());
    }
    state.handle.insert_idle(move |s| render_screen(s, node, crtc));
}

fn screen_removed(state: &mut State, node: DrmNode, crtc: crtc::Handle) {
    let Some(d) = state.drm.as_mut().and_then(|b| b.devices.get_mut(&node)) else { return };
    d.sent_locked.remove(&crtc);
    if let Some(global) = d.announced.remove(&crtc) {
        withdraw(&state.handle, &state.display_handle, global);
    }
    if let Some((output, _screen)) = d.screens.remove(&crtc) {
        state.space.unmap_output(&output);
        state.capture.give_up(Some(&output));
        // a lock waiting for this screen's picture must not wait for ever
        state.lock_shown_on(&output);
        eprintln!("zohara-session: screen {} removed", output.name());
    }
}

/// Tells programs a screen is gone. It is taken away for good a little later, so that a program already on its way to
/// using it is not disconnected for that.
fn withdraw(handle: &LoopHandle<'static, State>, display: &DisplayHandle, global: GlobalId) {
    display.disable_global::<State>(global.clone());
    let _ = handle.insert_source(Timer::from_duration(Duration::from_secs(10)), move |_, _, state| {
        state.display_handle.remove_global::<State>(global.clone());
        TimeoutAction::Drop
    });
}

/// Draws one picture on one screen and sends it off.
fn render_screen(state: &mut State, node: DrmNode, crtc: crtc::Handle) {
    // the screen data is taken out of the state while drawing, because drawing reads the rest of the state
    let Some(mut b) = state.drm.take() else { return };
    if b.paused || state.idle.screens_off {
        state.drm = Some(b);
        return;
    }
    take_pictures(&mut b, state, node, crtc);
    let outcome = draw(&mut b, &*state, node, crtc);
    state.drm = Some(b);
    match outcome {
        Some(Ok(true)) | None => {}
        // nothing changed on this screen: no screen event will come, so programs waiting to be told that they may draw
        // are told now (one may need that before it can change anything), and we look again shortly
        Some(Ok(false)) => {
            if let Some(output) = output_of(state, node, crtc) {
                state.send_frames(&output);
            }
            retry_later(state, node, crtc);
        }
        Some(Err(e)) => {
            eprintln!("zohara-session: {e}");
            retry_later(state, node, crtc);
        }
    }
}

/// Takes the screenshots asked for of this screen.
fn take_pictures(b: &mut DrmBackend, state: &mut State, node: DrmNode, crtc: crtc::Handle) {
    let Some(d) = b.devices.get_mut(&node) else { return };
    let Some((output, _)) = d.screens.get(&crtc) else { return };
    let output = output.clone();
    let wanted = state.capture.take_for(&output);
    if wanted.is_empty() {
        return;
    }
    let mut renderer = match b.gpus.single_renderer(&d.render_node) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("zohara-session: could not take a screenshot: {e}");
            wanted.into_iter().for_each(|w| w.frame.fail(CaptureFailureReason::Unknown));
            return;
        }
    };
    // one drawing serves every request that wants the same thing
    let mut drawn: [Option<Result<(Vec<u8>, Size<i32, Physical>), String>>; 2] = [None, None];
    for want in wanted {
        let gles: &mut GlesRenderer = renderer.as_mut();
        let made = drawn[usize::from(want.with_pointer)].get_or_insert_with(|| picture(gles, state, &output, want.with_pointer));
        match made {
            Ok((pixels, size)) => {
                if write_picture(&want.frame.buffer(), size.w as usize, size.h as usize, pixels) {
                    want.frame.success(Transform::Normal, None, state.start_time.elapsed());
                } else {
                    want.frame.fail(CaptureFailureReason::BufferConstraints);
                }
            }
            Err(e) => {
                eprintln!("zohara-session: could not take a screenshot: {e}");
                want.frame.fail(CaptureFailureReason::Unknown);
            }
        }
    }
}

/// The screen's picture drawn into memory, top row first: its pixels and size.
fn picture(renderer: &mut GlesRenderer, state: &State, output: &Output, with_pointer: bool) -> Result<(Vec<u8>, Size<i32, Physical>), String> {
    let size = output.current_mode().ok_or("the screen has no mode")?.size;
    let area: Size<i32, BufferCoords> = (size.w, size.h).into();
    let elements = render::elements(renderer, state, output, with_pointer);
    let mut target: GlesRenderbuffer = renderer.create_buffer(Fourcc::Argb8888, area).map_err(|e| e.to_string())?;
    let mut frame = renderer.bind(&mut target).map_err(|e| e.to_string())?;
    OutputDamageTracker::new(size, output.current_scale().fractional_scale(), Transform::Normal)
        .render_output(renderer, &mut frame, 0, &elements, render::background(state))
        .map_err(|e| format!("{e:?}"))?;
    let copy = renderer.copy_framebuffer(&frame, Rectangle::from_size(area), Fourcc::Argb8888).map_err(|e| e.to_string())?;
    // drawn with no transform, the first row in memory is the top of the screen (checked against the real screen)
    let pixels = renderer.map_texture(&copy).map_err(|e| e.to_string())?.to_vec();
    Ok((pixels, size))
}

/// `Some(Ok(true))`: a picture was sent and the screen will answer. `None`: this screen is gone.
fn draw(b: &mut DrmBackend, state: &State, node: DrmNode, crtc: crtc::Handle) -> Option<Result<bool, String>> {
    let d = b.devices.get_mut(&node)?;
    let mut renderer = match b.gpus.single_renderer(&d.render_node) {
        Ok(r) => r,
        Err(e) => return Some(Err(format!("no renderer: {e}"))),
    };
    let (output, screen) = d.screens.get_mut(&crtc)?;
    let elements = render::elements(&mut renderer, state, output, true);
    let result = match screen.render_frame(&mut renderer, &elements, render::background(state), FrameFlags::DEFAULT) {
        Ok(r) => r,
        Err(e) => return Some(Err(format!("drawing failed: {e}"))),
    };
    drop(renderer);
    if result.is_empty {
        // nothing changed since the last picture: if that one was already made while locked, the screen shows it
        return Some(Ok(false));
    }
    let queued = screen.queue_frame(()).map(|()| true).map_err(|e| format!("could not show the picture: {e}"));
    if queued.is_ok() && state.lock.locked {
        d.sent_locked.insert(crtc);
    }
    Some(queued)
}

fn output_of(state: &State, node: DrmNode, crtc: crtc::Handle) -> Option<Output> {
    state.drm.as_ref()?.devices.get(&node)?.screens.get(&crtc).map(|(output, _)| output.clone())
}

fn retry_later(state: &mut State, node: DrmNode, crtc: crtc::Handle) {
    let _ = state.handle.insert_source(Timer::from_duration(Duration::from_millis(16)), move |_, _, s| {
        render_screen(s, node, crtc);
        TimeoutAction::Drop
    });
}

/// The screen has shown the last picture: programs may draw the next one, and so may we.
fn frame_shown(state: &mut State, node: DrmNode, crtc: crtc::Handle) {
    let (output, locked_picture) = {
        let Some(d) = state.drm.as_mut().and_then(|b| b.devices.get_mut(&node)) else { return };
        let Some((output, screen)) = d.screens.get_mut(&crtc) else { return };
        // must be called once for every picture sent, or the screen runs out of buffers
        if let Err(e) = screen.frame_submitted() {
            eprintln!("zohara-session: screen error: {e}");
        }
        (output.clone(), d.sent_locked.remove(&crtc))
    };
    if locked_picture {
        state.lock_shown_on(&output);
    }
    state.send_frames(&output);
    state.handle.insert_idle(move |s| render_screen(s, node, crtc));
}
