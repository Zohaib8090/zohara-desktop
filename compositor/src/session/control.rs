//! The shell's quick settings talk to the compositor through a socket in the person's runtime directory, named after
//! this compositor's Wayland socket (a second one, nested or on another console, keeps its own): one line a
//! datagram, `night-light on`, `night-light off` or `night-light toggle`, `show-desktop toggle`, `overview toggle` (the taskbar's
//! Task View button, as Super+W), `screenshot-area`,
//! `pick-colour`,
//! `screenshot 0`, `3` or `10` (our own shell alone, known by its process),
//! `screen-dim up`, `down` or 20 to 100 (the light in software, see dim.rs),
//! `layout next`, `stay-awake on` or `off` (our own shell alone when we started one; held while the asker runs),
//! `text-scale 1.25` (the text size of quick settings), or an accessibility switch (`sticky-keys on`, `magnifier in`,
//! `colour-filter next`, see `access::Change`), `tablet on`, `off`, `auto` or `toggle`, `rotation-lock on`, `off` or
//! `toggle`, `touchscreen on`, `off` or `toggle` (the touch screen, see touch_switch.rs), `extensions start` (see
//! extensions.rs), or a wallpaper (`wallpaper * fit
//! /a/picture.png`, `wallpaper reset`, see `wallpaper_choice::Ask`). Those change what the keys and
//! the settings change, nothing else. `share-pick`, `share-answer` and `share-stop` belong to screen sharing
//! (`share.rs`). The
//! compositor writes the night light state and whether
//! the screen is locked back to files there (`on` or `off`), and the keyboard layout in use (`layout_text`), which the
//! shell reads. Only programs of this person can reach the directory. The shell's side is `shell-services/src/control.rs`:
//! the words match.

use std::{
    ffi::OsStr,
    fs,
    io::IoSliceMut,
    mem::MaybeUninit,
    os::{fd::AsFd, unix::net::UnixDatagram},
    path::{Path, PathBuf},
};

use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, recvmsg, sockopt::set_socket_passcred};

use smithay::{
    desktop::Window,
    reexports::calloop::{Interest, Mode, PostAction, generic::Generic},
    utils::IsAlive,
};

use crate::{access, share, shots, state::State, tablet, text_size, thumbs, windows};

/// Windows listed as asking for attention, and the longest program id or title written. The shell caps the same way
/// (`shell_model::marks`).
const MOST_ATTENTION: usize = 16;
/// The most windows of other desktops named for the taskbar (`[windows] taskbar_this_desktop`).
const MOST_ELSEWHERE: usize = 64;
const MOST_NAME: usize = 256;

/// How many requests are read in one go: a sender that never stops must not hold up the compositor.
const MOST_AT_ONCE: usize = 16;

/// `NAME-DISPLAY` in the runtime directory `dir`; `display` is the Wayland socket's name.
fn named(dir: &Path, name: &str, display: &OsStr) -> PathBuf {
    let mut file = std::ffi::OsString::from(name);
    file.push("-");
    file.push(display);
    dir.join(file)
}

pub(crate) fn runtime_file(name: &str, display: &OsStr) -> Option<PathBuf> {
    Some(named(Path::new(&std::env::var_os("XDG_RUNTIME_DIR")?), name, display))
}

/// What a request asks for: `None` toggles the night light, `Some` sets it.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    NightLight(Option<bool>),
    /// Minimises every window, or brings them back: what Super+D does.
    ShowDesktop,
    /// Starts the area pick of Super+Shift+S (the quick settings button).
    ScreenshotArea,
    /// Opens the colour picker (the quick settings tile and `zohara-shell --pick-colour`).
    PickColour,
    /// A picture of the screen after this many seconds (quick settings' camera button). Our own shell alone.
    Screenshot(u8),
    /// Takes the next keyboard layout, as Super+Space does (the bar's layout button).
    NextLayout,
    /// Peeks at the window with this identifier (the others are seen through), or stops (`None`): the taskbar's thumbnails.
    Peek(Option<String>),
    /// Chooses the size of all text (`text_size`): a factor from 0.8 to 2.
    TextScale(f64),
    /// An accessibility switch, the magnifier or the colour filter.
    Access(access::Change),
    /// Keeps the screens on, or lets them go dark again (quick settings' stay awake). Held while the asker runs.
    StayAwake(bool),
    /// Animations on or off, as the accessibility page has them (kept for the next start).
    Animations(bool),
    /// Another wallpaper, or another place for it (the shell's wallpaper window). Kept for the next start.
    Wallpaper(crate::wallpaper_choice::Ask),
    /// Tablet mode on, off, the other way, or as the settings and the lid switch say.
    Tablet(tablet::Ask),
    /// The window overview opens or closes, as Super+W does (the taskbar's Task View button).
    Overview,
    /// The light in software where there is no backlight: `up`, `down` or 20 to 100 percent (the shell's brightness).
    ScreenDim(crate::dim::Ask),
    /// The screen keeps its turn while the laptop is turned, or follows it again (`None`: the other way round).
    RotationLock(Option<bool>),
    /// The touch screen on or off for this session (`None`: the other way round).
    Touchscreen(Option<bool>),
    /// Ends the program of the windows with this id, or of the one with this title too (the taskbar's End task). Our own
    /// shell alone.
    EndTask(String, Option<String>),
    /// The screen sharing program asks what to share: the picker is shown (`share`).
    SharePick(share::Types),
    /// The picker's answer, by its number. Our own shell alone.
    ShareAnswer(u64, share::Reply),
    /// The person stops every share. Our own shell alone.
    ShareStop,
    /// Sign out: the desktop ends, and the sign-in screen's own program sees it end. Any program of the person may ask,
    /// as any of them can end the compositor anyway.
    SessionEnd,
    /// Screen recording, from our own shell alone: the toolbar to choose it, stop, save the replay, replay on or off.
    RecordPick,
    RecordStop,
    ReplaySave,
    Replay(Option<bool>),
    /// Starts Zohara Extensions on a connection that may send keys. Any program of the person may ask: what runs is the
    /// packaged program, and what it does is what the person allowed in Settings.
    Extensions,
}

/// The longest program id and title an end-task request carries. A datagram cut off by the 256 byte buffer is longer
/// than these allow, so it is refused.
const MOST_TASK_APP: usize = 90;
const MOST_TASK_TITLE: usize = 150;

/// What follows `end-task `: the program's id, then perhaps a title.
fn parse_end_task(rest: &str) -> Option<Request> {
    if rest.chars().any(char::is_control) {
        return None;
    }
    let (app, title) = match rest.split_once(' ') {
        Some((app, title)) => (app, Some(title.trim())),
        None => (rest, None),
    };
    let long = app.len() > MOST_TASK_APP || title.is_some_and(|t| t.len() > MOST_TASK_TITLE);
    // an empty title is refused, not taken for none
    (!app.is_empty() && !long && title != Some(""))
        .then(|| Request::EndTask(app.to_owned(), title.map(str::to_owned)))
}

/// A request line, or None when it is not one.
pub fn parse(line: &str) -> Option<Request> {
    if let Some(rest) = line.strip_prefix("end-task ") {
        return parse_end_task(rest);
    }
    if let Some(rest) = line.trim_start().strip_prefix("peek ") {
        return thumbs::parse_peek(rest).map(Request::Peek);
    }
    if let Some(rest) = line.trim_start().strip_prefix("wallpaper ") {
        return crate::wallpaper_choice::Ask::parse(rest).map(Request::Wallpaper);
    }
    if let Some(rest) = line.trim_start().strip_prefix("share-answer ") {
        return share::parse_answer(rest).map(|(serial, reply)| Request::ShareAnswer(serial, reply));
    }
    if let Some(rest) = line.trim_start().strip_prefix("share-pick ") {
        return share::Types::parse(rest).map(Request::SharePick);
    }
    if line.trim() == "share-stop" {
        return Some(Request::ShareStop);
    }
    match line.trim() {
        "session-end" => return Some(Request::SessionEnd),
        "record-pick" => return Some(Request::RecordPick),
        "record-stop" => return Some(Request::RecordStop),
        "replay-save" => return Some(Request::ReplaySave),
        "replay on" => return Some(Request::Replay(Some(true))),
        "replay off" => return Some(Request::Replay(Some(false))),
        _ => {}
    }
    if let Some(change) = access::Change::parse(line) {
        return Some(Request::Access(change));
    }
    let mut words = line.split_whitespace();
    let first = words.next()?;
    if first == "pick-colour" {
        return words.next().is_none().then_some(Request::PickColour);
    }
    if first == "screenshot-area" {
        return words.next().is_none().then_some(Request::ScreenshotArea);
    }
    if first == "screenshot" {
        let seconds: u8 = words.next()?.parse().ok()?;
        return (words.next().is_none() && shots::delay(seconds).is_some()).then_some(Request::Screenshot(seconds));
    }
    if first == "layout" {
        return (words.next()? == "next" && words.next().is_none()).then_some(Request::NextLayout);
    }
    if first == "text-scale" {
        let factor: f64 = words.next()?.parse().ok()?;
        return (words.next().is_none() && text_size::usable(factor)).then_some(Request::TextScale(factor));
    }
    if first == "screen-dim" {
        let ask = crate::dim::Ask::parse(words.next()?)?;
        return words.next().is_none().then_some(Request::ScreenDim(ask));
    }
    if first == "tablet" {
        let ask = tablet::Ask::parse(words.next()?)?;
        return words.next().is_none().then_some(Request::Tablet(ask));
    }
    let request = match (first, words.next()?) {
        ("night-light", "on") => Request::NightLight(Some(true)),
        ("night-light", "off") => Request::NightLight(Some(false)),
        ("night-light", "toggle") => Request::NightLight(None),
        ("show-desktop", "toggle") => Request::ShowDesktop,
        ("overview", "toggle") => Request::Overview,
        ("extensions", "start") => Request::Extensions,
        ("stay-awake", "on") => Request::StayAwake(true),
        ("stay-awake", "off") => Request::StayAwake(false),
        ("animations", "on") => Request::Animations(true),
        ("animations", "off") => Request::Animations(false),
        ("rotation-lock", "on") => Request::RotationLock(Some(true)),
        ("rotation-lock", "off") => Request::RotationLock(Some(false)),
        ("rotation-lock", "toggle") => Request::RotationLock(None),
        ("touchscreen", "on") => Request::Touchscreen(Some(true)),
        ("touchscreen", "off") => Request::Touchscreen(Some(false)),
        ("touchscreen", "toggle") => Request::Touchscreen(None),
        _ => return None,
    };
    words.next().is_none().then_some(request)
}

/// One datagram, and the process that sent it as the kernel says (which a sender cannot make up).
fn receive(socket: impl AsFd, buffer: &mut [u8]) -> Option<(usize, Option<u32>)> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmCredentials(1))];
    let mut ancillary = RecvAncillaryBuffer::new(&mut space);
    let got = recvmsg(socket, &mut [IoSliceMut::new(buffer)], &mut ancillary, RecvFlags::CMSG_CLOEXEC).ok()?;
    let sender = ancillary.drain().find_map(|m| match m {
        RecvAncillaryMessage::ScmCredentials(c) => u32::try_from(c.pid.as_raw_nonzero().get()).ok(),
        _ => None,
    });
    Some((got.bytes, sender))
}

/// What a state file says.
pub fn on_off(on: bool) -> &'static str {
    if on { "on\n" } else { "off\n" }
}

/// The attention list the taskbar reads: a line a window, the program id, a tab, the title. Control characters, a line
/// break or a tab included, become spaces, so that each window is one line.
pub fn attention_text(windows: &[(String, String)]) -> String {
    windows.iter().take(MOST_ATTENTION).map(|(app, title)| format!("{}\t{}\n", clean(app), clean(title))).collect()
}

/// The windows of other desktops, which the taskbar leaves out: a line each as in [`attention_text`].
pub fn elsewhere_text(windows: &[(String, String)]) -> String {
    windows.iter().take(MOST_ELSEWHERE).map(|(app, title)| format!("{}\t{}\n", clean(app), clean(title))).collect()
}

fn clean(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(MOST_NAME).collect()
}

/// What the keyboard layout file says: the number of layouts, the mark of the one in use and its full name, a line each.
pub fn layout_text(count: usize, mark: &str, name: &str) -> String {
    format!("{count}\n{mark}\n{name}\n")
}

impl State {
    /// Opens the socket. A socket left by an earlier compositor is replaced. Without a runtime directory there is none.
    pub fn listen_control(&mut self) {
        let Some(path) = runtime_file("zohara-control", &self.socket_name) else { return };
        // an instant replay's pieces are pictures of the screen: what a session that was killed left under this name goes
        if let Some(pieces) = runtime_file("zohara-replay", &self.socket_name) {
            let _ = fs::remove_dir_all(pieces);
        }
        let _ = fs::remove_file(&path);
        let Ok(socket) = UnixDatagram::bind(&path) else {
            eprintln!("control: cannot open {}", path.display());
            return;
        };
        let _ = socket.set_nonblocking(true);
        // without it no sender is known, and only the delayed screenshot needs one
        if let Err(e) = set_socket_passcred(&socket, true) {
            eprintln!("control: senders are not known: {e}");
        }
        let source = Generic::new(socket, Interest::READ, Mode::Level);
        let _ = self.handle.insert_source(source, |_, socket, state| {
            // room for the path of a wallpaper
            let mut buffer = [0u8; 5 * 1024];
            // what is left wakes the loop again
            for _ in 0..MOST_AT_ONCE {
                let Some((n, sender)) = receive(&**socket, &mut buffer) else { break };
                state.request_from(&buffer[..n], sender);
            }
            Ok(PostAction::Continue)
        });
    }

    /// One request, from the socket or the shell's private line, and the process that sent it.
    pub(crate) fn request_from(&mut self, line: &[u8], sender: Option<u32>) {
        match std::str::from_utf8(line).ok().and_then(parse) {
            Some(Request::Screenshot(_)) if !shots::may_ask(sender, self.shell.pid()) => {
                eprintln!("control: a screenshot asked for by another program than our shell");
            }
            Some(Request::EndTask(..)) if !shots::may_ask(sender, self.shell.pid()) => {
                eprintln!("control: ending a program asked for by another program than our shell");
            }
            // only the person starts a recording: no program may, through this socket
            Some(Request::RecordPick | Request::RecordStop | Request::ReplaySave | Request::Replay(_)) if !shots::may_ask(sender, self.shell.pid()) => {
                eprintln!("control: a recording asked for by another program than our shell");
            }
            // who asks is part of it: it is held only while that process runs
            Some(Request::StayAwake(on)) => self.stay_awake(on, sender),
            Some(Request::SharePick(types)) => self.share_pick(sender, types),
            Some(Request::ShareAnswer(serial, reply)) => self.share_answer(sender, serial, reply),
            Some(Request::ShareStop) => self.share_stop(sender),
            Some(request) => self.control(request),
            None => eprintln!("control: a request was not understood"),
        }
    }

    /// Does what the key of the same name does.
    fn control(&mut self, request: Request) {
        match request {
            Request::NightLight(on) => {
                let wanted = on.unwrap_or(!self.night_wanted_now());
                self.night_switched = Some(wanted);
            }
            // as with Super+D, nothing moves behind the lock
            Request::ShowDesktop => {
                if !self.lock.locked {
                    self.show_desktop();
                }
            }
            // the sender was checked where the request was read
            Request::EndTask(app, title) => {
                if !self.lock.locked {
                    self.end_task(&app, title.as_deref());
                }
            }
            // the overview does nothing behind the lock, as Super+W does nothing there
            Request::Overview => {
                if !self.lock.locked {
                    self.toggle_overview();
                }
            }
            // start_pick does nothing behind the lock
            Request::ScreenshotArea => self.start_pick(),
            Request::RecordPick => {
                if !self.record.busy() {
                    self.start_record_pick();
                }
            }
            Request::RecordStop => self.record_stop(),
            Request::SessionEnd => {
                eprintln!("zohara-session: signing out");
                self.loop_signal.stop();
            }
            Request::ReplaySave => self.replay_save(),
            Request::Replay(on) => self.set_replay(on),
            Request::Extensions => self.start_extensions(),
            // nor does the colour picker open there
            Request::PickColour => self.start_colour_pick(),
            Request::Screenshot(seconds) => {
                if let Some(wait) = shots::delay(seconds) {
                    self.screenshot_later(wait);
                }
            }
            // named on the screen at once, as after Super+Space, and not at the next key typed
            Request::NextLayout => {
                self.next_layout();
                self.name_lock_keys();
            }
            // nothing is peeked at behind the lock, and a window that is gone is not found
            Request::Peek(ident) => self.set_peek(ident),
            Request::TextScale(factor) => self.choose_text_size(factor),
            Request::Access(change) => self.access_change(change),
            Request::Animations(on) => {
                self.animations_hand = Some(on);
                self.remember_access(crate::access_memory::Pick::Animations);
            }
            Request::Wallpaper(ask) => self.choose_wallpaper(ask),
            Request::Tablet(ask) => self.tablet.ask(ask),
            Request::ScreenDim(ask) => self.set_software_dim(ask),
            Request::RotationLock(on) => self.set_rotation_lock(on),
            Request::Touchscreen(on) => self.set_touchscreen(on),
            // taken where the sender is known (`listen_control`)
            Request::StayAwake(_) | Request::SharePick(_) | Request::ShareAnswer(..) | Request::ShareStop => {}
        }
    }

    /// Called every round: the size of all text and whether a person set it, for the shell (`text_size::state_text`).
    pub fn sync_text_file(&mut self) {
        let text = text_size::state_text(self.text_size_in_use(), self.text_size_set());
        if self.text_written.as_deref() != Some(text.as_str()) {
            self.write_file("zohara-text-size", &text);
            self.text_written = Some(text);
        }
    }

    /// Called every round: the double-click time a person chose, for the shell to tell GTK (`zohara-double-click`).
    pub fn sync_double_click_file(&mut self) {
        let text = self.config.mouse.double_click_ms.map_or_else(|| "unset\n".into(), |ms| format!("{ms}\n"));
        if self.double_click_written.as_deref() != Some(text.as_str()) {
            self.write_file("zohara-double-click", &text);
            self.double_click_written = Some(text);
        }
    }

    /// Called every round: the light chosen in software, for the shell's brightness to show (`zohara-screen-dim`).
    pub fn sync_dim_file(&mut self) {
        let now = self.idle.software_percent;
        if self.idle.dim_written != Some(now) {
            self.idle.dim_written = Some(now);
            self.write_file("zohara-screen-dim", &format!("{now}\n"));
        }
    }

    /// Called every round: what a sleep is now, for the shell's own Sleep entry (`zohara-sleep-mode`).
    pub fn sync_sleep_mode_file(&mut self) {
        let now = if self.sleep_call() == "Suspend" { "suspend" } else { "suspend-then-hibernate" };
        if self.sleep.mode_written != Some(now) {
            self.sleep.mode_written = Some(now);
            self.write_file("zohara-sleep-mode", &format!("{now}\n"));
        }
    }

    /// Called every round: the accessibility switches as they are now, for quick settings to show.
    pub fn sync_access_file(&mut self) {
        let text = self.access.state_text(self.magnifier.level(), self.colour_filter.get(), self.animations_on());
        if self.access_written.as_deref() != Some(text.as_str()) {
            self.write_file("zohara-access", &text);
            self.access_written = Some(text);
        }
    }

    /// Called every round: the night light file says what the screens have now.
    pub fn sync_night_file(&mut self) {
        let on = self.night_wanted_now();
        if self.night_written != Some(on) {
            self.night_written = Some(on);
            self.write_state("zohara-night-light", on);
        }
    }

    /// Called every round: the shell's stay-awake tile is lit while the screens are held on.
    pub fn sync_awake_file(&mut self) {
        let on = self.idle.held();
        if self.awake_written != Some(on) {
            self.awake_written = Some(on);
            self.write_state("zohara-stay-awake", on);
        }
    }

    /// Called every round: the shell's privacy sign names the programs that read the screen (one a line; none when no one).
    pub fn sync_readers_file(&mut self) {
        let text = crate::capture::readers_text(&self.listed_readers());
        if self.readers_written.as_deref() != Some(text.as_str()) {
            self.write_file("zohara-screen-readers", &text);
            self.readers_written = Some(text);
        }
    }

    /// Called every round: the bar's layout button says which keyboard layout is in use, and how many there are.
    pub fn sync_layout_file(&mut self) {
        let (text, code) = match self.layout_in_use() {
            Some((count, index, name)) => {
                // an empty setting means the system's own layout
                let (codes, variants) = match self.config.keyboard.layout.as_str() {
                    "" => (std::env::var("XKB_DEFAULT_LAYOUT").unwrap_or_default(), std::env::var("XKB_DEFAULT_VARIANT").unwrap_or_default()),
                    set => (set.to_owned(), self.config.keyboard.variant.clone()),
                };
                let code = crate::key_hints::code(&codes, &variants, index, count);
                (layout_text(count, &crate::key_hints::mark(&codes, index, count, &name), &name), code)
            }
            None => return,
        };
        // the code of the layout in use goes to the on-screen keyboard, which builds the same keymap from it
        let both = format!("{text}\n{code}");
        if self.layout_written.as_deref() != Some(both.as_str()) {
            self.write_file("zohara-layout", &text);
            self.write_file("zohara-layout-code", &code);
            self.layout_written = Some(both);
        }
    }

    /// Called every round: the shell leaves notification texts out while the screen is locked.
    pub fn sync_lock_file(&mut self) {
        let on = self.lock.locked;
        if self.locked_written != Some(on) {
            self.locked_written = Some(on);
            self.write_state("zohara-locked", on);
        }
    }

    /// Called every round: what the shell may say on the lock screen about notifications (`count`, `programs` or `off`).
    pub fn sync_lock_mode_file(&mut self) {
        let mode = self.config.lock.notifications.clone();
        if self.lock_mode_written.as_deref() != Some(mode.as_str()) {
            self.write_file("zohara-lock-notifications", &format!("{mode}\n"));
            self.lock_mode_written = Some(mode);
        }
    }

    /// Called every round (and before the lock program starts): the lock screen's settings (`lock_settings`).
    pub fn sync_lock_settings_file(&mut self) {
        let lock = &self.config.lock;
        let text = crate::lock_settings::LockSettings {
            power: lock.power,
            media: crate::lock_settings::Media::parse(&lock.media).unwrap_or_default(),
            animations: self.animations_on(),
            notifications: lock.notifications.clone(),
            message: lock.message.clone(),
            wallpaper: self.chosen_wallpaper().map(|w| w.trim().to_owned()).unwrap_or_default(),
            reveal: lock.reveal,
        }
        .render();
        if self.lock_settings_written.as_deref() != Some(text.as_str()) {
            self.write_file("zohara-lock-settings", &text);
            self.lock_settings_written = Some(text);
        }
    }

    /// Called every round: the windows that asked for attention and are not shown yet, for the taskbar's marks.
    pub fn sync_attention_file(&mut self) {
        let windows: Vec<(String, String)> = self
            .protocols
            .attention
            .iter()
            .filter(|w| w.alive())
            .filter_map(|w| self.app_and_title(w))
            .collect();
        let text = attention_text(&windows);
        if self.attention_written.as_deref() != Some(text.as_str()) {
            self.write_file("zohara-attention", &text);
            self.attention_written = Some(text);
        }
    }

    /// Called every round: with `[windows] taskbar_this_desktop`, the windows that are on other desktops, minimised ones
    /// too, for the taskbar to leave out. Empty while the setting is off.
    pub fn sync_elsewhere_file(&mut self) {
        let text = if self.config.windows.taskbar_this_desktop {
            let mut others: Vec<&Window> = Vec::new();
            for w in self.parked.iter().chain(self.minimized.iter()) {
                if w.alive() && !windows::is_sticky(w) && windows::desktop_of(w) != self.desktop && !others.contains(&w) {
                    others.push(w);
                }
            }
            elsewhere_text(&others.into_iter().filter_map(|w| self.app_and_title(w)).collect::<Vec<_>>())
        } else {
            String::new()
        };
        if self.elsewhere_written.as_deref() != Some(text.as_str()) {
            self.write_file("zohara-elsewhere", &text);
            self.elsewhere_written = Some(text);
        }
    }

    fn write_state(&self, name: &str, on: bool) {
        self.write_file(name, on_off(on));
    }

    pub(crate) fn write_file(&self, name: &str, text: &str) {
        if let Some(path) = runtime_file(name, &self.socket_name) {
            // put in place whole, so the shell never reads half of it
            let new = path.with_extension(format!("{name}.new"));
            if fs::write(&new, text).is_ok() {
                let _ = fs::rename(&new, &path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_windows_of_other_desktops_are_a_line_each_and_no_more_than_the_cap() {
        let text = elsewhere_text(&[("a\tb".into(), "Mail\nNew".into()), (String::new(), String::new())]);
        assert_eq!(text, "a b\tMail New\n\t\n");
        let many: Vec<(String, String)> = (0..MOST_ELSEWHERE + 5).map(|n| (format!("a{n}"), String::new())).collect();
        assert_eq!(elsewhere_text(&many).lines().count(), MOST_ELSEWHERE);
        assert_eq!(elsewhere_text(&[]), "");
    }

    #[test]
    fn end_task_requests_are_read_and_hostile_ones_refused() {
        let task = |app: &str, title: Option<&str>| Some(Request::EndTask(app.to_owned(), title.map(str::to_owned)));
        assert_eq!(parse("end-task foot"), task("foot", None));
        assert_eq!(parse("end-task foot A title with spaces"), task("foot", Some("A title with spaces")));
        let long_title = format!("end-task foot {}", "t".repeat(151));
        let long_app = format!("end-task {}", "a".repeat(91));
        for bad in ["end-task", "end-task ", "end-task  x", "end-task foot ", "end-task foot a\nb", "end-task foot\u{7}", &long_title, &long_app] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_screen_dim_requests_are_read() {
        use crate::dim::Ask;
        assert_eq!(parse("screen-dim up"), Some(Request::ScreenDim(Ask::Up)));
        assert_eq!(parse("screen-dim down\n"), Some(Request::ScreenDim(Ask::Down)));
        assert_eq!(parse("screen-dim 55"), Some(Request::ScreenDim(Ask::Set(55))));
        assert_eq!(parse("screen-dim 10"), None, "below the floor");
        assert_eq!(parse("screen-dim 101"), None, "above full light");
        assert_eq!(parse("screen-dim 55 extra"), None);
        assert_eq!(parse("screen-dim"), None);
    }

    #[test]
    fn the_night_light_requests_are_read() {
        assert_eq!(parse("night-light on"), Some(Request::NightLight(Some(true))));
        assert_eq!(parse("night-light off\n"), Some(Request::NightLight(Some(false))));
        assert_eq!(parse("night-light toggle"), Some(Request::NightLight(None)));
        assert_eq!(parse("night-light"), None);
        assert_eq!(parse("night-light on now"), None, "one word too many");
        assert_eq!(parse("stay-awake on"), Some(Request::StayAwake(true)));
        assert_eq!(parse("stay-awake off\n"), Some(Request::StayAwake(false)));
        assert_eq!(parse("stay-awake"), None);
        assert_eq!(parse("stay-awake on forever"), None);
        assert_eq!(parse("night-light  maybe"), None);
        assert_eq!(parse("shutdown now"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn the_accessibility_requests_are_read() {
        assert_eq!(parse("slow-keys on\n"), Some(Request::Access(access::Change::Switch(access::Switch::SlowKeys, Some(true)))));
        assert_eq!(parse("magnifier off"), Some(Request::Access(access::Change::Magnifier(access::Zoom::Off))));
        assert_eq!(parse("animations off"), Some(Request::Animations(false)));
        assert_eq!(parse("animations on"), Some(Request::Animations(true)));
        assert_eq!(parse("animations maybe"), None);
        assert_eq!(parse("slow-keys maybe"), None);
    }

    #[test]
    fn the_extensions_request_is_read_and_takes_no_program() {
        assert_eq!(parse("extensions start\n"), Some(Request::Extensions));
        assert_eq!(parse("extensions"), None);
        assert_eq!(parse("extensions start /home/me/other"), None);
    }

    #[test]
    fn the_overview_request_is_read() {
        assert_eq!(parse("overview toggle\n"), Some(Request::Overview));
        assert_eq!(parse("overview"), None, "the word alone is not a request");
        assert_eq!(parse("overview on"), None, "only the toggle is asked for");
        assert_eq!(parse("overview toggle now"), None, "extra words refused");
    }

    #[test]
    fn the_rotation_lock_requests_are_read() {
        assert_eq!(parse("rotation-lock on"), Some(Request::RotationLock(Some(true))));
        assert_eq!(parse("rotation-lock off\n"), Some(Request::RotationLock(Some(false))));
        assert_eq!(parse("rotation-lock toggle"), Some(Request::RotationLock(None)));
        assert_eq!(parse("rotation-lock"), None);
        assert_eq!(parse("rotation-lock maybe"), None);
        assert_eq!(parse("rotation-lock on now"), None, "one word too many");
    }

    #[test]
    fn the_touchscreen_requests_are_read() {
        assert_eq!(parse("touchscreen on"), Some(Request::Touchscreen(Some(true))));
        assert_eq!(parse("touchscreen off\n"), Some(Request::Touchscreen(Some(false))));
        assert_eq!(parse("touchscreen toggle"), Some(Request::Touchscreen(None)));
        assert_eq!(parse("touchscreen"), None);
        assert_eq!(parse("touchscreen maybe"), None);
        assert_eq!(parse("touchscreen off now"), None, "one word too many");
    }

    #[test]
    fn the_show_desktop_request_is_read() {
        assert_eq!(parse("show-desktop toggle\n"), Some(Request::ShowDesktop));
        assert_eq!(parse("show-desktop"), None);
        assert_eq!(parse("show-desktop on"), None, "only the toggle is asked for");
        assert_eq!(parse("show-desktop toggle now"), None, "one word too many");
    }

    #[test]
    fn the_screenshot_area_request_is_read() {
        assert_eq!(parse("screenshot-area\n"), Some(Request::ScreenshotArea));
        assert_eq!(parse("screenshot-area now"), None, "one word too many");
        assert_eq!(parse("screenshot"), None);
        assert_eq!(parse("screenshot 0"), Some(Request::Screenshot(0)));
        assert_eq!(parse("session-end"), Some(Request::SessionEnd));
        assert_eq!(parse("session-end now"), None);
        assert_eq!(parse("screenshot 10\n"), Some(Request::Screenshot(10)));
        assert_eq!(parse("screenshot 5"), None, "not an offered delay");
        assert_eq!(parse("screenshot 3 now"), None, "one word too many");
    }

    #[test]
    fn the_screen_sharing_requests_are_read() {
        let both = share::Types { screens: true, windows: true };
        assert_eq!(parse("share-pick screen window"), Some(Request::SharePick(both)));
        assert_eq!(parse("share-pick"), None, "what may be given is said");
        assert_eq!(parse("share-pick now"), None);
        assert_eq!(parse("share-answer 2 none"), Some(Request::ShareAnswer(2, share::Reply::No)));
        assert_eq!(parse("share-answer 2 area"), Some(Request::ShareAnswer(2, share::Reply::Area)));
        let screen = share::Target::Screen("eDP-1".to_owned());
        assert_eq!(parse("share-answer 2 screen eDP-1\n"), Some(Request::ShareAnswer(2, share::Reply::Chosen(screen))));
        assert_eq!(parse("share-answer 2"), None);
        assert_eq!(parse("share-stop\n"), Some(Request::ShareStop));
        assert_eq!(parse("share-stop all"), None);
        assert_eq!(parse("record-pick\n"), Some(Request::RecordPick));
        assert_eq!(parse("record-stop"), Some(Request::RecordStop));
        assert_eq!(parse("replay-save"), Some(Request::ReplaySave));
        assert_eq!(parse("replay off"), Some(Request::Replay(Some(false))));
        for bad in ["record-start", "record-pick screen", "replay", "replay maybe", "replay-save /tmp/x.mp4"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_request_says_which_process_sent_it() {
        let (one, other) = UnixDatagram::pair().unwrap();
        set_socket_passcred(&other, true).unwrap();
        one.send(b"screenshot 0").unwrap();
        let mut buffer = [0u8; 64];
        assert_eq!(receive(&other, &mut buffer), Some((12, Some(std::process::id()))));
    }

    #[test]
    fn the_text_size_request_is_read_within_the_range() {
        assert_eq!(parse("text-scale 1.25\n"), Some(Request::TextScale(1.25)));
        assert_eq!(parse("text-scale 0.8"), Some(Request::TextScale(0.8)));
        assert_eq!(parse("text-scale 2"), Some(Request::TextScale(2.0)));
        assert_eq!(parse("text-scale 2.5"), None, "above the largest size");
        assert_eq!(parse("text-scale 0.5"), None, "below the smallest size");
        assert_eq!(parse("text-scale nan"), None);
        assert_eq!(parse("text-scale"), None);
        assert_eq!(parse("text-scale 1.2 now"), None, "one word too many");
    }

    #[test]
    fn each_compositor_has_its_own_files() {
        let at = |display: &str| named(Path::new("/run/user/1000"), "zohara-control", OsStr::new(display));
        assert_eq!(at("wayland-1"), PathBuf::from("/run/user/1000/zohara-control-wayland-1"));
        assert_ne!(at("wayland-1"), at("wayland-2"));
    }

    #[test]
    fn the_peek_requests_are_read() {
        assert_eq!(parse("peek abc-1"), Some(Request::Peek(Some("abc-1".to_owned()))));
        assert_eq!(parse("peek off\n"), Some(Request::Peek(None)));
        assert_eq!(parse("peek"), None);
        assert_eq!(parse("peek a b"), None);
    }

    #[test]
    fn the_layout_requests_are_read() {
        assert_eq!(parse("layout next"), Some(Request::NextLayout));
        assert_eq!(parse("layout next\n"), Some(Request::NextLayout));
        assert_eq!(parse("layout"), None);
        assert_eq!(parse("layout previous"), None, "only next is asked for");
        assert_eq!(parse("layout next now"), None, "one word too many");
    }

    #[test]
    fn the_layout_file_says_the_count_the_mark_and_the_name() {
        assert_eq!(layout_text(2, "UR", "Urdu (Pakistan)"), "2\nUR\nUrdu (Pakistan)\n");
    }

    #[test]
    fn the_file_says_on_or_off() {
        assert_eq!(on_off(true), "on\n");
        assert_eq!(on_off(false), "off\n");
    }

    #[test]
    fn the_attention_text_is_one_line_a_window() {
        assert_eq!(attention_text(&[("firefox".into(), "Mail\nx\ty".into())]), "firefox\tMail x y\n");
        assert_eq!(attention_text(&[]), "");
    }

    #[test]
    fn the_attention_text_is_cut_to_the_windows_and_the_length_kept() {
        let many: Vec<(String, String)> = (0..MOST_ATTENTION + 3).map(|n| (format!("a{n}"), String::new())).collect();
        assert_eq!(attention_text(&many).lines().count(), MOST_ATTENTION);
        let long = attention_text(&[("a".into(), "x".repeat(MOST_NAME * 2))]);
        assert_eq!(long.trim_end().split('\t').nth(1).map(str::len), Some(MOST_NAME));
    }
}
