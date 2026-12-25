//! Off-screen GPU tests (Tier A). They open only render nodes (`/dev/dri/renderD*`), with no seat, no DRM master,
//! no card node and no window. Every GPU test is `#[ignore]`, so a normal `cargo test` never touches a GPU.
//! Run them only on purpose, for example:
//!   cargo test --release --features drm,nested --bin zohara-session gpu_tests -- --ignored --test-threads=1 --nocapture
//!
//! The unit tests (not ignored) check the pure parts: choosing a node by PCI vendor, and the pixel checker itself.

use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    os::fd::OwnedFd,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::Instant,
};

use smithay::{
    backend::{
        allocator::{
            Allocator, Buffer, Fourcc, Modifier,
            dmabuf::{AsDmabuf, Dmabuf},
            gbm::{GbmAllocator, GbmBufferFlags, GbmDevice},
        },
        drm::{DrmDeviceFd, DrmNode},
        egl::EGLDevice,
        renderer::{
            Bind, Color32F, ExportMem, Frame, ImportDma, ImportMem, Renderer,
            gles::GlesRenderer,
            multigpu::{GpuManager, gbm::GbmGlesBackend},
            sync::SyncPoint,
        },
    },
    utils::{Buffer as BufferCoords, DeviceFd, Physical, Point, Rectangle, Scale, Size, Transform},
};

/// Size of the test picture. Quadrants are 64 pixels wide, the centre square is 16 pixels.
const W: i32 = 128;
const H: i32 = 128;

const SYS_DRM: &str = "/sys/class/drm";
const DEV_DRI: &str = "/dev/dri";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vendor {
    Intel,
    Nvidia,
}

impl Vendor {
    /// The PCI vendor id as sysfs writes it (`device/vendor`).
    fn pci_id(self) -> &'static str {
        match self {
            Vendor::Intel => "0x8086",
            Vendor::Nvidia => "0x10de",
        }
    }
}

/// The render node of one vendor, chosen by PCI vendor id, never by its number.
/// `sys_dir` is normally `/sys/class/drm`; `dev_dir` is normally `/dev/dri`.
/// Fails with a clear message if there is no such node, or more than one.
pub fn find_render_node(sys_dir: &Path, dev_dir: &Path, vendor: Vendor) -> Result<PathBuf, String> {
    let entries =
        fs::read_dir(sys_dir).map_err(|e| format!("cannot list {}: {e}", sys_dir.display()))?;
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("renderD") {
            continue;
        }
        let vendor_file = entry.path().join("device/vendor");
        let Ok(id) = fs::read_to_string(&vendor_file) else {
            continue;
        };
        if id.trim() == vendor.pci_id() {
            found.push(dev_dir.join(&name));
        }
    }
    found.sort();
    match found.len() {
        0 => Err(format!(
            "no render node for {vendor:?} ({}) under {}",
            vendor.pci_id(),
            sys_dir.display()
        )),
        1 => Ok(found.remove(0)),
        n => Err(format!(
            "{n} render nodes for {vendor:?} under {}: refusing to guess",
            sys_dir.display()
        )),
    }
}

/// The PCI vendor id of the device behind a render node, read from sysfs (`renderD128` -> `device/vendor`).
fn vendor_of(sys_dir: &Path, node_path: &Path) -> Result<String, String> {
    let name = node_path.file_name().ok_or("node path has no name")?;
    let file = sys_dir.join(name).join("device/vendor");
    fs::read_to_string(&file)
        .map(|s| s.trim().to_string())
        .map_err(|e| format!("cannot read {}: {e}", file.display()))
}

// ---------- pixel pattern ----------

/// The expected picture: red top-left, green top-right, blue bottom-left, white bottom-right, magenta centre square.
/// Bytes are BGRA, which is the memory order of `Fourcc::Argb8888` on little-endian machines.
fn expected(x: i32, y: i32) -> [u8; 4] {
    expected_in(x, y, W, H)
}

fn expected_in(x: i32, y: i32, w: i32, h: i32) -> [u8; 4] {
    expected_v(x, y, w, h, 0)
}

/// The picture of frame `v`: the centre square's green channel is `v`.
fn expected_v(x: i32, y: i32, w: i32, h: i32, v: u8) -> [u8; 4] {
    let cx = w / 2 - 8;
    let cy = h / 2 - 8;
    if (cx..cx + 16).contains(&x) && (cy..cy + 16).contains(&y) {
        return [255, v, 255, 255]; // magenta, with green = v
    }
    match (x < w / 2, y < h / 2) {
        (true, true) => [0, 0, 255, 255],       // red
        (false, true) => [0, 255, 0, 255],      // green
        (true, false) => [255, 0, 0, 255],      // blue
        (false, false) => [255, 255, 255, 255], // white
    }
}

/// Compares a read-back buffer (BGRA, rows top first, tightly packed) with the expected picture.
/// Returns the first wrong pixel, so a wrong colour or a wrong place fails the test.
fn check_pixels(bytes: &[u8]) -> Result<(), String> {
    check_sized(bytes, W, H)
}

fn check_sized(bytes: &[u8], w: i32, h: i32) -> Result<(), String> {
    check_sized_v(bytes, w, h, 0)
}

fn check_sized_v(bytes: &[u8], w: i32, h: i32, v: u8) -> Result<(), String> {
    let want_len = (w * h * 4) as usize;
    if bytes.len() != want_len {
        return Err(format!(
            "read back {} bytes, expected {want_len}",
            bytes.len()
        ));
    }
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let got = [bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]];
            let want = expected_v(x, y, w, h, v);
            if got != want {
                return Err(format!(
                    "pixel ({x},{y}) is BGRA {got:?}, expected {want:?}"
                ));
            }
        }
    }
    Ok(())
}

/// Draws the pattern with the frame's own drawing calls (clear and solid rectangles).
fn draw_pattern<F: Frame>(frame: &mut F, size: Size<i32, Physical>) -> Result<(), F::Error> {
    draw_pattern_v(frame, size, 0)
}

fn draw_pattern_v<F: Frame>(
    frame: &mut F,
    size: Size<i32, Physical>,
    v: u8,
) -> Result<(), F::Error> {
    let full = Rectangle::from_size(size);
    frame.clear(Color32F::BLACK, &[full])?;
    let (hw, hh) = (size.w / 2, size.h / 2);
    let red = Color32F::new(1.0, 0.0, 0.0, 1.0);
    let green = Color32F::new(0.0, 1.0, 0.0, 1.0);
    let blue = Color32F::new(0.0, 0.0, 1.0, 1.0);
    let white = Color32F::new(1.0, 1.0, 1.0, 1.0);
    let magenta = Color32F::new(1.0, f32::from(v) / 255.0, 1.0, 1.0);
    let quads = [
        (Rectangle::new((0, 0).into(), (hw, hh).into()), red),
        (Rectangle::new((hw, 0).into(), (hw, hh).into()), green),
        (Rectangle::new((0, hh).into(), (hw, hh).into()), blue),
        (Rectangle::new((hw, hh).into(), (hw, hh).into()), white),
        (
            Rectangle::new(((hw - 8), (hh - 8)).into(), (16, 16).into()),
            magenta,
        ),
    ];
    for (rect, colour) in quads {
        frame.draw_solid(rect, &[full], colour)?;
    }
    Ok(())
}

fn picture_size() -> Size<i32, Physical> {
    (W, H).into()
}

fn buffer_size() -> Size<i32, BufferCoords> {
    (W, H).into()
}

// ---------- one card ----------

/// One render node opened without a seat, with its own GBM device and GPU manager.
struct Card {
    path: PathBuf,
    node: DrmNode,
    gbm: GbmDevice<DrmDeviceFd>,
    gpus: GpuManager<GbmGlesBackend<GlesRenderer, DrmDeviceFd>>,
}

impl Card {
    fn open(path: &Path) -> Result<Self, String> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
        let fd = DrmDeviceFd::new(DeviceFd::from(OwnedFd::from(file)));
        let node = DrmNode::from_path(path)
            .map_err(|e| format!("{} is not a DRM node: {e}", path.display()))?;
        let gbm =
            GbmDevice::new(fd).map_err(|e| format!("GBM on {} failed: {e}", path.display()))?;
        let mut gpus =
            GpuManager::new(GbmGlesBackend::default()).map_err(|e| format!("GpuManager: {e:?}"))?;
        gpus.as_mut()
            .add_node(node, gbm.clone())
            .map_err(|e| format!("add_node {}: {e:?}", path.display()))?;
        Ok(Card {
            path: path.to_path_buf(),
            node,
            gbm,
            gpus,
        })
    }

    /// Makes a renderer on this card, and checks the EGL device really is this node and is not software drawing.
    fn check_hardware(&mut self, sys_dir: &Path, expect: Vendor) -> Result<(), String> {
        let vendor = vendor_of(sys_dir, &self.path)?;
        if vendor != expect.pci_id() {
            return Err(format!(
                "{} is vendor {vendor}, expected {expect:?} ({})",
                self.path.display(),
                expect.pci_id()
            ));
        }
        let mr = self
            .gpus
            .single_renderer(&self.node)
            .map_err(|e| format!("no renderer: {e:?}"))?;
        let gles: &GlesRenderer = mr.as_ref();
        let dev = EGLDevice::device_for_display(gles.egl_context().display())
            .map_err(|e| format!("EGL device: {e:?}"))?;
        if dev.is_software() {
            return Err(format!(
                "{} is drawing in software, not on the GPU",
                self.path.display()
            ));
        }
        let rn = dev
            .try_get_render_node()
            .map_err(|e| format!("EGL render node: {e:?}"))?;
        if rn != Some(self.node) {
            return Err(format!("EGL device is {rn:?}, expected {:?}", self.node));
        }
        Ok(())
    }
}

/// Allocates one ARGB8888 dmabuf on this device; the driver picks one of these modifiers.
fn alloc(gbm: &GbmDevice<DrmDeviceFd>, modifiers: &[Modifier]) -> Result<Dmabuf, String> {
    alloc_sized(gbm, modifiers, W, H)
}

fn alloc_sized(
    gbm: &GbmDevice<DrmDeviceFd>,
    modifiers: &[Modifier],
    w: i32,
    h: i32,
) -> Result<Dmabuf, String> {
    let mut allocator = GbmAllocator::new(gbm.clone(), GbmBufferFlags::RENDERING);
    let buffer = allocator
        .create_buffer(w as u32, h as u32, Fourcc::Argb8888, modifiers)
        .map_err(|e| format!("allocate with {modifiers:?}: {e}"))?;
    buffer
        .export()
        .map_err(|e| format!("export with {modifiers:?}: {e}"))
}

impl Card {
    /// The ARGB8888 modifiers this card says it can draw into.
    fn renderable(&mut self) -> Result<Vec<Modifier>, String> {
        let mut r = self
            .gpus
            .single_renderer(&self.node)
            .map_err(|e| format!("no renderer: {e:?}"))?;
        let gles: &mut GlesRenderer = r.as_mut();
        let list: Vec<Modifier> = gles
            .egl_context()
            .dmabuf_render_formats()
            .iter()
            .filter(|f| f.code == Fourcc::Argb8888)
            .map(|f| f.modifier)
            .collect();
        if list.is_empty() {
            return Err(format!(
                "{} can draw into no ARGB8888 buffer",
                self.path.display()
            ));
        }
        Ok(list)
    }

    /// A buffer as the compositor would get one (the driver chooses from everything the card can draw into), with the
    /// pattern drawn into it and checked.
    fn picture(&mut self) -> Result<(Dmabuf, Vec<u8>), String> {
        let modifiers = self.renderable()?;
        self.picture_with(&modifiers)
    }

    fn picture_with(&mut self, modifiers: &[Modifier]) -> Result<(Dmabuf, Vec<u8>), String> {
        let mut buf = alloc(&self.gbm, modifiers)?;
        let mut r = self
            .gpus
            .single_renderer(&self.node)
            .map_err(|e| format!("no renderer: {e:?}"))?;
        let gles: &mut GlesRenderer = r.as_mut();
        let bytes = draw_and_read(gles, &mut buf)?;
        check_pixels(&bytes).map_err(|e| {
            format!(
                "{} drew a wrong picture with {:?}: {e}",
                self.path.display(),
                Buffer::format(&buf).modifier
            )
        })?;
        Ok((buf, bytes))
    }
}

/// Draws the pattern into `dmabuf` on this renderer, then reads it back. Waits for the drawing to finish first.
fn draw_and_read(renderer: &mut GlesRenderer, dmabuf: &mut Dmabuf) -> Result<Vec<u8>, String> {
    let mut fb = renderer
        .bind(dmabuf)
        .map_err(|e| format!("bind dmabuf: {e:?}"))?;
    {
        let mut frame = renderer
            .render(&mut fb, picture_size(), Transform::Normal)
            .map_err(|e| format!("render: {e:?}"))?;
        draw_pattern(&mut frame, picture_size()).map_err(|e| format!("draw: {e:?}"))?;
        let sync = frame.finish().map_err(|e| format!("finish: {e:?}"))?;
        let _ = sync.wait();
    }
    read_back(renderer, &fb)
}

fn read_back(
    renderer: &mut GlesRenderer,
    fb: &smithay::backend::renderer::gles::GlesTarget<'_>,
) -> Result<Vec<u8>, String> {
    let region = Rectangle::<i32, BufferCoords>::from_size(buffer_size());
    let mapping = renderer
        .copy_framebuffer(fb, region, Fourcc::Argb8888)
        .map_err(|e| format!("copy: {e:?}"))?;
    let bytes = renderer
        .map_texture(&mapping)
        .map_err(|e| format!("map: {e:?}"))?;
    Ok(bytes.to_vec())
}

/// Draws an imported texture onto `dmabuf` on this renderer, then reads it back.
fn draw_texture_and_read(
    renderer: &mut GlesRenderer,
    texture: &smithay::backend::renderer::gles::GlesTexture,
    dmabuf: &mut Dmabuf,
) -> Result<Vec<u8>, String> {
    let mut fb = renderer
        .bind(dmabuf)
        .map_err(|e| format!("bind dmabuf: {e:?}"))?;
    {
        let mut frame = renderer
            .render(&mut fb, picture_size(), Transform::Normal)
            .map_err(|e| format!("render: {e:?}"))?;
        let full = Rectangle::from_size(picture_size());
        frame
            .clear(Color32F::BLACK, &[full])
            .map_err(|e| format!("clear: {e:?}"))?;
        frame
            .render_texture_at(
                texture,
                Point::from((0, 0)),
                1,
                Scale::from(1.0),
                Transform::Normal,
                &[full],
                &[],
                1.0,
            )
            .map_err(|e| format!("draw imported texture: {e:?}"))?;
        let sync = frame.finish().map_err(|e| format!("finish: {e:?}"))?;
        let _ = sync.wait();
    }
    read_back(renderer, &fb)
}

/// The picture made on `src` handed to `dst` as it is (no copy through the processor), drawn there and checked.
fn zero_copy_once(src_buf: &Dmabuf, dst: &mut Card) -> Result<(), String> {
    let modifiers = dst.renderable()?;
    let mut dst_buf = alloc(&dst.gbm, &modifiers)?;
    let mut r = dst
        .gpus
        .single_renderer(&dst.node)
        .map_err(|e| format!("destination renderer: {e:?}"))?;
    let gles: &mut GlesRenderer = r.as_mut();
    let texture = gles
        .import_dmabuf(src_buf, None)
        .map_err(|e| format!("import on {}: {e:?}", dst.path.display()))?;
    let bytes = draw_texture_and_read(gles, &texture, &mut dst_buf)
        .map_err(|e| format!("draw on {}: {e}", dst.path.display()))?;
    check_pixels(&bytes).map_err(|e| format!("after import on {}: {e}", dst.path.display()))
}

/// Tries every layout the source can draw into, prints what each did, and fails if none can be shared.
fn zero_copy(src: &mut Card, dst: &mut Card, label: &str) {
    let modifiers = src.renderable().unwrap_or_else(|e| panic!("{e}"));
    let mut shared = 0;
    println!("{label}, buffer handed over as it is:");
    for m in &modifiers {
        let result = src
            .picture_with(&[*m])
            .and_then(|(buf, _)| zero_copy_once(&buf, dst));
        match result {
            Ok(()) => {
                shared += 1;
                println!("  {m:?}: OK, exact match");
            }
            Err(e) => println!("  {m:?}: FAILED: {e}"),
        }
    }
    println!("  {shared} of {} layouts can be shared", modifiers.len());
    assert!(
        shared > 0,
        "{label}: no buffer layout can be handed over without a copy"
    );
}

/// The fallback every pair of cards can use: read the picture into memory on one, upload it on the other.
fn cpu_copy(src: &mut Card, dst: &mut Card) -> Result<(), String> {
    let (_, bytes) = src.picture()?;
    let modifiers = dst.renderable()?;
    let mut dst_buf = alloc(&dst.gbm, &modifiers)?;
    let mut r = dst
        .gpus
        .single_renderer(&dst.node)
        .map_err(|e| format!("destination renderer: {e:?}"))?;
    let gles: &mut GlesRenderer = r.as_mut();
    let texture = gles
        .import_memory(&bytes, Fourcc::Argb8888, buffer_size(), false)
        .map_err(|e| format!("upload on {}: {e:?}", dst.path.display()))?;
    let shown = draw_texture_and_read(gles, &texture, &mut dst_buf)?;
    check_pixels(&shown).map_err(|e| format!("after copy to {}: {e}", dst.path.display()))
}

// ---------- unit tests (run by default, no GPU) ----------

/// Builds a fake /sys/class/drm and /dev/dri under the temp dir, for the vendor choice.
fn fixture(name: &str, nodes: &[(&str, &str)]) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("zohara-gpu-fixture-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (node, vendor) in nodes {
        let dir = root.join("sys").join(node).join("device");
        fs::create_dir_all(&dir).expect("create fixture dir");
        fs::write(dir.join("vendor"), format!("{vendor}\n")).expect("write fixture vendor");
    }
    fs::create_dir_all(root.join("dev")).expect("create fixture dev dir");
    root
}

#[test]
fn vendor_choice_uses_pci_id_not_number() {
    // Intel is the higher-numbered node here, so a choice by number would be wrong.
    let root = fixture(
        "ok",
        &[
            ("renderD128", "0x10de"),
            ("renderD129", "0x8086"),
            ("card0", "0x8086"),
        ],
    );
    let sys = root.join("sys");
    let dev = root.join("dev");
    assert_eq!(
        find_render_node(&sys, &dev, Vendor::Intel).unwrap(),
        dev.join("renderD129")
    );
    assert_eq!(
        find_render_node(&sys, &dev, Vendor::Nvidia).unwrap(),
        dev.join("renderD128")
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn vendor_choice_fails_when_missing_or_ambiguous() {
    let none = fixture("none", &[("renderD128", "0x8086")]);
    let err = find_render_node(&none.join("sys"), &none.join("dev"), Vendor::Nvidia).unwrap_err();
    assert!(
        err.contains("no render node for Nvidia"),
        "unexpected message: {err}"
    );
    let _ = fs::remove_dir_all(&none);

    let two = fixture("two", &[("renderD128", "0x8086"), ("renderD129", "0x8086")]);
    let err = find_render_node(&two.join("sys"), &two.join("dev"), Vendor::Intel).unwrap_err();
    assert!(
        err.contains("refusing to guess"),
        "unexpected message: {err}"
    );
    let _ = fs::remove_dir_all(&two);
}

#[test]
fn checker_accepts_the_exact_picture() {
    let mut bytes = Vec::new();
    for y in 0..H {
        for x in 0..W {
            bytes.extend_from_slice(&expected(x, y));
        }
    }
    assert!(check_pixels(&bytes).is_ok());
}

#[test]
fn checker_fails_on_one_wrong_pixel() {
    let mut bytes = Vec::new();
    for y in 0..H {
        for x in 0..W {
            bytes.extend_from_slice(&expected(x, y));
        }
    }
    // change one pixel in the centre square: green instead of magenta
    let i = ((H / 2 * W + W / 2) * 4) as usize;
    bytes[i..i + 4].copy_from_slice(&[0, 255, 0, 255]);
    let err = check_pixels(&bytes).unwrap_err();
    assert!(err.contains("pixel"), "unexpected message: {err}");
}

#[test]
fn checker_fails_on_an_empty_read_back() {
    assert!(check_pixels(&vec![0u8; 16]).is_err());
    assert!(
        check_pixels(&vec![0u8; (W * H * 4) as usize]).is_err(),
        "all-black must not pass"
    );
}

// ---------- GPU tests (ignored by default) ----------

fn node_for(vendor: Vendor) -> PathBuf {
    find_render_node(Path::new(SYS_DRM), Path::new(DEV_DRI), vendor)
        .unwrap_or_else(|e| panic!("{e}"))
}

/// This vendor's card, checked to be that vendor and drawing with its hardware.
fn card_of(vendor: Vendor) -> Card {
    let mut card = Card::open(&node_for(vendor)).unwrap_or_else(|e| panic!("{e}"));
    card.check_hardware(Path::new(SYS_DRM), vendor)
        .unwrap_or_else(|e| panic!("{e}"));
    card
}

/// One card alone. What counts is the buffer the driver chooses; each layout is also tried and reported on its own.
fn alone(vendor: Vendor) {
    let mut card = card_of(vendor);
    for m in card.renderable().unwrap_or_else(|e| panic!("{e}")) {
        match card.picture_with(&[m]) {
            Ok(_) => println!("  {vendor:?} {m:?}: OK"),
            Err(e) => println!("  {vendor:?} {m:?}: FAILED: {e}"),
        }
    }
    let (buf, _) = card.picture().unwrap_or_else(|e| panic!("{e}"));
    println!(
        "  {vendor:?} driver's own choice {:?}: OK",
        Buffer::format(&buf).modifier
    );
}

#[test]
#[ignore = "touches the Intel GPU through its render node"]
fn intel_only() {
    alone(Vendor::Intel);
}

#[test]
#[ignore = "touches the NVIDIA GPU through its render node"]
fn nvidia_only() {
    alone(Vendor::Nvidia);
}

#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn hybrid_nvidia_to_intel_zero_copy() {
    zero_copy(
        &mut card_of(Vendor::Nvidia),
        &mut card_of(Vendor::Intel),
        "NVIDIA -> Intel",
    );
}

#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn hybrid_intel_to_nvidia_zero_copy() {
    zero_copy(
        &mut card_of(Vendor::Intel),
        &mut card_of(Vendor::Nvidia),
        "Intel -> NVIDIA",
    );
}

#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn hybrid_nvidia_to_intel_cpu_copy() {
    cpu_copy(&mut card_of(Vendor::Nvidia), &mut card_of(Vendor::Intel))
        .unwrap_or_else(|e| panic!("{e}"));
}

#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn hybrid_intel_to_nvidia_cpu_copy() {
    cpu_copy(&mut card_of(Vendor::Intel), &mut card_of(Vendor::Nvidia))
        .unwrap_or_else(|e| panic!("{e}"));
}

/// Both cards in one `GpuManager`, as drm.rs would use it. The documented signature is
/// `renderer(render_device, target_device, format)`. anvil calls it as `renderer(primary, render_node, format)`.
/// This test uses the documented order (render = NVIDIA, target = Intel). The reverse order is also run and printed.
#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn hybrid_multigpu() {
    let intel_path = node_for(Vendor::Intel);
    let nv_path = node_for(Vendor::Nvidia);
    let mut intel = Card::open(&intel_path).unwrap_or_else(|e| panic!("{e}"));
    let mut nv = Card::open(&nv_path).unwrap_or_else(|e| panic!("{e}"));
    let mut gpus: GpuManager<GbmGlesBackend<GlesRenderer, DrmDeviceFd>> =
        GpuManager::new(GbmGlesBackend::default()).unwrap_or_else(|e| panic!("GpuManager: {e:?}"));
    gpus.as_mut()
        .add_node(intel.node, intel.gbm.clone())
        .unwrap_or_else(|e| panic!("add Intel: {e:?}"));
    gpus.as_mut()
        .add_node(nv.node, nv.gbm.clone())
        .unwrap_or_else(|e| panic!("add NVIDIA: {e:?}"));

    let documented = multi_once(&mut gpus, &mut intel, &mut nv, true);
    let reverse = multi_once(&mut gpus, &mut intel, &mut nv, false);
    println!("hybrid_multigpu documented order (render=NVIDIA, target=Intel): {documented:?}");
    println!("hybrid_multigpu reverse order (render=Intel, target=NVIDIA): {reverse:?}");
    documented.unwrap_or_else(|e| panic!("hybrid_multigpu failed: {e}"));
}

/// Draws on the render card with a MultiRenderer, targeting the other card, then reads the target back.
/// `documented` true: render device NVIDIA, target Intel. False: the reverse.
fn multi_once(
    gpus: &mut GpuManager<GbmGlesBackend<GlesRenderer, DrmDeviceFd>>,
    intel: &mut Card,
    nv: &mut Card,
    documented: bool,
) -> Result<(), String> {
    let (render, target) = if documented { (nv, intel) } else { (intel, nv) };
    let render_modifiers = render.renderable()?;
    let target_modifiers = target.renderable()?;
    // the source picture lives on the render card
    let mut src = alloc(&render.gbm, &render_modifiers)?;
    {
        let mut r = gpus
            .single_renderer(&render.node)
            .map_err(|e| format!("render renderer: {e:?}"))?;
        let gles: &mut GlesRenderer = r.as_mut();
        let bytes = draw_and_read(gles, &mut src)?;
        check_pixels(&bytes)
            .map_err(|e| format!("source picture on {} wrong: {e}", render.path.display()))?;
    }
    // the destination lives on the target card
    let mut dst = alloc(&target.gbm, &target_modifiers)?;
    {
        let mut mr = gpus
            .renderer(&render.node, &target.node, Fourcc::Argb8888)
            .map_err(|e| format!("multi renderer: {e:?}"))?;
        let texture = mr
            .import_dmabuf(&src, None)
            .map_err(|e| format!("multi import: {e:?}"))?;
        let mut fb = mr
            .bind(&mut dst)
            .map_err(|e| format!("multi bind target: {e:?}"))?;
        {
            let mut frame = mr
                .render(&mut fb, picture_size(), Transform::Normal)
                .map_err(|e| format!("multi render: {e:?}"))?;
            let full = Rectangle::from_size(picture_size());
            frame
                .clear(Color32F::BLACK, &[full])
                .map_err(|e| format!("multi clear: {e:?}"))?;
            frame
                .render_texture_at(
                    &texture,
                    Point::from((0, 0)),
                    1,
                    Scale::from(1.0),
                    Transform::Normal,
                    &[full],
                    &[],
                    1.0,
                )
                .map_err(|e| format!("multi draw: {e:?}"))?;
            let sync = frame.finish().map_err(|e| format!("multi finish: {e:?}"))?;
            let _ = sync.wait();
        }
    }
    // read the target back on its own card
    let mut r = gpus
        .single_renderer(&target.node)
        .map_err(|e| format!("target renderer: {e:?}"))?;
    let gles: &mut GlesRenderer = r.as_mut();
    let fb = gles
        .bind(&mut dst)
        .map_err(|e| format!("bind target for read: {e:?}"))?;
    let bytes = read_back(gles, &fb)?;
    drop(fb);
    check_pixels(&bytes)
        .map_err(|e| format!("after multi-GPU copy to {}: {e}", target.path.display()))
}

// ---------- timing at the size of a real screen ----------

/// This laptop's panel.
const SCREEN: (i32, i32) = (1920, 1200);
const WARM_UP: usize = 30;
const TIMED: usize = 1000;
/// One frame of the panel at 165 Hz, in milliseconds.
const BUDGET: f64 = 6.06;

/// Keeps what Smithay says about copying between cards.
#[derive(Clone, Default)]
struct Said(Arc<Mutex<Vec<String>>>);

struct Words(String);

impl tracing::field::Visit for Words {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0.push_str(&format!("{}={value:?} ", field.name()));
    }
}

impl tracing::Subscriber for Said {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        let mut words = Words(String::new());
        event.record(&mut words);
        let words_of_interest = ["cpu-copy", "dma-copy", "Error importing"];
        if words_of_interest.iter().any(|w| words.0.contains(w)) {
            self.0
                .lock()
                .expect("log")
                .push(format!("{} {}", event.metadata().level(), words.0));
        }
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

/// Median, 95th and 99th percentile, worst and the share over one 165 Hz frame, of times in milliseconds.
fn summary(times: &[f64]) -> String {
    let mut t = times.to_vec();
    t.sort_by(f64::total_cmp);
    // nearest rank: the smallest time that at least this share of the frames did not exceed
    let at = |share: usize| t[(t.len() * share).div_ceil(100).max(1) - 1];
    let over = t.iter().filter(|ms| **ms > BUDGET).count();
    format!(
        "median {:.2} p95 {:.2} p99 {:.2} worst {:.2} ms, over {BUDGET} ms {:.1}% (n={})",
        at(50),
        at(95),
        at(99),
        t[t.len() - 1],
        over as f64 * 100.0 / t.len() as f64,
        t.len()
    )
}

/// Runs `frame` repeatedly and prints how long one takes, once warmed up.
fn time(label: &str, mut frame: impl FnMut() -> Result<(), String>) {
    for _ in 0..WARM_UP {
        frame().unwrap_or_else(|e| panic!("{label}: {e}"));
    }
    let taken: Vec<f64> = (0..TIMED)
        .map(|_| {
            let start = Instant::now();
            frame().unwrap_or_else(|e| panic!("{label}: {e}"));
            ms_since(start)
        })
        .collect();
    println!("TIME {label}: {}", summary(&taken));
}

fn ms_since(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

/// Like `time`, for a frame that reports how long each of its stages took.
fn time_stages<const N: usize>(
    label: &str,
    names: [&str; N],
    mut frame: impl FnMut() -> Result<[f64; N], String>,
) {
    for _ in 0..WARM_UP {
        frame().unwrap_or_else(|e| panic!("{label}: {e}"));
    }
    let taken: Vec<[f64; N]> = (0..TIMED)
        .map(|_| frame().unwrap_or_else(|e| panic!("{label}: {e}")))
        .collect();
    for (i, name) in names.iter().enumerate() {
        let one: Vec<f64> = taken.iter().map(|f| f[i]).collect();
        println!("STAGE {label} | {name}: {}", summary(&one));
    }
    let whole: Vec<f64> = taken.iter().map(|f| f.iter().sum()).collect();
    println!("STAGE {label} | all stages: {}", summary(&whole));
}

/// Counts the renderer calls Smithay makes (each is a tracing span named after the function).
#[derive(Clone, Default)]
struct Calls(Arc<Mutex<BTreeMap<&'static str, usize>>>);

impl tracing::Subscriber for Calls {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, span: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        *self
            .0
            .lock()
            .expect("calls")
            .entry(span.metadata().name())
            .or_default() += 1;
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, _: &tracing::Event<'_>) {}
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

fn paint<F: Frame>(mut frame: F, size: Size<i32, Physical>) -> Result<(), String> {
    draw_pattern(&mut frame, size).map_err(|e| format!("draw: {e:?}"))?;
    let sync = frame.finish().map_err(|e| format!("finish: {e:?}"))?;
    sync.wait().map_err(|e| format!("wait: {e:?}"))
}

fn screen_buffer(card: &mut Card) -> Dmabuf {
    let modifiers = card.renderable().unwrap_or_else(|e| panic!("{e}"));
    alloc_sized(&card.gbm, &modifiers, SCREEN.0, SCREEN.1).unwrap_or_else(|e| panic!("{e}"))
}

fn read_screen(card: &mut Card, buffer: &mut Dmabuf) -> Result<Vec<u8>, String> {
    let mut r = card
        .gpus
        .single_renderer(&card.node)
        .map_err(|e| format!("renderer: {e:?}"))?;
    let gles: &mut GlesRenderer = r.as_mut();
    let fb = gles.bind(buffer).map_err(|e| format!("bind: {e:?}"))?;
    let region = Rectangle::<i32, BufferCoords>::from_size(SCREEN.into());
    let mapping = gles
        .copy_framebuffer(&fb, region, Fourcc::Argb8888)
        .map_err(|e| format!("copy: {e:?}"))?;
    let bytes = gles
        .map_texture(&mapping)
        .map_err(|e| format!("map: {e:?}"))?;
    Ok(bytes.to_vec())
}

fn time_alone(vendor: Vendor) {
    let mut card = card_of(vendor);
    let mut buffer = screen_buffer(&mut card);
    let size: Size<i32, Physical> = SCREEN.into();
    time(&format!("{vendor:?} alone"), || {
        let mut r = card
            .gpus
            .single_renderer(&card.node)
            .map_err(|e| format!("renderer: {e:?}"))?;
        let gles: &mut GlesRenderer = r.as_mut();
        let mut fb = gles.bind(&mut buffer).map_err(|e| format!("bind: {e:?}"))?;
        let frame = gles
            .render(&mut fb, size, Transform::Normal)
            .map_err(|e| format!("render: {e:?}"))?;
        paint(frame, size)
    });
    let bytes = read_screen(&mut card, &mut buffer).unwrap_or_else(|e| panic!("{e}"));
    check_sized(&bytes, SCREEN.0, SCREEN.1).unwrap_or_else(|e| panic!("{e}"));
}

/// Drawn by one card into a screen buffer of the other, through Smithay's multi-GPU renderer.
fn time_across(draws: Vendor, shows: Vendor) {
    let mut render = card_of(draws);
    let mut target = card_of(shows);
    let mut buffer = screen_buffer(&mut target);
    let size: Size<i32, Physical> = SCREEN.into();
    let mut gpus: GpuManager<GbmGlesBackend<GlesRenderer, DrmDeviceFd>> =
        GpuManager::new(GbmGlesBackend::default()).unwrap_or_else(|e| panic!("GpuManager: {e:?}"));
    for card in [&mut render, &mut target] {
        gpus.as_mut()
            .add_node(card.node, card.gbm.clone())
            .unwrap_or_else(|e| panic!("add_node: {e:?}"));
    }
    let mut frame = || -> Result<(), String> {
        let mut mr = gpus
            .renderer(&render.node, &target.node, Fourcc::Argb8888)
            .map_err(|e| format!("multi renderer: {e:?}"))?;
        let mut fb = mr.bind(&mut buffer).map_err(|e| format!("bind: {e:?}"))?;
        let frame = mr
            .render(&mut fb, size, Transform::Normal)
            .map_err(|e| format!("render: {e:?}"))?;
        paint(frame, size)
    };
    let said = Said::default();
    tracing::subscriber::with_default(said.clone(), || frame().unwrap_or_else(|e| panic!("{e}")));
    let lines = said.0.lock().expect("log").clone();
    if lines.is_empty() {
        println!("PATH {draws:?} draws, {shows:?} shows: Smithay said nothing about copying");
    }
    for line in lines {
        println!("PATH {draws:?} draws, {shows:?} shows: {line}");
    }
    for _ in 0..WARM_UP {
        frame().unwrap_or_else(|e| panic!("{e}"));
    }
    // what one frame does once everything is set up
    let calls = Calls::default();
    tracing::subscriber::with_default(calls.clone(), || frame().unwrap_or_else(|e| panic!("{e}")));
    let made: Vec<String> = calls
        .0
        .lock()
        .expect("calls")
        .iter()
        .filter(|(name, _)| {
            ["copy", "map", "import", "finish"]
                .iter()
                .any(|w| name.contains(w))
        })
        .map(|(name, n)| format!("{name} x{n}"))
        .collect();
    println!(
        "PATH {draws:?} draws, {shows:?} shows, one steady frame: {}",
        made.join(", ")
    );
    time(&format!("{draws:?} draws, {shows:?} shows"), frame);
    let bytes = read_screen(&mut target, &mut buffer).unwrap_or_else(|e| panic!("{e}"));
    check_sized(&bytes, SCREEN.0, SCREEN.1).unwrap_or_else(|e| panic!("{e}"));
}

/// A finished picture on one card (as a program's window would be) taken to the other through memory.
fn time_through_memory(from: Vendor, to: Vendor) {
    let mut src = card_of(from);
    let mut dst = card_of(to);
    let mut src_buf = screen_buffer(&mut src);
    let mut dst_buf = screen_buffer(&mut dst);
    let size: Size<i32, Physical> = SCREEN.into();
    {
        let mut r = src
            .gpus
            .single_renderer(&src.node)
            .expect("source renderer");
        let gles: &mut GlesRenderer = r.as_mut();
        let mut fb = gles.bind(&mut src_buf).expect("bind source");
        let frame = gles
            .render(&mut fb, size, Transform::Normal)
            .expect("render source");
        paint(frame, size).unwrap_or_else(|e| panic!("{e}"));
    }
    time(
        &format!("{from:?} picture to {to:?} through memory"),
        || {
            let bytes = read_screen(&mut src, &mut src_buf)?;
            let mut r = dst
                .gpus
                .single_renderer(&dst.node)
                .map_err(|e| format!("renderer: {e:?}"))?;
            let gles: &mut GlesRenderer = r.as_mut();
            let texture = gles
                .import_memory(&bytes, Fourcc::Argb8888, SCREEN.into(), false)
                .map_err(|e| format!("upload: {e:?}"))?;
            let mut fb = gles
                .bind(&mut dst_buf)
                .map_err(|e| format!("bind: {e:?}"))?;
            let mut frame = gles
                .render(&mut fb, size, Transform::Normal)
                .map_err(|e| format!("render: {e:?}"))?;
            let full = Rectangle::from_size(size);
            frame
                .render_texture_at(
                    &texture,
                    Point::from((0, 0)),
                    1,
                    Scale::from(1.0),
                    Transform::Normal,
                    &[full],
                    &[],
                    1.0,
                )
                .map_err(|e| format!("draw: {e:?}"))?;
            let sync = frame.finish().map_err(|e| format!("finish: {e:?}"))?;
            sync.wait().map_err(|e| format!("wait: {e:?}"))
        },
    );
    let bytes = read_screen(&mut dst, &mut dst_buf).unwrap_or_else(|e| panic!("{e}"));
    check_sized(&bytes, SCREEN.0, SCREEN.1).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
#[ignore = "touches the Intel GPU through its render node"]
fn time_intel_alone() {
    time_alone(Vendor::Intel);
}

#[test]
#[ignore = "touches the NVIDIA GPU through its render node"]
fn time_nvidia_alone() {
    time_alone(Vendor::Nvidia);
}

#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn time_nvidia_draws_intel_shows() {
    time_across(Vendor::Nvidia, Vendor::Intel);
}

#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn time_intel_draws_nvidia_shows() {
    time_across(Vendor::Intel, Vendor::Nvidia);
}

#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn time_nvidia_picture_to_intel_through_memory() {
    time_through_memory(Vendor::Nvidia, Vendor::Intel);
}

/// The steps of Smithay's copy through memory, one at a time, with the drawing waited for so that it is timed alone.
#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn stages_nvidia_draws_intel_shows() {
    let mut src = card_of(Vendor::Nvidia);
    let mut dst = card_of(Vendor::Intel);
    let mut src_buf = screen_buffer(&mut src);
    let mut dst_buf = screen_buffer(&mut dst);
    let size: Size<i32, Physical> = SCREEN.into();
    let region = Rectangle::<i32, BufferCoords>::from_size(SCREEN.into());
    time_stages(
        "NVIDIA to Intel through memory",
        [
            "draw (NVIDIA)",
            "ask for the pixels",
            "wait for the pixels",
            "upload (Intel)",
            "put on screen buffer (Intel)",
        ],
        || {
            let mut a = src
                .gpus
                .single_renderer(&src.node)
                .map_err(|e| format!("source renderer: {e:?}"))?;
            let a: &mut GlesRenderer = a.as_mut();
            let mut b = dst
                .gpus
                .single_renderer(&dst.node)
                .map_err(|e| format!("destination renderer: {e:?}"))?;
            let b: &mut GlesRenderer = b.as_mut();

            let t = Instant::now();
            let mut fb = a.bind(&mut src_buf).map_err(|e| format!("bind: {e:?}"))?;
            let frame = a
                .render(&mut fb, size, Transform::Normal)
                .map_err(|e| format!("render: {e:?}"))?;
            paint(frame, size)?;
            let draw = ms_since(t);

            let t = Instant::now();
            let mapping = a
                .copy_framebuffer(&fb, region, Fourcc::Argb8888)
                .map_err(|e| format!("read back: {e:?}"))?;
            let ask = ms_since(t);

            let t = Instant::now();
            let bytes = a.map_texture(&mapping).map_err(|e| format!("map: {e:?}"))?;
            let wait = ms_since(t);

            let t = Instant::now();
            let texture = b
                .import_memory(bytes, Fourcc::Argb8888, SCREEN.into(), false)
                .map_err(|e| format!("upload: {e:?}"))?;
            let upload = ms_since(t);

            let t = Instant::now();
            show(b, &texture, &mut dst_buf, size)?;
            Ok([draw, ask, wait, upload, ms_since(t)])
        },
    );
    let bytes = read_screen(&mut dst, &mut dst_buf).unwrap_or_else(|e| panic!("{e}"));
    check_sized(&bytes, SCREEN.0, SCREEN.1).unwrap_or_else(|e| panic!("{e}"));
}

/// The steps of Smithay's way from Intel to NVIDIA: drawn into a Linear buffer both can use, then copied by NVIDIA.
#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn stages_intel_draws_nvidia_shows() {
    let mut src = card_of(Vendor::Intel);
    let mut dst = card_of(Vendor::Nvidia);
    let mut shared = alloc_sized(&src.gbm, &[Modifier::Linear], SCREEN.0, SCREEN.1)
        .unwrap_or_else(|e| panic!("{e}"));
    let mut dst_buf = screen_buffer(&mut dst);
    let size: Size<i32, Physical> = SCREEN.into();
    time_stages(
        "Intel to NVIDIA through a Linear buffer",
        [
            "draw (Intel)",
            "import (NVIDIA)",
            "copy to screen buffer (NVIDIA)",
        ],
        || {
            let mut a = src
                .gpus
                .single_renderer(&src.node)
                .map_err(|e| format!("source renderer: {e:?}"))?;
            let a: &mut GlesRenderer = a.as_mut();
            let mut b = dst
                .gpus
                .single_renderer(&dst.node)
                .map_err(|e| format!("destination renderer: {e:?}"))?;
            let b: &mut GlesRenderer = b.as_mut();

            let t = Instant::now();
            {
                let mut fb = a.bind(&mut shared).map_err(|e| format!("bind: {e:?}"))?;
                let frame = a
                    .render(&mut fb, size, Transform::Normal)
                    .map_err(|e| format!("render: {e:?}"))?;
                paint(frame, size)?;
            }
            let draw = ms_since(t);

            let t = Instant::now();
            let region = Rectangle::<i32, BufferCoords>::from_size(SCREEN.into());
            let texture = b
                .import_dmabuf(&shared, Some(&[region]))
                .map_err(|e| format!("import: {e:?}"))?;
            let import = ms_since(t);

            let t = Instant::now();
            show(b, &texture, &mut dst_buf, size)?;
            Ok([draw, import, ms_since(t)])
        },
    );
    let bytes = read_screen(&mut dst, &mut dst_buf).unwrap_or_else(|e| panic!("{e}"));
    check_sized(&bytes, SCREEN.0, SCREEN.1).unwrap_or_else(|e| panic!("{e}"));
}

/// Draws a whole texture into a screen buffer and waits for it.
fn show(
    renderer: &mut GlesRenderer,
    texture: &smithay::backend::renderer::gles::GlesTexture,
    buffer: &mut Dmabuf,
    size: Size<i32, Physical>,
) -> Result<(), String> {
    let mut fb = renderer.bind(buffer).map_err(|e| format!("bind: {e:?}"))?;
    let mut frame = renderer
        .render(&mut fb, size, Transform::Normal)
        .map_err(|e| format!("render: {e:?}"))?;
    let full = Rectangle::from_size(size);
    frame
        .render_texture_at(
            texture,
            Point::from((0, 0)),
            1,
            Scale::from(1.0),
            Transform::Normal,
            &[full],
            &[],
            1.0,
        )
        .map_err(|e| format!("draw: {e:?}"))?;
    let sync = frame.finish().map_err(|e| format!("finish: {e:?}"))?;
    sync.wait().map_err(|e| format!("wait: {e:?}"))
}

/// Smithay's own way, with the time of each call: the copy between the cards happens inside "finish".
fn stages_smithay(draws: Vendor, shows: Vendor) {
    let mut render = card_of(draws);
    let mut target = card_of(shows);
    let mut buffer = screen_buffer(&mut target);
    let size: Size<i32, Physical> = SCREEN.into();
    let mut gpus: GpuManager<GbmGlesBackend<GlesRenderer, DrmDeviceFd>> =
        GpuManager::new(GbmGlesBackend::default()).unwrap_or_else(|e| panic!("GpuManager: {e:?}"));
    for card in [&mut render, &mut target] {
        gpus.as_mut()
            .add_node(card.node, card.gbm.clone())
            .unwrap_or_else(|e| panic!("add_node: {e:?}"));
    }
    time_stages(
        &format!("Smithay, {draws:?} draws, {shows:?} shows"),
        [
            "get the renderer and bind",
            "start the frame",
            "draw calls",
            "finish (copy between cards)",
            "wait",
        ],
        || {
            let t = Instant::now();
            let mut mr = gpus
                .renderer(&render.node, &target.node, Fourcc::Argb8888)
                .map_err(|e| format!("multi renderer: {e:?}"))?;
            let mut fb = mr.bind(&mut buffer).map_err(|e| format!("bind: {e:?}"))?;
            let bind = ms_since(t);
            let t = Instant::now();
            let mut frame = mr
                .render(&mut fb, size, Transform::Normal)
                .map_err(|e| format!("render: {e:?}"))?;
            let start = ms_since(t);
            let t = Instant::now();
            draw_pattern(&mut frame, size).map_err(|e| format!("draw: {e:?}"))?;
            let draw = ms_since(t);
            let t = Instant::now();
            let sync = frame.finish().map_err(|e| format!("finish: {e:?}"))?;
            let finish = ms_since(t);
            let t = Instant::now();
            sync.wait().map_err(|e| format!("wait: {e:?}"))?;
            Ok([bind, start, draw, finish, ms_since(t)])
        },
    );
    let bytes = read_screen(&mut target, &mut buffer).unwrap_or_else(|e| panic!("{e}"));
    check_sized(&bytes, SCREEN.0, SCREEN.1).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn stages_smithay_nvidia_draws_intel_shows() {
    stages_smithay(Vendor::Nvidia, Vendor::Intel);
}

#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn stages_smithay_intel_draws_nvidia_shows() {
    stages_smithay(Vendor::Intel, Vendor::Nvidia);
}

// ---------- the copy overlapped with the next frame ----------

/// Frames drawn by NVIDIA and shown on Intel, one after the other with nothing waited for until the end of a frame's
/// last step. With `overlap`, frame k is drawn on NVIDIA while frame k-1 is still being read back, uploaded and drawn
/// on Intel; without it each frame is finished before the next starts. A second thread waits on each frame's end and
/// notes the time, so the delay is the time from starting a frame to its picture being finished on Intel.
///
/// `depth` is how many frames are in flight (1 = one at a time, 2 = overlapped, 3 = a spare one more). With `pace_ms`
/// frame k is started at k times that, as a screen's refresh would ask for it; the delay then counts from that moment.
fn pipeline_nvidia_to_intel(
    depth: usize,
    load_ms: Option<f64>,
    area_percent: u32,
    pace_ms: Option<f64>,
) {
    let mut src = card_of(Vendor::Nvidia);
    let mut dst = card_of(Vendor::Intel);
    let mut src_buf = screen_buffer(&mut src);
    let mut dst_buf = screen_buffer(&mut dst);
    let size: Size<i32, Physical> = SCREEN.into();
    let region = Rectangle::<i32, BufferCoords>::from_size(SCREEN.into());
    let frames = WARM_UP + TIMED;
    // the part of the screen that changes after the first frame: a centred rectangle (it holds the square that
    // carries the frame number), as large a share of the screen as asked
    let side = (f64::from(area_percent) / 100.0).sqrt();
    let (dw, dh) = (
        ((f64::from(SCREEN.0) * side) as i32 / 2 * 2).max(32),
        ((f64::from(SCREEN.1) * side) as i32 / 2 * 2).max(32),
    );
    let damage = Rectangle::<i32, BufferCoords>::new(
        ((SCREEN.0 - dw) / 2, (SCREEN.1 - dh) / 2).into(),
        (dw, dh).into(),
    );
    let load = load_ms.map_or(0, |ms| calibrate_load(&mut src, &mut src_buf, ms));
    let (tx, rx) = mpsc::channel::<(usize, Instant, SyncPoint)>();
    let waiter = std::thread::spawn(move || {
        let mut ends = Vec::new();
        for (k, start, sync) in rx {
            sync.wait().expect("wait for the end of a frame");
            ends.push((k, start, Instant::now()));
        }
        ends
    });
    let mut pending = std::collections::VecDeque::new();
    let t0 = Instant::now();
    for k in 0..frames + depth {
        // draw frame k on NVIDIA and ask for its pixels
        let mut fresh = None;
        if k < frames {
            let start = match pace_ms {
                Some(p) => {
                    let slot = t0 + std::time::Duration::from_secs_f64(k as f64 * p / 1000.0);
                    while Instant::now() < slot {
                        std::thread::sleep(std::time::Duration::from_micros(50));
                    }
                    slot
                }
                None => Instant::now(),
            };
            let mut a = src
                .gpus
                .single_renderer(&src.node)
                .expect("source renderer");
            let a: &mut GlesRenderer = a.as_mut();
            let mut fb = a.bind(&mut src_buf).expect("bind source");
            let mut frame = a.render(&mut fb, size, Transform::Normal).expect("render");
            draw_load(&mut frame, size, load).expect("load");
            draw_pattern_v(&mut frame, size, (k % 256) as u8).expect("draw");
            // not waited for: the read back below is ordered after the drawing
            let _drawn = frame.finish().expect("finish");
            // the first frame goes whole, later ones only what changed
            let rect = if k == 0 { region } else { damage };
            let mapping = a
                .copy_framebuffer(&fb, rect, Fourcc::Argb8888)
                .expect("read back");
            fresh = Some((k, start, mapping, rect));
        }
        // take frame k-1 (or, without overlap, frame k) the rest of the way
        if let Some(f) = fresh {
            pending.push_back(f);
        }
        let job = if pending.len() >= depth || (k >= frames && !pending.is_empty()) {
            pending.pop_front()
        } else {
            None
        };
        let Some((j, start, mapping, rect)) = job else {
            continue;
        };
        let mut a = src
            .gpus
            .single_renderer(&src.node)
            .expect("source renderer");
        let a: &mut GlesRenderer = a.as_mut();
        let mut b = dst
            .gpus
            .single_renderer(&dst.node)
            .expect("destination renderer");
        let b: &mut GlesRenderer = b.as_mut();
        let bytes = a.map_texture(&mapping).expect("map");
        let texture = b
            .import_memory(bytes, Fourcc::Argb8888, rect.size, false)
            .expect("upload");
        let mut fb = b.bind(&mut dst_buf).expect("bind destination");
        let mut frame = b.render(&mut fb, size, Transform::Normal).expect("render");
        // the picture is opaque and covers its rectangle; the rest of the screen buffer keeps the last picture
        let covered = Rectangle::<i32, Physical>::from_size((rect.size.w, rect.size.h).into());
        frame
            .render_texture_at(
                &texture,
                Point::from((rect.loc.x, rect.loc.y)),
                1,
                Scale::from(1.0),
                Transform::Normal,
                &[covered],
                &[],
                1.0,
            )
            .expect("draw texture");
        let sync = frame.finish().expect("finish");
        if depth == 1 {
            sync.wait().expect("wait");
        }
        tx.send((j, start, sync)).expect("send");
    }
    drop(tx);
    let ends = waiter.join().expect("waiter thread");
    assert_eq!(ends.len(), frames, "every frame must end");
    let last = u8::try_from((frames - 1) % 256).expect("fits");
    let bytes = read_screen(&mut dst, &mut dst_buf).unwrap_or_else(|e| panic!("{e}"));
    check_sized_v(&bytes, SCREEN.0, SCREEN.1, last)
        .unwrap_or_else(|e| panic!("last frame wrong: {e}"));

    let secs = |a: Instant, b: Instant| b.duration_since(a).as_secs_f64() * 1000.0;
    let mut ends = ends;
    ends.sort_by_key(|e| e.0);
    let delays: Vec<f64> = ends[WARM_UP..]
        .iter()
        .map(|(_, start, end)| secs(*start, *end))
        .collect();
    let periods: Vec<f64> = (WARM_UP..frames)
        .map(|i| secs(ends[i - 1].2, ends[i].2))
        .collect();
    let total = secs(ends[WARM_UP - 1].2, ends[frames - 1].2);
    println!(
        "PIPE NVIDIA to Intel, {}, NVIDIA load {}, {area_percent}% of the screen changes{}: {:.0} frames a second",
        match depth {
            1 => "one at a time",
            2 => "overlapped",
            _ => "overlapped, spare buffer",
        },
        load_ms.map_or("none".to_string(), |ms| format!(
            "about {ms} ms ({load} passes)"
        )),
        pace_ms.map_or(String::new(), |p| format!(", started every {p} ms")),
        TIMED as f64 * 1000.0 / total
    );
    if let Some(p) = pace_ms {
        let late = |frames: f64| {
            delays.iter().filter(|d| **d > frames * p).count() as f64 * 100.0 / delays.len() as f64
        };
        println!(
            "PIPE   later than one frame period: {:.1}%, later than two: {:.1}%",
            late(1.0),
            late(2.0)
        );
    }
    println!("PIPE   time between frames: {}", summary(&periods));
    println!(
        "PIPE   delay (frame start to finished on Intel): {}",
        summary(&delays)
    );
}

#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn pipeline_nvidia_to_intel_one_at_a_time() {
    pipeline_nvidia_to_intel(1, None, 100, None);
}

#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn pipeline_nvidia_to_intel_overlapped() {
    pipeline_nvidia_to_intel(2, None, 100, None);
}

#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn pipeline_load3_one_at_a_time() {
    pipeline_nvidia_to_intel(1, Some(3.0), 100, None);
}

#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn pipeline_load3_overlapped() {
    pipeline_nvidia_to_intel(2, Some(3.0), 100, None);
}

#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn pipeline_load5_one_at_a_time() {
    pipeline_nvidia_to_intel(1, Some(5.0), 100, None);
}

#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn pipeline_load5_overlapped() {
    pipeline_nvidia_to_intel(2, Some(5.0), 100, None);
}

/// Passes of see-through full-screen drawing that stand in for a game's work. The pattern that follows covers every
/// pixel, so the picture stays exact.
fn draw_load<F: Frame>(
    frame: &mut F,
    size: Size<i32, Physical>,
    passes: u32,
) -> Result<(), F::Error> {
    let full = Rectangle::from_size(size);
    for _ in 0..passes {
        frame.draw_solid(full, &[full], Color32F::new(0.0, 0.0, 0.0, 0.02))?;
    }
    Ok(())
}

/// How many passes make drawing on this card take about `target_ms` (drawn and waited for), found by trying.
fn calibrate_load(card: &mut Card, buffer: &mut Dmabuf, target_ms: f64) -> u32 {
    let size: Size<i32, Physical> = SCREEN.into();
    let mut passes = 50_u32;
    let mut got = 0.0;
    for _ in 0..8 {
        let mut total = 0.0;
        for _ in 0..20 {
            let mut r = card.gpus.single_renderer(&card.node).expect("renderer");
            let gles: &mut GlesRenderer = r.as_mut();
            let mut fb = gles.bind(buffer).expect("bind");
            let mut frame = gles
                .render(&mut fb, size, Transform::Normal)
                .expect("render");
            let start = Instant::now();
            draw_load(&mut frame, size, passes).expect("load");
            draw_pattern(&mut frame, size).expect("draw");
            frame.finish().expect("finish").wait().expect("wait");
            total += ms_since(start);
        }
        got = total / 20.0;
        if (got - target_ms).abs() < 0.1 {
            break;
        }
        passes = (f64::from(passes) * target_ms / got)
            .round()
            .clamp(1.0, 100_000.0) as u32;
    }
    println!(
        "LOAD asked for about {target_ms} ms of drawing on NVIDIA: {passes} passes take {got:.2} ms"
    );
    passes
}

/// Tests for a screen where only part changes: no load, 25, 5 and 1 percent of the screen.
macro_rules! damage_tests {
    ($($name:ident: $overlap:expr, $percent:expr;)*) => {$(
        #[test]
        #[ignore = "touches both GPUs through their render nodes"]
        fn $name() {
            pipeline_nvidia_to_intel(if $overlap { 2 } else { 1 }, None, $percent, None);
        }
    )*};
}

damage_tests! {
    pipeline_area25_one_at_a_time: false, 25;
    pipeline_area25_overlapped: true, 25;
    pipeline_area5_one_at_a_time: false, 5;
    pipeline_area5_overlapped: true, 5;
    pipeline_area1_one_at_a_time: false, 1;
    pipeline_area1_overlapped: true, 1;
}

/// Smithay's own copy with only part of the screen changing: the first frame is whole, later ones draw (and report as
/// changed) only a centred rectangle of `percent` of the screen.
fn smithay_damaged(draws: Vendor, shows: Vendor, percent: u32) {
    let mut render = card_of(draws);
    let mut target = card_of(shows);
    let mut buffer = screen_buffer(&mut target);
    let size: Size<i32, Physical> = SCREEN.into();
    let side = (f64::from(percent) / 100.0).sqrt();
    let (dw, dh) = (
        ((f64::from(SCREEN.0) * side) as i32 / 2 * 2).max(32),
        ((f64::from(SCREEN.1) * side) as i32 / 2 * 2).max(32),
    );
    let rect = Rectangle::<i32, Physical>::new(
        ((SCREEN.0 - dw) / 2, (SCREEN.1 - dh) / 2).into(),
        (dw, dh).into(),
    );
    let mut gpus: GpuManager<GbmGlesBackend<GlesRenderer, DrmDeviceFd>> =
        GpuManager::new(GbmGlesBackend::default()).unwrap_or_else(|e| panic!("GpuManager: {e:?}"));
    for card in [&mut render, &mut target] {
        gpus.as_mut()
            .add_node(card.node, card.gbm.clone())
            .unwrap_or_else(|e| panic!("add_node: {e:?}"));
    }
    let mut k = 0_usize;
    let last_v = std::cell::Cell::new(0_u8);
    let mut frame = |k: usize| -> Result<(), String> {
        let mut mr = gpus
            .renderer(&render.node, &target.node, Fourcc::Argb8888)
            .map_err(|e| format!("multi renderer: {e:?}"))?;
        let mut fb = mr.bind(&mut buffer).map_err(|e| format!("bind: {e:?}"))?;
        let mut frame = mr
            .render(&mut fb, size, Transform::Normal)
            .map_err(|e| format!("render: {e:?}"))?;
        let v = (k % 256) as u8;
        last_v.set(v);
        if k == 0 {
            draw_pattern_v(&mut frame, size, v).map_err(|e| format!("draw: {e:?}"))?;
        } else {
            let colour = Color32F::new(1.0, f32::from(v) / 255.0, 1.0, 1.0);
            frame
                .clear(Color32F::BLACK, &[rect])
                .map_err(|e| format!("clear: {e:?}"))?;
            frame
                .draw_solid(rect, &[Rectangle::from_size(rect.size)], colour)
                .map_err(|e| format!("draw: {e:?}"))?;
        }
        let sync = frame.finish().map_err(|e| format!("finish: {e:?}"))?;
        sync.wait().map_err(|e| format!("wait: {e:?}"))
    };
    time(
        &format!("Smithay {draws:?} draws, {shows:?} shows, {percent}% changes"),
        || {
            let r = frame(k);
            k += 1;
            r
        },
    );
    let bytes = read_screen(&mut target, &mut buffer).unwrap_or_else(|e| panic!("{e}"));
    let at = |x: i32, y: i32| {
        let i = ((y * SCREEN.0 + x) * 4) as usize;
        [bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]
    };
    let v = last_v.get();
    assert_eq!(
        at(SCREEN.0 / 2, SCREEN.1 / 2),
        [255, v, 255, 255],
        "inside the changed part"
    );
    if percent == 100 {
        assert_eq!(at(2, 2), [255, v, 255, 255], "the whole screen changed");
    } else {
        assert_eq!(
            at(2, 2),
            [0, 0, 255, 255],
            "red corner kept from the first frame"
        );
        assert_eq!(
            at(SCREEN.0 - 3, SCREEN.1 - 3),
            [255, 255, 255, 255],
            "white corner kept"
        );
    }
}

macro_rules! smithay_damage_tests {
    ($($name:ident: $draws:expr, $shows:expr, $percent:expr;)*) => {$(
        #[test]
        #[ignore = "touches both GPUs through their render nodes"]
        fn $name() {
            smithay_damaged($draws, $shows, $percent);
        }
    )*};
}

smithay_damage_tests! {
    smithay_damage100_nvidia_to_intel: Vendor::Nvidia, Vendor::Intel, 100;
    smithay_damage25_nvidia_to_intel: Vendor::Nvidia, Vendor::Intel, 25;
    smithay_damage5_nvidia_to_intel: Vendor::Nvidia, Vendor::Intel, 5;
    smithay_damage1_nvidia_to_intel: Vendor::Nvidia, Vendor::Intel, 1;
    smithay_damage25_intel_to_nvidia: Vendor::Intel, Vendor::Nvidia, 25;
    smithay_damage5_intel_to_nvidia: Vendor::Intel, Vendor::Nvidia, 5;
}

// ---------- step 3: sharing without going through memory ----------

/// Intel makes the buffer (every layout it can draw into), NVIDIA draws the pattern into it, then Intel imports it and
/// draws it into a buffer of its own. Both pictures are checked pixel by pixel.
#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn nvidia_draws_into_an_intel_buffer() {
    let mut intel = card_of(Vendor::Intel);
    let mut nvidia = card_of(Vendor::Nvidia);
    let modifiers = intel.renderable().unwrap_or_else(|e| panic!("{e}"));
    let mut worked = 0;
    println!("Intel makes the buffer, NVIDIA draws into it:");
    for m in &modifiers {
        let result = (|| -> Result<(), String> {
            let mut buf = alloc(&intel.gbm, &[*m])?;
            {
                let mut r = nvidia
                    .gpus
                    .single_renderer(&nvidia.node)
                    .map_err(|e| format!("NVIDIA renderer: {e:?}"))?;
                let gles: &mut GlesRenderer = r.as_mut();
                let bytes = draw_and_read(gles, &mut buf).map_err(|e| format!("NVIDIA: {e}"))?;
                check_pixels(&bytes).map_err(|e| format!("NVIDIA's own read back: {e}"))?;
            }
            zero_copy_once(&buf, &mut intel).map_err(|e| format!("Intel showing it: {e}"))
        })();
        match result {
            Ok(()) => {
                worked += 1;
                println!("  {m:?}: OK, exact picture on both");
            }
            Err(e) => println!("  {m:?}: FAILED: {e}"),
        }
    }
    println!("  {worked} of {} layouts work this way", modifiers.len());
    assert!(worked > 0, "NVIDIA cannot draw into any buffer Intel makes");
}

/// NVIDIA's pixels written straight into a Linear buffer that Intel made and the processor has mapped: no upload and no
/// drawing on Intel (it could show the buffer as it is). The stages are timed one by one.
#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn nvidia_to_a_mapped_intel_buffer() {
    let mut src = card_of(Vendor::Nvidia);
    let intel = card_of(Vendor::Intel);
    let mut src_buf = screen_buffer(&mut src);
    let size: Size<i32, Physical> = SCREEN.into();
    let region = Rectangle::<i32, BufferCoords>::from_size(SCREEN.into());
    let (w, h) = (SCREEN.0 as usize, SCREEN.1 as usize);
    let mut allocator = GbmAllocator::new(
        intel.gbm.clone(),
        GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
    );
    let mut shown = allocator
        .create_buffer(
            SCREEN.0 as u32,
            SCREEN.1 as u32,
            Fourcc::Argb8888,
            &[Modifier::Linear],
        )
        .unwrap_or_else(|e| panic!("Intel cannot make a Linear buffer: {e}"));
    let mut k = 0_usize;
    time_stages(
        "NVIDIA to a mapped Intel Linear buffer",
        [
            "draw (NVIDIA)",
            "ask for the pixels",
            "wait for the pixels",
            "write into the Intel buffer",
        ],
        || {
            let mut a = src
                .gpus
                .single_renderer(&src.node)
                .map_err(|e| format!("source renderer: {e:?}"))?;
            let a: &mut GlesRenderer = a.as_mut();
            let t = Instant::now();
            let mut fb = a.bind(&mut src_buf).map_err(|e| format!("bind: {e:?}"))?;
            let mut frame = a
                .render(&mut fb, size, Transform::Normal)
                .map_err(|e| format!("render: {e:?}"))?;
            draw_pattern_v(&mut frame, size, (k % 256) as u8)
                .map_err(|e| format!("draw: {e:?}"))?;
            k += 1;
            paint_end(frame)?;
            let draw = ms_since(t);
            let t = Instant::now();
            let mapping = a
                .copy_framebuffer(&fb, region, Fourcc::Argb8888)
                .map_err(|e| format!("read back: {e:?}"))?;
            let ask = ms_since(t);
            let t = Instant::now();
            let bytes = a.map_texture(&mapping).map_err(|e| format!("map: {e:?}"))?;
            let wait = ms_since(t);
            let t = Instant::now();
            shown
                .map_mut(0, 0, w as u32, h as u32, |m| {
                    let stride = m.stride() as usize;
                    let out = m.buffer_mut();
                    for y in 0..h {
                        out[y * stride..y * stride + w * 4]
                            .copy_from_slice(&bytes[y * w * 4..(y + 1) * w * 4]);
                    }
                })
                .map_err(|e| format!("map the Intel buffer: {e}"))?;
            Ok([draw, ask, wait, ms_since(t)])
        },
    );
    // read the Intel buffer back through the mapping and compare it with the last picture
    let last = u8::try_from((k - 1) % 256).expect("fits");
    let mut seen = vec![0_u8; w * h * 4];
    shown
        .map(0, 0, w as u32, h as u32, |m| {
            let stride = m.stride() as usize;
            let from = m.buffer();
            for y in 0..h {
                seen[y * w * 4..(y + 1) * w * 4]
                    .copy_from_slice(&from[y * stride..y * stride + w * 4]);
            }
        })
        .unwrap_or_else(|e| panic!("map the Intel buffer to read: {e}"));
    check_sized_v(&seen, SCREEN.0, SCREEN.1, last)
        .unwrap_or_else(|e| panic!("the Intel buffer holds a wrong picture: {e}"));
}

/// Finishes a frame and waits for it.
fn paint_end<F: Frame>(frame: F) -> Result<(), String> {
    let sync = frame.finish().map_err(|e| format!("finish: {e:?}"))?;
    sync.wait().map_err(|e| format!("wait: {e:?}"))
}

/// Frames started on a 165 Hz schedule (6.06 ms), with a NVIDIA load, and 1, 2 or 3 frames in flight.
macro_rules! paced_tests {
    ($($name:ident: $depth:expr, $load:expr;)*) => {$(
        #[test]
        #[ignore = "touches both GPUs through their render nodes"]
        fn $name() {
            pipeline_nvidia_to_intel($depth, $load, 100, Some(BUDGET));
        }
    )*};
}

paced_tests! {
    paced_noload_depth1: 1, None;
    paced_noload_depth2: 2, None;
    paced_noload_depth3: 3, None;
    paced_load3_depth1: 1, Some(3.0);
    paced_load3_depth2: 2, Some(3.0);
    paced_load3_depth3: 3, Some(3.0);
    paced_load5_depth1: 1, Some(5.0);
    paced_load5_depth2: 2, Some(5.0);
    paced_load5_depth3: 3, Some(5.0);
}

// ---------- step 3 again: NVIDIA copies into an Intel buffer on its own side (OpenGL, test-only unsafe) ----------

/// Texture targets to try for the picture NVIDIA made and for the buffer Intel made, imported on NVIDIA.
const COPY_TARGETS: [(&str, u32); 2] = [
    ("2D", zohara_gl_probe::TEXTURE_2D),
    ("external", zohara_gl_probe::TEXTURE_EXTERNAL),
];

/// NVIDIA draws a picture into a buffer of its own; Intel makes a buffer (every layout it can draw into); NVIDIA copies
/// the picture into Intel's buffer with `glCopyImageSubData` (both imported on NVIDIA as textures); Intel then imports
/// the buffer and draws it. Every combination of texture targets is tried; the pictures are checked pixel by pixel.
#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn nvidia_copies_into_an_intel_buffer() {
    let mut nvidia = card_of(Vendor::Nvidia);
    let mut intel = card_of(Vendor::Intel);
    let (src_buf, _) = nvidia.picture().unwrap_or_else(|e| panic!("{e}"));
    let mut worked = 0;
    println!(
        "NVIDIA copies its picture into a buffer Intel made, on its own side (glCopyImageSubData):"
    );
    for m in intel.renderable().unwrap_or_else(|e| panic!("{e}")) {
        let dst_buf = match alloc(&intel.gbm, &[m]) {
            Ok(b) => b,
            Err(e) => {
                println!("  {m:?}: Intel cannot make it: {e}");
                continue;
            }
        };
        let mut r = nvidia
            .gpus
            .single_renderer(&nvidia.node)
            .unwrap_or_else(|e| panic!("NVIDIA renderer: {e:?}"));
        let gles: &mut GlesRenderer = r.as_mut();
        let (src_tex, dst_tex) = match (
            gles.import_dmabuf(&src_buf, None),
            gles.import_dmabuf(&dst_buf, None),
        ) {
            (Ok(a), Ok(b)) => (a, b),
            (Ok(_), Err(e)) => {
                println!("  {m:?}: NVIDIA cannot import Intel's buffer as a texture: {e:?}");
                continue;
            }
            (Err(e), _) => panic!("NVIDIA cannot import its own picture: {e:?}"),
        };
        let mut ok_with = None;
        let mut codes = Vec::new();
        for (src_name, src_target) in COPY_TARGETS {
            for (dst_name, dst_target) in COPY_TARGETS {
                let done = gles
                    .with_context(|gl| {
                        zohara_gl_probe::copy_image(
                            gl,
                            (src_tex.tex_id(), src_target),
                            (dst_tex.tex_id(), dst_target),
                            W,
                            H,
                        )
                    })
                    .unwrap_or_else(|e| panic!("OpenGL context: {e:?}"));
                match done {
                    Ok(()) => {
                        ok_with.get_or_insert((src_name, dst_name));
                    }
                    Err(code) => codes.push(format!("{src_name}->{dst_name}: error 0x{code:x}")),
                }
            }
        }
        drop(r);
        match ok_with {
            None => println!("  {m:?}: no copy accepted ({})", codes.join(", ")),
            Some((a, b)) => {
                // the picture must really be there: Intel imports its buffer and draws it
                match zero_copy_once(&dst_buf, &mut intel) {
                    Ok(()) => {
                        worked += 1;
                        println!(
                            "  {m:?}: OK, exact picture on Intel (copy accepted as {a} -> {b})"
                        );
                    }
                    Err(e) => println!("  {m:?}: copy accepted as {a} -> {b}, but: {e}"),
                }
            }
        }
    }
    println!("  {worked} layouts work this way");
    assert!(
        worked > 0,
        "no copy by NVIDIA into an Intel buffer gave the right picture"
    );
}

// ---------- explicit sync between the cards ----------

/// This vendor's render node, with nothing set up on it.
fn device_of(vendor: Vendor) -> DrmDeviceFd {
    let path = node_for(vendor);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap_or_else(|e| panic!("cannot open {}: {e}", path.display()));
    DrmDeviceFd::new(DeviceFd::from(OwnedFd::from(file)))
}

/// A program draws on `draws` and says so on a timeline; the compositor waits for it, and gives the picture back, on
/// `waits` (`explicit_sync.rs`). Checks that a point signalled on one card is seen on the other, both ways, and that the
/// file the event loop watches becomes readable then and not before.
fn explicit_sync_across(draws: Vendor, waits: Vendor) {
    use smithay::{
        reexports::{
            drm::control::Device as _,
            rustix::event::{EventfdFlags, PollFd, PollFlags, Timespec, eventfd, poll},
        },
        wayland::drm_syncobj::{DrmTimeline, supports_syncobj_eventfd},
    };
    use std::os::fd::AsFd;

    let (program, ours) = (device_of(draws), device_of(waits));
    assert!(supports_syncobj_eventfd(&ours), "{waits:?} cannot signal a file: explicit sync is not offered there");
    let timeline = program.create_syncobj(false).expect("a timeline");
    let shared = program.syncobj_to_fd(timeline, false).expect("a file for the timeline");
    let handle = ours.fd_to_syncobj(shared.as_fd(), false).expect("the timeline on the other card");
    let seen = DrmTimeline::new(&ours, shared).expect("the timeline as the compositor takes it");

    let file = eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK).expect("eventfd");
    ours.syncobj_eventfd(handle, 1, file.as_fd(), false).expect("watching the point");
    let readable = |ms: i64| {
        let wait = Timespec { tv_sec: 0, tv_nsec: ms * 1_000_000 };
        poll(&mut [PollFd::new(&file, PollFlags::IN)], Some(&wait)).expect("poll") == 1
    };
    assert!(!readable(50), "the point is not signalled yet");
    program.syncobj_timeline_signal(&[timeline], &[1]).expect("signal");
    assert!(readable(500), "the point signalled on {draws:?} was not seen on {waits:?}");
    assert_eq!(seen.query_signalled_point().expect("query"), 1);

    ours.syncobj_timeline_signal(&[handle], &[2]).expect("signal back");
    let mut points = [0];
    program.syncobj_timeline_query(&[timeline], &mut points, false).expect("query back");
    assert_eq!(points, [2], "the release signalled on {waits:?} was not seen on {draws:?}");
}

#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn explicit_sync_nvidia_to_intel() {
    explicit_sync_across(Vendor::Nvidia, Vendor::Intel);
}

#[test]
#[ignore = "touches both GPUs through their render nodes"]
fn explicit_sync_intel_to_nvidia() {
    explicit_sync_across(Vendor::Intel, Vendor::Nvidia);
}
