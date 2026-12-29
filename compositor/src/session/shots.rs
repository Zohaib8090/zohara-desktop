//! Screenshots: what is taken, where it goes (`[screenshots]`), and the script that takes it.

use std::{
    fs::File,
    io::{ErrorKind, Read},
    os::{fd::OwnedFd, unix::net::UnixDatagram},
    path::{Path, PathBuf},
    process::{ChildStdout, Command, Stdio},
    time::Duration,
};

use smithay::{
    reexports::{
        calloop::{
            Interest, Mode, PostAction,
            generic::Generic,
            timer::{TimeoutAction, Timer},
        },
        wayland_server::Resource,
    },
    utils::{Logical, Rectangle},
};

use crate::state::State;

/// What Print Screen runs, with the arguments that say which part (`grim`'s own: `-g` or `-T`). The connection that may
/// read the screen arrives as standard input; the script moves it to descriptor 3 and gives it to `grim` alone. The
/// picture then goes on the clipboard over an ordinary connection (`ZOHARA_DISPLAY`), with the privileged one closed
/// first: `wl-copy` stays running. What happened is written to standard output, words ending in a zero byte each, which
/// the compositor alone reads and passes on to the shell (`report_line`): no other program can make the shell's card.
/// Everything else comes in variables: `ZOHARA_DIR`, `ZOHARA_FALLBACK`, `ZOHARA_NOTE`, `ZOHARA_COPY`, `ZOHARA_CARD`.
/// Every program is named by its whole path: the script holds the connection that may read the screen, and the PATH
/// often starts with a folder any program of the person can write to.
const SCRIPT: &str = r#"exec 3<&0 0</dev/null
report() {
    printf '%s\0' "$@"
    # the report is over: nothing later keeps the pipe open
    exec >/dev/null
}
usable() {
    /usr/bin/mkdir -p -- "$1" 3<&- && [ -d "$1" ] && [ -w "$1" ]
}
d=$ZOHARA_DIR
note=$ZOHARA_NOTE
if ! usable "$d" && [ "$d" != "$ZOHARA_FALLBACK" ]; then
    note="The screenshot folder $d cannot be used, so the usual folder was."
    d=$ZOHARA_FALLBACK
fi
if ! usable "$d"; then
    echo "screenshot: the folder $d cannot be made or written to" >&2
    report failed "The folder $d cannot be made or written to."
    exit 1
fi
n="Screenshot $(/usr/bin/date '+%Y-%m-%d %H-%M-%S' 3<&-)"
f="$d/$n.png"
i=2
# the name is taken at once, and only when nothing has it: not a picture of the same second, not a link
set -C
until [ ! -e "$f" ] && [ ! -L "$f" ] && (: >"$f") 2>/dev/null; do
    if [ "$i" -gt 100 ]; then
        report failed "No new file can be made in $d."
        exit 1
    fi
    f="$d/$n ($i).png"
    i=$((i + 1))
done
set +C
if ! why=$(WAYLAND_SOCKET=3 /usr/bin/grim "$@" "$f" 2>&1) || [ ! -s "$f" ]; then
    printf 'screenshot: %s\n' "$why" >&2
    # a half written file is not a picture
    /usr/bin/rm -f -- "$f" 3<&-
    report failed "${why:-Nothing was written.}"
    exit 1
fi
exec 3<&-
# which file was written: the card's buttons leave any other alone
report saved "$ZOHARA_CARD" "$f" "$note" "$(/usr/bin/stat -c '%d %i %s %Y' -- "$f")"
if [ "$ZOHARA_COPY" = 1 ] && [ -x /usr/bin/wl-copy ]; then
    WAYLAND_DISPLAY="$ZOHARA_DISPLAY" exec /usr/bin/wl-copy --type image/png < "$f"
fi"#;

/// The layer-shell name of the shell's card and count (`shell-model/src/screenshot.rs`: the same there): they are not in
/// pictures.
const CARD: &str = "zohara-screenshot";
/// The layer-shell name of the administrator password dialog (`shell-surface/src/admin.rs`: the same there): a password
/// is never in a picture.
pub(crate) const ADMIN: &str = "zohara-admin";
/// The layer-shell name of the picker for screen sharing (`shell-model/src/share.rs`: the same there): it shows small
/// pictures of every window.
pub(crate) const SHARE: &str = "zohara-share";
/// The layer-shell name of the small Stop sign shown while the taskbar's own cannot be seen (`shell-surface`: the same
/// there): the people who watch a share need not see it.
pub(crate) const SHARING: &str = "zohara-sharing";
/// The layer-shell name of the card after a recording (`shell-model/src/record.rs`: the same there): it may show over a
/// recording that runs.
const RECORDING_CARD: &str = "zohara-recorded";
/// The shell's surfaces that are left out of pictures.
const LEFT_OUT: [&str; 5] = [CARD, ADMIN, SHARE, SHARING, RECORDING_CARD];

/// Whether a shell surface is left out of pictures: only one of the shell we started, while it runs. Any program can
/// give its surface that name, and must not be able to keep a window out of the person's pictures with it.
pub fn left_out(namespace: &str, client: Option<u32>, shell: Option<u32>) -> bool {
    LEFT_OUT.contains(&namespace) && shell.is_some() && client == shell
}

/// Longest answer of the script that is read, and longest text of it that is passed on.
const MOST_SAID: usize = 64 * 1024;
const LONGEST_TEXT: usize = 300;

/// The script's answer (words ending in a zero byte each) as the line the shell's socket takes (`shell-model/src/
/// screenshot.rs`). `None` for anything that is not a whole answer.
pub fn report_line(said: &[u8]) -> Option<Vec<u8>> {
    let words: Vec<&[u8]> = said.strip_suffix(&[0])?.split(|b| *b == 0).collect();
    let text = |word: &[u8]| String::from_utf8_lossy(word).chars().take(LONGEST_TEXT).collect::<String>();
    match words[..] {
        [b"saved", card, path, note, written] => {
            Some([&b"screenshot"[..], b"saved", card, path, text(note).as_bytes(), written.trim_ascii()].join(&0))
        }
        [b"failed", why] => Some(failed_line(&text(why))),
        _ => None,
    }
}

fn failed_line(why: &str) -> Vec<u8> {
    format!("screenshot\0failed\0{why}").into_bytes()
}

/// Longest folder setting that is looked at.
const LONGEST: usize = 4096;

/// The delays quick settings offers, in seconds (`shell-model/src/screenshot.rs`: the same there).
const DELAYS: [u8; 3] = [0, 3, 10];
/// "Now" waits a moment all the same, so that the panel it was chosen on is gone.
const PANEL_GOES: Duration = Duration::from_millis(400);

/// How long a picture asked for with this delay waits, or `None` for a delay that is not offered.
pub fn delay(seconds: u8) -> Option<Duration> {
    DELAYS.contains(&seconds).then(|| if seconds == 0 { PANEL_GOES } else { Duration::from_secs(seconds.into()) })
}

/// Whether the sender of a request may have a picture taken without a key or a drag: our own shell only. Any program of
/// the person can write to the socket, and the picture lands in a file and on the clipboard, which it could then read.
pub fn may_ask(sender: Option<u32>, shell: Option<u32>) -> bool {
    shell.is_some() && sender == shell
}

/// What a picture is taken of.
#[derive(Debug, Clone, PartialEq)]
pub enum Shot {
    Screen,
    /// A part of the screen, in points.
    Part(Rectangle<i32, Logical>),
    /// One window, by its `ext-foreign-toplevel-list` identifier.
    Window(String),
}

impl Shot {
    /// The way `grim` is told what to take, and whether the pointer is in it (`-c`).
    fn args(&self, pointer: bool) -> Vec<String> {
        let mut args: Vec<String> = if pointer { vec!["-c".into()] } else { Vec::new() };
        match self {
            Shot::Screen => {}
            Shot::Part(r) => args.extend(["-g".into(), geometry(*r)]),
            Shot::Window(ident) => args.extend(["-T".into(), ident.clone()]),
        }
        args
    }
}

fn geometry(r: Rectangle<i32, Logical>) -> String {
    format!("{},{} {}x{}", r.loc.x, r.loc.y, r.size.w, r.size.h)
}

/// The value of `XDG_<name>_DIR` in the text of `user-dirs.dirs`: a whole path, or one under `$HOME`.
pub(crate) fn user_dir(dirs: &str, variable: &str, home: &Path) -> Option<PathBuf> {
    let value = dirs.lines().rev().find_map(|line| {
        let (name, value) = line.trim().split_once('=')?;
        (name.trim() == variable).then(|| value.trim().trim_matches('"'))
    })?;
    match value.strip_prefix("$HOME") {
        Some(rest) => Some(home.join(rest.trim_start_matches('/'))),
        None => Path::new(value).is_absolute().then(|| PathBuf::from(value)),
    }
}

/// `Screenshots` in the person's pictures folder.
pub fn usual_folder(home: &Path, dirs: &str) -> PathBuf {
    user_dir(dirs, "XDG_PICTURES_DIR", home).unwrap_or_else(|| home.join("Pictures")).join("Screenshots")
}

/// The folder the setting names: empty for the usual one, a whole path, or one starting with `~`, `$HOME` or a folder
/// of `user-dirs.dirs` (`$XDG_PICTURES_DIR`, also written `${...}`). `None` when it names no folder.
pub fn folder(setting: &str, home: &Path, dirs: &str) -> Option<PathBuf> {
    if setting.is_empty() {
        return Some(usual_folder(home, dirs));
    }
    if setting.len() > LONGEST || setting.chars().any(char::is_control) {
        return None;
    }
    let (first, rest) = setting.split_once('/').unwrap_or((setting, ""));
    let rest = rest.trim_start_matches('/');
    let under = |base: PathBuf| Some(if rest.is_empty() { base } else { base.join(rest) });
    if first == "~" {
        return under(home.to_path_buf());
    }
    if let Some(name) = first.strip_prefix('$') {
        let name = name.strip_prefix('{').and_then(|n| n.strip_suffix('}')).unwrap_or(name);
        return match name {
            "HOME" => under(home.to_path_buf()),
            "XDG_PICTURES_DIR" => under(user_dir(dirs, name, home).unwrap_or_else(|| home.join("Pictures"))),
            n if n.starts_with("XDG_") && n.ends_with("_DIR") => under(user_dir(dirs, n, home)?),
            _ => None,
        };
    }
    Path::new(setting).is_absolute().then(|| PathBuf::from(setting))
}

pub(crate) fn user_dirs_text(home: &Path) -> String {
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".config"));
    let file = config.join("user-dirs.dirs");
    // a settings file, not a stream: nothing else is read
    let small = std::fs::metadata(&file).is_ok_and(|m| m.is_file() && m.len() < 64 * 1024);
    small.then(|| std::fs::read_to_string(file).ok()).flatten().unwrap_or_default()
}

impl State {
    /// The built-in script, or `ZOHARA_SCREENSHOT`: one program with its arguments, started without a shell so that the
    /// screen is not handed to anything else. It cannot be set in the settings file, which any program of this person
    /// could write.
    /// The second value: whether the command passes the connection on itself (the built-in script does).
    pub fn screenshot_command(&self, shot: &Shot, pointer: bool) -> (Command, bool) {
        let own = std::env::var("ZOHARA_SCREENSHOT").ok();
        let mut words = own.as_deref().unwrap_or_default().split_whitespace();
        if let Some(program) = words.next() {
            // a bare name comes from the system's folders; a name none of them has starts nothing
            let mut c = Command::new(crate::programs::find(program).unwrap_or_else(|| Path::new("/nonexistent").join(program)));
            c.args(words);
            // a program of one's own finds what was chosen in these
            c.env("ZOHARA_POINTER", if pointer { "1" } else { "0" });
            match shot {
                Shot::Screen => {}
                Shot::Part(r) => {
                    c.env("ZOHARA_REGION", geometry(*r));
                }
                Shot::Window(ident) => {
                    c.env("ZOHARA_WINDOW", ident);
                }
            }
            return (c, false);
        }
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let dirs = user_dirs_text(&home);
        let set = &self.config.screenshots;
        let usual = usual_folder(&home, &dirs);
        let chosen = folder(&set.folder, &home, &dirs);
        let note = match chosen {
            Some(_) => "",
            None => "The screenshot folder in the settings is not a folder, so the usual one was used.",
        };
        let flag = |on: bool| if on { "1" } else { "0" };
        // `-p`: nothing in the environment adds to what the script runs (`BASH_ENV`, exported functions)
        let mut c = Command::new("/usr/bin/sh");
        c.arg("-p").arg("-c").arg(SCRIPT).arg("sh").args(shot.args(pointer)).stdout(Stdio::piped());
        c.env("ZOHARA_DISPLAY", &self.socket_name)
            .env("ZOHARA_DIR", chosen.as_ref().unwrap_or(&usual))
            .env("ZOHARA_FALLBACK", &usual)
            .env("ZOHARA_NOTE", note)
            .env("ZOHARA_COPY", flag(set.copy))
            .env("ZOHARA_CARD", flag(set.card));
        (c, true)
    }

    /// Whether a picture for a program leaves this shell surface out.
    pub fn kept_from_pictures(&self, surface: &smithay::desktop::LayerSurface) -> bool {
        let client = surface.wl_surface().client().and_then(|c| c.get_credentials(&self.display_handle).ok());
        left_out(surface.namespace(), client.and_then(|c| u32::try_from(c.pid).ok()), self.shell.pid())
    }

    /// Sends the running shell a line. Sent by this process itself: the shell takes a report of a picture from nobody
    /// else. Never waits for a shell that does not read. False when it was not sent.
    pub(crate) fn tell_shell(&self, line: &[u8]) -> bool {
        let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") else { return false };
        let Some(display) = Path::new(&self.socket_name).file_name() else { return false };
        let mut name = std::ffi::OsString::from("zohara-shell-");
        name.push(display);
        name.push(".sock");
        let sent = UnixDatagram::unbound().and_then(|socket| {
            socket.set_nonblocking(true)?;
            socket.send_to(line, Path::new(&runtime).join(name))
        });
        if let Err(e) = &sent {
            eprintln!("zohara-session: the shell was not told: {e}");
        }
        sent.is_ok()
    }

    /// Reads what the screenshot script says, and passes it on when it has said all.
    fn await_report(&mut self, said: ChildStdout) {
        let mut heard = Vec::new();
        let source = Generic::new(File::from(OwnedFd::from(said)), Interest::READ, Mode::Level);
        let added = self.handle.insert_source(source, move |_, file, state| {
            let mut buffer = [0u8; 4096];
            let mut from: &File = file;
            // one read for each time there is something: it does not wait
            Ok(match from.read(&mut buffer) {
                Ok(n) if n > 0 && heard.len() + n <= MOST_SAID => {
                    heard.extend_from_slice(&buffer[..n]);
                    PostAction::Continue
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => PostAction::Continue,
                _ => {
                    if let Some(line) = report_line(&heard) {
                        state.tell_shell(&line);
                    }
                    PostAction::Remove
                }
            })
        });
        if let Err(e) = added {
            eprintln!("zohara-session: the screenshot will not be reported: {e}");
        }
    }

    /// Alt+Print: the window in use alone, drawn by itself. One kept out of captures gives no picture, and that is said.
    pub fn screenshot_window(&mut self) {
        let Some(window) = self.focused_window().filter(|_| !self.lock.locked) else { return };
        let Some(toplevel) = window.toplevel() else { return };
        if crate::windows::hidden_from_capture(&window) {
            self.say_no_screenshot("This window is kept out of screenshots.");
            return;
        }
        match self.foreign.identifier_of(toplevel.wl_surface()) {
            Some(ident) => self.take_screenshot(&Shot::Window(ident)),
            None => self.say_no_screenshot("This window cannot be pictured yet."),
        }
    }

    /// Tells the shell that there is no picture, and why.
    pub(crate) fn say_no_screenshot(&mut self, why: &str) {
        eprintln!("zohara-session: no screenshot: {why}");
        self.tell_shell(&failed_line(why));
    }

    /// A picture of the screen after a delay. A new request takes the place of one still waiting.
    pub fn screenshot_later(&mut self, wait: Duration) {
        self.forget_delayed_screenshot();
        if self.lock.locked {
            return;
        }
        let added = self.handle.insert_source(Timer::from_duration(wait), |_, _, state| {
            // the source goes by itself
            state.delayed_shot = None;
            state.take_screenshot(&Shot::Screen);
            TimeoutAction::Drop
        });
        match added {
            Ok(token) => self.delayed_shot = Some(token),
            Err(e) => eprintln!("zohara-session: no screenshot: {e}"),
        }
    }

    /// Gives up a picture that is waiting (the screen locks: it must not be taken after the unlock either).
    pub fn forget_delayed_screenshot(&mut self) {
        if let Some(token) = self.delayed_shot.take() {
            self.handle.remove(token);
        }
    }

    /// Takes a picture now. Not behind the lock.
    pub fn take_screenshot(&mut self, shot: &Shot) {
        self.take_screenshot_with(shot, false);
    }

    /// A picture of `shot`, with the pointer in it or not.
    pub fn take_screenshot_with(&mut self, shot: &Shot, pointer: bool) {
        if self.lock.locked {
            return;
        }
        let (command, names_socket) = self.screenshot_command(shot, pointer);
        if let Some(said) = self.spawn_with_capture(command, names_socket) {
            self.await_report(said);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIRS: &str = "# a comment\nXDG_PICTURES_DIR=\"$HOME/Bilder\"\nXDG_DOCUMENTS_DIR=\"/data/docs\"\nXDG_MUSIC_DIR=\"relative\"\n";

    fn at(setting: &str) -> Option<PathBuf> {
        folder(setting, Path::new("/home/me"), DIRS)
    }

    #[test]
    fn the_usual_folder_is_in_the_pictures_folder() {
        assert_eq!(at(""), Some("/home/me/Bilder/Screenshots".into()));
        assert_eq!(usual_folder(Path::new("/home/me"), ""), PathBuf::from("/home/me/Pictures/Screenshots"));
    }

    #[test]
    fn tilde_and_xdg_folders_are_understood() {
        for (setting, wanted) in [
            ("~", "/home/me"),
            ("~/Shots", "/home/me/Shots"),
            ("$HOME/a b", "/home/me/a b"),
            ("/srv/shots", "/srv/shots"),
            ("$XDG_PICTURES_DIR", "/home/me/Bilder"),
            ("${XDG_DOCUMENTS_DIR}/s", "/data/docs/s"),
        ] {
            assert_eq!(at(setting), Some(wanted.into()), "{setting}");
        }
    }

    #[test]
    fn what_names_no_folder_is_refused() {
        for bad in ["Shots", "./x", "~other/x", "$PATH/x", "$XDG_VIDEOS_DIR", "$XDG_MUSIC_DIR", "/a\nb"] {
            assert_eq!(at(bad), None, "{bad:?}");
        }
        assert_eq!(at(&format!("/{}", "x".repeat(LONGEST))), None);
    }

    #[test]
    fn only_the_shells_card_is_left_out_of_pictures() {
        assert!(left_out(CARD, Some(7), Some(7)));
        assert!(!left_out(CARD, Some(8), Some(7)), "another program that took the name");
        assert!(!left_out(CARD, None, Some(7)));
        assert!(!left_out(CARD, Some(8), None), "no shell of our own, or it has stopped: nothing is left out");
        assert!(!left_out(CARD, None, None));
        assert!(left_out(ADMIN, Some(7), Some(7)), "the administrator dialog is left out too");
        assert!(left_out(SHARE, Some(7), Some(7)), "the picker for screen sharing is left out too");
        assert!(!left_out(ADMIN, Some(8), Some(7)), "another program that took the dialog's name");
        assert!(!left_out("zohara-notifications", Some(7), Some(7)));
        assert!(!left_out("zohara-notifications", Some(7), Some(7)));
    }

    #[test]
    fn only_the_offered_delays_are_taken_and_now_waits_for_the_panel() {
        assert_eq!(delay(0), Some(PANEL_GOES));
        assert_eq!(delay(3), Some(Duration::from_secs(3)));
        assert_eq!(delay(10), Some(Duration::from_secs(10)));
        assert_eq!(delay(1), None);
    }

    #[test]
    fn only_our_shell_may_ask_for_a_picture_without_a_key() {
        assert!(may_ask(Some(7), Some(7)));
        assert!(!may_ask(Some(8), Some(7)));
        assert!(!may_ask(None, Some(7)));
        assert!(!may_ask(Some(7), None), "without a shell of our own nobody may");
        assert!(!may_ask(None, None));
    }

    #[test]
    fn grim_is_told_what_to_take() {
        assert!(Shot::Screen.args(false).is_empty());
        assert_eq!(Shot::Screen.args(true), ["-c"]);
        let part = Rectangle::new((10, 20).into(), (30, 40).into());
        assert_eq!(Shot::Part(part).args(false), ["-g", "10,20 30x40"]);
        assert_eq!(Shot::Part(part).args(true), ["-c", "-g", "10,20 30x40"]);
        assert_eq!(Shot::Window("abc".into()).args(false), ["-T", "abc"]);
    }

    #[test]
    fn the_script_gives_the_private_connection_to_grim_alone() {
        // every program the script starts before the connection is closed has it closed for itself
        let before = SCRIPT.split("\nexec 3<&-\n").next().unwrap();
        for line in before.lines().filter(|l| ["mkdir ", "date ", "/rm -f"].iter().any(|p| l.contains(p))) {
            assert!(line.contains("3<&-"), "{line}");
        }
        assert_eq!(SCRIPT.matches("WAYLAND_SOCKET=3").count(), 1);
    }

    #[test]
    fn every_program_of_the_script_is_named_by_its_whole_path() {
        for program in ["grim", "mkdir", "date", "rm", "stat", "wl-copy"] {
            for (at, _) in SCRIPT.match_indices(&format!("{program} ")) {
                let before = &SCRIPT[..at];
                // the word in the middle of another, or in a message, is not a program that is run
                let word = before.chars().next_back().is_none_or(|c| !c.is_alphanumeric() && c != '-' && c != '_');
                assert!(!word || before.ends_with("/usr/bin/"), "{program} is run by name: {}", &SCRIPT[at.saturating_sub(40)..at + 20]);
            }
            assert!(SCRIPT.contains(&format!("/usr/bin/{program} ")), "{program}");
        }
    }

    /// The script with `grim` and `date` played by shell functions: the words it answers.
    fn run(dir: &Path, grim: &str) -> Vec<String> {
        // the whole paths are taken off here alone, so that the functions stand in
        let script = SCRIPT.replace("/usr/bin/grim", "grim").replace("/usr/bin/date", "date");
        let fake = format!("date() {{ echo '2026-01-02 03-04-05'; }}\ngrim() {{ for f; do :; done; {grim}; }}\n{script}");
        let out = Command::new("sh")
            .args(["-c", &fake, "sh"])
            .env("ZOHARA_DIR", dir)
            .env("ZOHARA_FALLBACK", dir)
            .env("ZOHARA_NOTE", "")
            .env("ZOHARA_COPY", "0")
            .env("ZOHARA_CARD", "1")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let line = report_line(&out.stdout).expect("a whole answer");
        String::from_utf8(line).unwrap().split('\0').map(str::to_owned).collect()
    }

    #[test]
    fn the_script_never_writes_over_a_name_and_says_which_file_it_wrote() {
        use std::os::unix::fs::MetadataExt;
        let top = std::env::temp_dir().join(format!("zohara-shots-{}", std::process::id()));
        // nothing in a folder's name is read by the shell
        let dir = top.join("a 'b\" $(touch oops) `c` -d");
        std::fs::create_dir_all(&dir).unwrap();
        let first = dir.join("Screenshot 2026-01-02 03-04-05.png");
        std::os::unix::fs::symlink(top.join("victim"), &first).unwrap();

        let two = run(&dir, "printf one >\"$f\"");
        let second = dir.join("Screenshot 2026-01-02 03-04-05 (2).png");
        assert_eq!(two[..4], ["screenshot".to_owned(), "saved".into(), "1".into(), second.to_str().unwrap().into()]);
        assert!(!top.join("victim").exists(), "a link with the name is not written through");
        let m = std::fs::metadata(&second).unwrap();
        assert_eq!(two[5], format!("{} {} {} {}", m.dev(), m.ino(), m.len(), m.mtime()));

        let three = run(&dir, "printf two >\"$f\"");
        assert!(three[3].ends_with(" (3).png"), "{three:?}");
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "one");

        for grim in ["printf half >\"$f\"; echo 'no space'; return 1", "return 0"] {
            let failed = run(&dir, grim);
            assert_eq!(failed[1], "failed", "{failed:?}");
            assert!(!dir.join("Screenshot 2026-01-02 03-04-05 (4).png").exists(), "no half or empty file stays");
        }
        std::fs::remove_dir_all(&top).unwrap();
    }

    #[test]
    fn only_a_whole_answer_is_passed_on() {
        assert_eq!(report_line(b"failed\0no\0"), Some(b"screenshot\0failed\0no".to_vec()));
        for bad in [&b"failed\0no"[..], b"", b"saved\0x\0", b"toggle\0x\0"] {
            assert_eq!(report_line(bad), None, "{bad:?}");
        }
        let long = [&b"failed\0"[..], &[b'x'; 5000], b"\0"].concat();
        assert_eq!(report_line(&long).unwrap().len(), "screenshot\0failed\0".len() + LONGEST_TEXT);
    }
}
