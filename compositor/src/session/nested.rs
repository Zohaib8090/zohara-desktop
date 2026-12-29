// Parts adapted from Smithay's smallvil and anvil examples (https://github.com/Smithay/smithay, rev 840be4e6).
// MIT licence, (c) 2017 Victor Berger and Victoria Brekenfeld. See THIRD-PARTY-LICENSES.md.
//! The compositor inside a window on another desktop: a way to try it without leaving the one you are in.

use smithay::{
    backend::{
        renderer::{damage::OutputDamageTracker, gles::GlesRenderer},
        winit::{self, WinitEvent},
    },
    output::{Mode, Output, PhysicalProperties, Scale, Subpixel},
    reexports::calloop::EventLoop,
    utils::Transform,
    wayland::presentation::Refresh,
};

use crate::{
    frame_timing::{Shown, Timing},
    render,
    state::State,
};

pub fn init(event_loop: &mut EventLoop<'static, State>, state: &mut State) -> Result<(), Box<dyn std::error::Error>> {
    let (mut backend, winit_source) = winit::init::<GlesRenderer>().map_err(|e| format!("could not open a window: {e}"))?;
    let mode = Mode { size: backend.window_size(), refresh: 60_000 };
    let output = Output::new(
        "nested".into(),
        PhysicalProperties { size: (0, 0).into(), subpixel: Subpixel::Unknown, make: "Zohara".into(), model: "Window".into(), serial_number: "0".into() },
    );
    let _global = output.create_global::<State>(&state.display_handle);
    // the window's picture comes out upside down unless the output says so
    output.change_current_state(Some(mode), Some(Transform::Flipped180), Some(Scale::Fractional(backend.scale_factor())), Some((0, 0).into()));
    output.set_preferred(mode);
    state.space.map_output(&output, (0, 0));
    let mut damage_tracker = OutputDamageTracker::from_output(&output);
    let start = state.bounds();
    state.pointer_location = (start.loc.x as f64 + start.size.w as f64 / 2.0, start.loc.y as f64 + start.size.h as f64 / 2.0).into();

    event_loop.handle().insert_source(winit_source, move |event, _, state| match event {
        WinitEvent::Resized { size, scale_factor } => {
            output.change_current_state(Some(Mode { size, refresh: 60_000 }), None, Some(Scale::Fractional(scale_factor)), None);
            smithay::desktop::layer_map_for_output(&output).arrange();
        }
        WinitEvent::Input(event) => state.process_input_event(event),
        WinitEvent::Redraw => {
            let age = backend.buffer_age().unwrap_or(0);
            let mut timing = Timing::default();
            let damage = {
                let Ok((renderer, mut framebuffer)) = backend.bind() else { return };
                let filter = state.colour_filter.get();
                let elements = if filter == crate::colour::Filter::Off {
                    render::elements(renderer, state, &output, true)
                } else {
                    render::filter::or_plain(renderer, state, &output, filter)
                };
                match damage_tracker.render_output(renderer, &mut framebuffer, age, &elements, render::background(state)) {
                    Ok(result) => {
                        let whole = elements.iter().any(|e| matches!(e, render::Elements::Filtered(_)));
                        timing = state.take_timing(&output, &result.states, whole);
                        result.damage.cloned()
                    }
                    Err(e) => {
                        eprintln!("zohara-session: drawing failed: {e}");
                        None
                    }
                }
            };
            if let Some(damage) = damage {
                if let Err(e) = backend.submit(Some(&damage)) {
                    eprintln!("zohara-session: could not show the picture: {e}");
                }
            }
            // when the other desktop shows the window is not known
            timing.answer(&output, Shown::now(state.now(), 0, Refresh::Unknown));
            state.lock_shown_on(&output);
            state.send_frames(&output);
            backend.window().request_redraw();
        }
        WinitEvent::CloseRequested => state.loop_signal.stop(),
        _ => {}
    })?;
    Ok(())
}
