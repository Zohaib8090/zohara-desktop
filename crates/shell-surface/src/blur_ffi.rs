//! FFI bridge from `gdk4-wayland` raw Wayland pointers to `wayland-client`
//! for attaching `org_kde_kwin_blur` to a GTK4 layer-shell surface.

#![allow(unsafe_code)]

use std::ffi::c_void;

use wayland_backend::client::ObjectId;
use wayland_backend::sys::client::Backend;
use wayland_client::protocol::{wl_registry, wl_surface};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols_plasma::blur::client::{org_kde_kwin_blur, org_kde_kwin_blur_manager};

struct BlurState {
    blur_manager: Option<org_kde_kwin_blur_manager::OrgKdeKwinBlurManager>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for BlurState {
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
            && interface == org_kde_kwin_blur_manager::OrgKdeKwinBlurManager::interface().name
        {
            let mgr = registry.bind::<org_kde_kwin_blur_manager::OrgKdeKwinBlurManager, _, _>(
                name,
                version.min(1),
                qh,
                (),
            );
            state.blur_manager = Some(mgr);
        }
    }
}

impl Dispatch<org_kde_kwin_blur_manager::OrgKdeKwinBlurManager, ()> for BlurState {
    fn event(
        _: &mut Self,
        _: &org_kde_kwin_blur_manager::OrgKdeKwinBlurManager,
        _: org_kde_kwin_blur_manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<org_kde_kwin_blur::OrgKdeKwinBlur, ()> for BlurState {
    fn event(
        _: &mut Self,
        _: &org_kde_kwin_blur::OrgKdeKwinBlur,
        _: org_kde_kwin_blur::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// Request KWin background blur for the entire `wl_surface` using a foreign
/// `wl_display` and `wl_surface` pointer owned by GDK.
///
/// # Safety
/// `wl_display_ptr` must be a valid `*mut wl_display` and `wl_surface_ptr` must
/// be a valid `*mut wl_surface` belonging to that display, both remaining alive
/// for the duration of this call.
pub(crate) unsafe fn enable_kwin_blur(
    wl_display_ptr: *mut c_void,
    wl_surface_ptr: *mut c_void,
) -> Result<(), String> {
    if wl_display_ptr.is_null() || wl_surface_ptr.is_null() {
        return Err("null Wayland pointer from GDK".to_owned());
    }

    // SAFETY: Caller guarantees `wl_display_ptr` is a valid foreign `wl_display`.
    let backend = unsafe { Backend::from_foreign_display(wl_display_ptr.cast()) };
    let conn = Connection::from_backend(backend);

    // SAFETY: Caller guarantees `wl_surface_ptr` is a valid `wl_surface` on `wl_display_ptr`.
    let surface_id =
        unsafe { ObjectId::from_ptr(wl_surface::WlSurface::interface(), wl_surface_ptr.cast()) }
            .map_err(|e| format!("ObjectId::from_ptr failed: {e}"))?;

    let wl_surface = wl_surface::WlSurface::from_id(&conn, surface_id)
        .map_err(|e| format!("WlSurface::from_id failed: {e}"))?;

    let mut queue = conn.new_event_queue();
    let qh = queue.handle();
    let mut state = BlurState { blur_manager: None };

    let display = conn.display();
    let _registry = display.get_registry(&qh, ());
    queue
        .roundtrip(&mut state)
        .map_err(|e| format!("Wayland roundtrip failed: {e}"))?;

    let Some(mgr) = state.blur_manager.as_ref() else {
        return Err("compositor does not expose org_kde_kwin_blur_manager".to_owned());
    };

    let blur = mgr.create(&wl_surface, &qh, ());
    blur.set_region(None);
    blur.commit();
    conn.flush()
        .map_err(|e| format!("Wayland flush failed: {e}"))?;

    Ok(())
}
