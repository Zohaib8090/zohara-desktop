//! Our own headless backend for `zohara-compositor`.
//!
//! Smithay does not ship a headless backend, so this module provides a virtual
//! output and a periodic frame-tick source on the `calloop` event loop.

use std::time::Duration;

use smithay::{
    output::{Mode as OutputMode, Output, PhysicalProperties, Subpixel},
    reexports::{
        calloop::{
            LoopHandle,
            timer::{TimeoutAction, Timer},
        },
        wayland_server::{DisplayHandle, GlobalDispatch, protocol::wl_output::WlOutput},
    },
    utils::Transform,
    wayland::output::WlOutputData,
};

/// Virtual headless output configuration.
pub struct HeadlessBackend {
    pub _output: Output,
}

impl HeadlessBackend {
    /// Create a virtual `Headless-0` output (1280x720@60Hz) and register its global.
    pub fn init<D>(display: &DisplayHandle, loop_handle: &LoopHandle<'_, D>) -> Result<Self, String>
    where
        D: 'static + HeadlessTick + GlobalDispatch<WlOutput, WlOutputData>,
    {
        let output = Output::new(
            "Headless-0".to_owned(),
            PhysicalProperties {
                size: (0, 0).into(),
                subpixel: Subpixel::Unknown,
                make: "Zohara".to_owned(),
                model: "Headless".to_owned(),
                serial_number: "0001".to_owned(),
            },
        );
        let mode = OutputMode {
            size: (1280, 720).into(),
            refresh: 60_000,
        };
        output.change_current_state(
            Some(mode),
            Some(Transform::Normal),
            Some(smithay::output::Scale::Integer(1)),
            Some((0, 0).into()),
        );
        output.set_preferred(mode);
        output.create_global::<D>(display);

        // 60 Hz frame/flush tick for headless mode.
        let timer = Timer::from_duration(Duration::from_millis(16));
        loop_handle
            .insert_source(timer, |_, _, state| {
                state.on_headless_tick();
                TimeoutAction::ToDuration(Duration::from_millis(16))
            })
            .map_err(|e| format!("insert headless timer: {e}"))?;

        Ok(Self { _output: output })
    }
}

/// Hook invoked on each headless frame tick.
pub trait HeadlessTick {
    fn on_headless_tick(&mut self);
}
