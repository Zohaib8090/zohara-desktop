//! Screen power programs (`wlopm`, `swayidle`): `wlr-output-power-management`. A program turns a screen off and on. Any
//! key or pointer movement brings back every screen that a program turned off, and so does a lock. The idle screen-off
//! keeps its own rule: it is reported as off too, and a program's "on" does not light a screen the idle timer darkened
//! until someone is there. One program holds a screen's power at a time; another asking for it is told `failed`.

use smithay::{
    output::Output,
    reexports::{
        wayland_protocols_wlr::output_power_management::v1::server::{
            zwlr_output_power_manager_v1::{self as manager, ZwlrOutputPowerManagerV1},
            zwlr_output_power_v1::{self as power, Mode, ZwlrOutputPowerV1},
        },
        wayland_server::{Client, DataInit, DisplayHandle, New, Resource, backend::ClientId, protocol::wl_output::WlOutput},
    },
};
use smithay::wayland::{Dispatch2, GlobalDispatch2};

use crate::state::State;

/// A power object of a program, and the mode it was last told.
pub struct Entry<O = ZwlrOutputPowerV1> {
    name: String,
    object: O,
    off: bool,
}

/// Takes out the objects of a screen.
#[cfg(any(feature = "drm", test))]
fn take_of<O>(entries: &mut Vec<Entry<O>>, name: &str) -> Vec<O> {
    let (gone, rest): (Vec<_>, Vec<_>) = std::mem::take(entries).into_iter().partition(|e| e.name == name);
    *entries = rest;
    gone.into_iter().map(|e| e.object).collect()
}

#[derive(Default)]
pub struct Power {
    /// The screens (by output name) a program turned off. They come on again at a key, a movement or a lock.
    pub off: std::collections::BTreeSet<String>,
    objects: Vec<Entry>,
}

impl Power {
    pub fn new(dh: &DisplayHandle) -> Self {
        dh.create_global::<State, ZwlrOutputPowerManagerV1, _>(1, PowerGlobal);
        Self::default()
    }

    /// The screen is gone (unplugged, disabled or now a mirror): its object is told `failed`, and it is not off any more.
    #[cfg(feature = "drm")]
    pub fn forget(&mut self, name: &str) {
        self.off.remove(name);
        for object in take_of(&mut self.objects, name) {
            object.failed();
        }
    }
}

/// The mode a screen reports: off when a program turned it off or the idle timer did.
pub fn reported_off(program_off: bool, idle_off: bool) -> bool {
    program_off || idle_off
}

#[derive(Debug)]
pub struct PowerManagerData;

/// The power object: the output it controls, or none when it was refused at once.
#[derive(Debug)]
pub struct PowerData {
    name: Option<String>,
}

struct PowerGlobal;

impl GlobalDispatch2<ZwlrOutputPowerManagerV1, State> for PowerGlobal {
    fn bind(&self, _state: &mut State, _dh: &DisplayHandle, _client: &Client, resource: New<ZwlrOutputPowerManagerV1>, data_init: &mut DataInit<'_, State>) {
        data_init.init(resource, PowerManagerData);
    }

    // Any program of the session may do this (not one through the X11 satellite): it shows nothing to anybody, and a key
    // or a movement always brings the picture back.
    fn can_view(&self, client: &Client) -> bool {
        crate::x11::may_use(client)
    }
}

impl Dispatch2<ZwlrOutputPowerManagerV1, State> for PowerManagerData {
    fn request(&self, state: &mut State, _client: &Client, _resource: &ZwlrOutputPowerManagerV1, request: manager::Request, _dh: &DisplayHandle, data_init: &mut DataInit<'_, State>) {
        if let manager::Request::GetOutputPower { id, output } = request {
            state.get_output_power(id, &output, data_init);
        }
    }
}

impl Dispatch2<ZwlrOutputPowerV1, State> for PowerData {
    fn request(&self, state: &mut State, _client: &Client, resource: &ZwlrOutputPowerV1, request: power::Request, _dh: &DisplayHandle, _data_init: &mut DataInit<'_, State>) {
        if let power::Request::SetMode { mode } = request {
            let Some(name) = self.name.clone() else { return };
            // one that was told `failed` does nothing any more
            if !state.power.objects.iter().any(|e| e.object == *resource) {
                return;
            }
            let wanted = match mode.into_result() {
                Ok(Mode::On) => true,
                Ok(Mode::Off) => false,
                // a mode the protocol does not know (the enum may grow)
                _ => {
                    resource.post_error(power::Error::InvalidMode, "this power mode does not exist");
                    return;
                }
            };
            state.set_power_named(&name, wanted);
        }
    }

    fn destroyed(&self, state: &mut State, _client: ClientId, resource: &ZwlrOutputPowerV1) {
        state.power.objects.retain(|e| e.object != *resource);
    }
}

impl State {
    /// A program asks for the power of an output. It gets the object, or `failed` when the output is not one of ours,
    /// or another program holds its power already.
    fn get_output_power(&mut self, id: New<ZwlrOutputPowerV1>, output: &WlOutput, data_init: &mut DataInit<'_, State>) {
        let name = Output::from_resource(output).filter(|o| self.space.outputs().any(|s| s == o)).map(|o| o.name());
        let taken = name.as_ref().is_some_and(|n| self.power.objects.iter().any(|e| &e.name == n));
        let Some(name) = name.filter(|_| !taken) else {
            let object = data_init.init(id, PowerData { name: None });
            object.failed();
            return;
        };
        let object = data_init.init(id, PowerData { name: Some(name.clone()) });
        let off = reported_off(self.power.off.contains(&name), self.idle.screens_off);
        object.mode(if off { Mode::Off } else { Mode::On });
        self.power.objects.push(Entry { name, object, off });
    }

    /// Turns one screen off or on for programs. Turning off darkens it at once; turning on lights it unless the idle
    /// timer keeps it dark.
    pub fn set_power_named(&mut self, name: &str, on: bool) {
        if on {
            if self.power.off.remove(name) {
                self.screen_power(name, true);
            }
        } else if self.power.off.insert(name.to_string()) {
            self.hide_shown_password();
            if !self.screen_power(name, false) {
                // it is still lit: it goes on being drawn, and is reported on
                self.power.off.remove(name);
            }
        }
        self.announce_power();
    }

    /// A key, movement or touch: every screen a program turned off comes back.
    pub fn wake_program_offs(&mut self) {
        if self.power.off.is_empty() {
            return;
        }
        let names: Vec<String> = std::mem::take(&mut self.power.off).into_iter().collect();
        for name in names {
            self.screen_power(&name, true);
        }
        self.announce_power();
    }

    /// Tells every program whose screen changed mode. Called when a program or the idle timer changes a screen.
    pub fn announce_power(&mut self) {
        let idle = self.idle.screens_off;
        let program = &self.power.off;
        for e in &mut self.power.objects {
            let off = reported_off(program.contains(&e.name), idle);
            if off != e.off {
                e.off = off;
                e.object.mode(if off { Mode::Off } else { Mode::On });
            }
        }
    }

    /// The screen is switched by the drawing (with a real screen) or not at all (nested, tests).
    #[cfg(feature = "drm")]
    fn screen_power(&mut self, name: &str, on: bool) -> bool {
        self.screen_power_named(name, on)
    }

    #[cfg(not(feature = "drm"))]
    fn screen_power(&mut self, _name: &str, _on: bool) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_is_reported_off_when_a_program_or_the_idle_timer_turned_it_off() {
        assert!(reported_off(true, false));
        assert!(reported_off(false, true));
        assert!(!reported_off(false, false));
    }

    #[test]
    fn a_screen_that_goes_takes_only_its_own_power_objects() {
        let entry = |name: &str, object| Entry { name: name.to_string(), object, off: true };
        let mut entries = vec![entry("DP-1", 1), entry("HDMI-A-1", 2)];
        assert_eq!(take_of(&mut entries, "DP-1"), vec![1]);
        assert_eq!(entries.iter().map(|e| e.object).collect::<Vec<_>>(), vec![2]);
        assert!(take_of(&mut entries, "DP-1").is_empty());
    }
}
