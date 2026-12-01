//! Putting the settings to work, at the start and whenever the file changes.

use std::{process::Command, time::Duration};

use smithay::{
    input::keyboard::XkbConfig,
    output::Scale,
    reexports::calloop::timer::{TimeoutAction, Timer},
};

use crate::{config, state::State};

/// What Print Screen runs. The connection that may read the screen arrives as standard input; the script moves it to
/// descriptor 3 and gives it to `grim` alone.
const SCREENSHOT: &str = "exec 3<&0 0</dev/null\n\
d=\"$HOME/Pictures/Screenshots\"\n\
mkdir -p \"$d\" 3<&- || exit 1\n\
f=\"$d/Screenshot $(date '+%Y-%m-%d %H-%M-%S' 3<&-).png\"\n\
WAYLAND_SOCKET=3 exec grim \"$f\"";

/// How often the file is looked at.
const LOOK: Duration = Duration::from_secs(1);

/// Plasma allows finer steps than a quarter: the nearest size we have.
fn nearest_scale(wanted: f64) -> Option<f64> {
    wanted.is_finite().then(|| ((wanted * 4.0).round() / 4.0).clamp(1.0, 3.0))
}

/// Whole sizes are announced as whole numbers, so programs that know nothing finer draw them exactly.
pub fn output_scale(scale: f64) -> Scale {
    if scale.fract() == 0.0 { Scale::Integer(scale as i32) } else { Scale::Fractional(scale) }
}

impl State {
    pub fn watch_settings(&mut self) {
        self.read_settings();
        let added = self.handle.insert_source(Timer::from_duration(LOOK), |_, _, state| {
            state.read_settings();
            TimeoutAction::ToDuration(LOOK)
        });
        if let Err(e) = added {
            eprintln!("zohara-session: changes to the settings file will not be noticed: {e}");
        }
    }

    fn read_settings(&mut self) {
        match self.config_source.changed() {
            Ok(Some(config)) => {
                self.config = config;
                self.apply_settings();
            }
            Ok(None) => {}
            Err(e) => eprintln!("zohara-session: settings not used, the old ones stay. {e}"),
        }
    }

    /// The size of everything on screen: `ZOHARA_SCALE` for one start, else the settings, else
    /// `ZOHARA_DEFAULT_SCALE` (which the login script takes from Plasma's screen settings), else 1.
    pub fn scale(&self) -> f64 {
        let from = |name: &str| std::env::var(name).ok().and_then(|s| s.parse::<f64>().ok());
        from("ZOHARA_SCALE")
            .filter(|s| config::usable_scale(*s))
            .or_else(|| self.config.display.scale.map(config::Number::value))
            .or_else(|| from("ZOHARA_DEFAULT_SCALE").and_then(nearest_scale))
            .unwrap_or(1.0)
    }

    pub fn terminal(&self) -> String {
        std::env::var("ZOHARA_TERMINAL").ok().or_else(|| self.config.programs.terminal.clone()).unwrap_or_else(|| "foot".into())
    }

    /// The built-in script, or `ZOHARA_SCREENSHOT`: one program with its arguments, started without a shell so that the
    /// screen is not handed to anything else. It cannot be set in the settings file, which any program of this person
    /// could write.
    /// The second value: whether the command passes the connection on itself (the built-in script does).
    pub fn screenshot_command(&self) -> (Command, bool) {
        let own = std::env::var("ZOHARA_SCREENSHOT").ok();
        let mut words = own.as_deref().unwrap_or_default().split_whitespace();
        match words.next() {
            Some(program) => {
                let mut c = Command::new(program);
                c.args(words);
                (c, false)
            }
            None => {
                let mut c = Command::new("sh");
                c.arg("-c").arg(SCREENSHOT);
                (c, true)
            }
        }
    }

    fn apply_settings(&mut self) {
        // the keyboard
        let k = self.config.keyboard.clone();
        let keyboard = self.seat.get_keyboard().unwrap();
        keyboard.change_repeat_info(k.repeat_rate, k.repeat_delay);
        // an empty layout means the system's own (XKB_DEFAULT_LAYOUT)
        let xkb = XkbConfig {
            layout: &k.layout,
            variant: &k.variant,
            options: (!k.options.is_empty()).then(|| k.options.clone()),
            ..Default::default()
        };
        if let Err(e) = keyboard.set_xkb_config(self, xkb) {
            eprintln!("zohara-session: this keyboard layout is not known, the old one stays: {e}");
        }
        // the screens; a window's place follows through the change of layout
        if !self.on_real_screen() {
            return;
        }
        let scale = self.scale();
        let outputs: Vec<_> = self.space.outputs().cloned().collect();
        for output in outputs {
            if output.current_scale().fractional_scale() != scale {
                output.change_current_state(None, None, Some(output_scale(scale)), None);
                smithay::desktop::layer_map_for_output(&output).arrange();
                self.tell_scale(&output);
            }
        }
        self.pointer_to(self.pointer_location, smithay::backend::input::InputTime::now());
        #[cfg(feature = "drm")]
        self.configure_devices();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_borrowed_size_is_rounded_to_a_quarter() {
        for (wanted, got) in [(1.2, 1.25), (1.35, 1.25), (1.7, 1.75), (0.5, 1.0), (4.0, 3.0), (1.5, 1.5)] {
            assert_eq!(nearest_scale(wanted), Some(got), "{wanted}");
        }
        assert_eq!(nearest_scale(f64::NAN), None);
    }
}
