//! The programs that start with the session, from the usual autostart folders (the Desktop Application Autostart
//! Specification): `~/.config/autostart`, then `autostart` in each folder of `XDG_CONFIG_DIRS` (`/etc/xdg`). A file in an
//! earlier folder takes the place of one with the same name in a later one, and `Hidden=true` there switches it off.
//! Started once, a moment after the session's own programs, so that the bar's tray is there for them. `--autostart`
//! turns it on; `zohara-session-start` gives it.

use std::{
    collections::BTreeSet,
    ffi::OsString,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use smithay::reexports::calloop::timer::{TimeoutAction, Timer};

use crate::{key_hints::quote, state::State};

/// How long after the session's own programs these are started.
const REST: Duration = Duration::from_secs(3);
const LOOK: Duration = Duration::from_millis(500);
/// Larger files are not desktop entries, and more of them than this are not looked at.
const MOST_BYTES: u64 = 256 * 1024;
const MOST_FILES: usize = 256;
/// The name of this desktop where `XDG_CURRENT_DESKTOP` does not say one.
const DESKTOP: &str = "Zohara";
/// Entries of the system that are not limited to a desktop but do what this one does itself, or set up Plasma: a second
/// network icon, a second tray (only one program can be it), a second sign for the microphone, Plasma's theme and start
/// button. A file of the same name in the person's own folder is started all the same.
const NOT_HERE: [&str; 5] =
    ["nm-applet.desktop", "xapp-sn-watcher.desktop", "zohara-branding.desktop", "zohara-privacy-indicator.desktop", "zohara-setup-desktop.desktop"];

/// The folders, the person's own first.
fn folders(config: Option<OsString>, home: Option<OsString>, dirs: Option<OsString>) -> Vec<PathBuf> {
    let absolute = |p: OsString| Some(PathBuf::from(p)).filter(|p| p.is_absolute());
    let own = config.and_then(absolute).or_else(|| home.and_then(absolute).map(|h| h.join(".config")));
    let system: Vec<PathBuf> = dirs.map(|d| std::env::split_paths(&d).filter(|p| p.is_absolute()).collect()).unwrap_or_default();
    let system = if system.is_empty() { vec![PathBuf::from("/etc/xdg")] } else { system };
    own.into_iter().chain(system).map(|d| d.join("autostart")).collect()
}

/// What an entry's `[Desktop Entry]` group says, as far as it matters here.
#[derive(Debug, Default, PartialEq)]
struct Entry {
    exec: String,
    try_exec: String,
    /// The folder it is started in.
    path: String,
    terminal: bool,
    off: bool,
    only_in: Option<Vec<String>>,
    not_in: Vec<String>,
}

/// Takes the general escapes of a value away: `\s`, `\n`, `\t`, `\r` and `\\`.
fn unescaped(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            // not an escape of this level: the command's own quoting may know it
            Some(other) => out.extend(['\\', other]),
            None => out.push('\\'),
        }
    }
    out
}

fn parse(text: &str) -> Entry {
    let mut entry = Entry::default();
    let mut inside = false;
    let list = |v: &str| v.split(';').map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect::<Vec<_>>();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[Desktop Entry]";
            continue;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| inside && !line.starts_with('#')) else { continue };
        let value = value.trim();
        match key.trim() {
            "Exec" => entry.exec = unescaped(value),
            "TryExec" => entry.try_exec = unescaped(value),
            "Path" => entry.path = unescaped(value),
            "Terminal" => entry.terminal = value == "true",
            "Hidden" => entry.off |= value == "true",
            // how the settings of several desktops switch an entry off
            "X-GNOME-Autostart-enabled" => entry.off |= value == "false",
            "Type" => entry.off |= value != "Application",
            "OnlyShowIn" => entry.only_in = Some(list(value)),
            "NotShowIn" => entry.not_in = list(value),
            _ => {}
        }
    }
    entry
}

impl Entry {
    /// Whether it is for this desktop: `current` is `XDG_CURRENT_DESKTOP`, names with colons between.
    fn wanted(&self, current: &str) -> bool {
        let mut here: Vec<&str> = current.split(':').filter(|n| !n.is_empty()).collect();
        if here.is_empty() {
            here.push(DESKTOP);
        }
        let named = |list: &[String]| list.iter().any(|n| here.contains(&n.as_str()));
        !self.off && !self.exec.is_empty() && self.only_in.as_ref().is_none_or(|l| named(l)) && !named(&self.not_in)
    }

    /// The line for `sh` that starts it, or None when its command cannot be read.
    fn command(&self, terminal: &str) -> Option<String> {
        let words = words(&self.exec)?;
        let program: Vec<String> = words.iter().map(|w| quote(w)).collect();
        let start = if self.terminal { format!("exec {terminal} -e {}", program.join(" ")) } else { format!("exec {}", program.join(" ")) };
        Some(if self.path.starts_with('/') { format!("cd {} && {start}", quote(&self.path)) } else { start })
    }
}

/// The program and its arguments: the specification's quoting read, and its field codes (`%U` and the like) taken out,
/// since nothing is opened with it.
fn words(exec: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut chars = exec.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        if chars.peek().is_none() {
            break;
        }
        let (mut word, mut code, mut quoted) = (String::new(), false, false);
        while let Some(c) = chars.next_if(|c| !c.is_whitespace()) {
            match c {
                '"' => {
                    quoted = true;
                    loop {
                        match chars.next()? {
                            '"' => break,
                            '\\' => word.push(chars.next()?),
                            c => word.push(c),
                        }
                    }
                }
                '%' => match chars.next() {
                    Some('%') => word.push('%'),
                    _ => code = true,
                },
                '\\' => word.push(chars.next()?),
                c => word.push(c),
            }
        }
        if !word.is_empty() || quoted || !code {
            words.push(word);
        }
    }
    (words.first().is_some_and(|w| !w.is_empty())).then_some(words)
}

/// Whether a program can be started: a whole path, or a name in one of the folders of `path` (the PATH variable).
fn can_run(program: &str, path: Option<&OsString>) -> bool {
    let runs = |p: &Path| fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    if program.contains('/') {
        return runs(Path::new(program));
    }
    path.is_some_and(|p| std::env::split_paths(p).any(|dir| dir.is_absolute() && runs(&dir.join(program))))
}

/// The files of the folders, each name once: the first folder that has it decides.
fn files(folders: &[PathBuf]) -> Vec<PathBuf> {
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for folder in folders {
        let Ok(read) = fs::read_dir(folder) else { continue };
        let mut here: Vec<PathBuf> = read.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "desktop")).collect();
        here.sort();
        found.extend(here.into_iter().filter(|p| p.file_name().is_some_and(|n| seen.insert(n.to_owned()))));
    }
    found.truncate(MOST_FILES);
    found
}

/// Whether an entry is left out here though it does not say so itself (see `NOT_HERE`). `own` is the person's folder.
fn left_out(file: &Path, own: Option<&PathBuf>) -> bool {
    file.parent() != own.map(PathBuf::as_path) && file.file_name().and_then(|n| n.to_str()).is_some_and(|n| NOT_HERE.contains(&n))
}

/// The commands to start, each with its file's name. The first folder is the person's own.
fn commands(folders: &[PathBuf], current: &str, terminal: &str, path: Option<&OsString>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for file in files(folders).into_iter().filter(|f| !left_out(f, folders.first())) {
        // a link to nothing is how some switch a system's entry off
        if !fs::metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= MOST_BYTES) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&file) else { continue };
        let entry = parse(&text);
        if !entry.wanted(current) || (!entry.try_exec.is_empty() && !can_run(&entry.try_exec, path)) {
            continue;
        }
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match entry.command(terminal) {
            Some(command) => out.push((name, command)),
            None => eprintln!("autostart: {name}: its command cannot be read"),
        }
    }
    out
}

impl State {
    /// Starts the programs of the autostart folders, once, a moment after the session's own.
    pub fn watch_autostart(&mut self) {
        let mut ready: Option<Instant> = None;
        let added = self.handle.insert_source(Timer::from_duration(LOOK), move |_, _, state| {
            let busy = !state.pending_run.is_empty() || state.space.outputs().next().is_none() || state.x11.to_start() || state.x11.holds_programs();
            if busy || ready.get_or_insert_with(Instant::now).elapsed() < REST {
                return TimeoutAction::ToDuration(LOOK);
            }
            state.start_autostart();
            TimeoutAction::Drop
        });
        if let Err(e) = added {
            eprintln!("zohara-session: the autostart programs are not started: {e}");
        }
    }

    fn start_autostart(&mut self) {
        let var = |name: &str| std::env::var_os(name);
        let folders = folders(var("XDG_CONFIG_HOME"), var("HOME"), var("XDG_CONFIG_DIRS"));
        let current = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        for (name, command) in commands(&folders, &current, &self.terminal(), var("PATH").as_ref()) {
            eprintln!("autostart: {name}");
            self.spawn(&command);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(lines: &str) -> Entry {
        parse(&format!("[Desktop Entry]\nType=Application\nName=X\n{lines}\n"))
    }

    fn split(exec: &str) -> Option<Vec<String>> {
        words(exec)
    }

    #[test]
    fn the_persons_folder_comes_before_the_systems() {
        let of = |c: Option<&str>, h: Option<&str>, d: Option<&str>| folders(c.map(Into::into), h.map(Into::into), d.map(Into::into));
        let paths = |list: &[&str]| list.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(of(None, Some("/home/a"), None), paths(&["/home/a/.config/autostart", "/etc/xdg/autostart"]));
        assert_eq!(of(Some("/c"), Some("/home/a"), Some("/x:rel:/y")), paths(&["/c/autostart", "/x/autostart", "/y/autostart"]));
        assert_eq!(of(Some("rel"), None, Some("")), paths(&["/etc/xdg/autostart"]));
    }

    #[test]
    fn an_entry_says_where_it_is_wanted() {
        assert!(entry("Exec=a").wanted("Zohara"));
        assert!(!entry("Exec=a\nOnlyShowIn=KDE;GNOME;").wanted("Zohara"));
        assert!(entry("Exec=a\nOnlyShowIn=KDE;Zohara;").wanted("Zohara"));
        assert!(entry("Exec=a\nOnlyShowIn=Zohara").wanted(""), "this desktop, where nothing says another");
        assert!(!entry("Exec=a\nNotShowIn=Zohara;").wanted("Zohara"));
        assert!(entry("Exec=a\nOnlyShowIn=B;").wanted("A:B"));
        for off in ["Hidden=true", "X-GNOME-Autostart-enabled=false", "Type=Link"] {
            assert!(!entry(&format!("Exec=a\n{off}")).wanted("Zohara"), "{off}");
        }
        assert!(!entry("").wanted("Zohara"), "nothing to start");
        assert_eq!(parse("Exec=before\n[Other]\nExec=x\n[Desktop Entry]\n#Exec=c\nExec = y z\n[Desktop Action n]\nExec=n\n").exec, "y z");
    }

    #[test]
    fn a_command_is_read_with_its_quotes_and_without_its_codes() {
        let own = |list: &[&str]| Some(list.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>());
        assert_eq!(split("app --hidden %U"), own(&["app", "--hidden"]));
        assert_eq!(split("app  --file=%f 100%%"), own(&["app", "--file=", "100%"]));
        assert_eq!(split(r#""/opt/My App/run" "a \"b\" \$c" """#), own(&["/opt/My App/run", r#"a "b" $c"#, ""]));
        for bad in ["", "   ", "\"open", "%U", "\"\" a"] {
            assert_eq!(split(bad), None, "{bad:?}");
        }
        assert_eq!(entry(r"Exec=app a\sb").exec, "app a b");
    }

    #[test]
    fn the_shell_reads_nothing_in_a_command() {
        assert_eq!(entry("Exec=app $(rm) `x` it's;y").command("foot").unwrap(), r"exec 'app' '$(rm)' '`x`' 'it'\''s;y'");
        assert_eq!(entry("Exec=htop\nTerminal=true").command("foot").unwrap(), "exec foot -e 'htop'");
        assert_eq!(entry("Exec=a\nPath=/opt/a b").command("foot").unwrap(), "cd '/opt/a b' && exec 'a'");
        assert_eq!(entry("Exec=a\nPath=rel").command("foot").unwrap(), "exec 'a'");
    }

    #[test]
    fn the_first_folder_decides_for_a_name_and_only_what_is_there_is_started() {
        let dir = std::env::temp_dir().join(format!("zohara-autostart-{}", std::process::id()));
        let (own, system) = (dir.join("own"), dir.join("system"));
        fs::create_dir_all(&own).unwrap();
        fs::create_dir_all(&system).unwrap();
        let put = |folder: &Path, name: &str, lines: &str| fs::write(folder.join(name), format!("[Desktop Entry]\nType=Application\n{lines}\n")).unwrap();
        put(&system, "b.desktop", "Exec=system-b");
        put(&system, "a.desktop", "Exec=system-a");
        put(&system, "c.desktop", "Exec=c\nTryExec=/no/such/program");
        put(&system, "d.desktop", "Exec=d\nTryExec=sh");
        put(&system, "notes.txt", "Exec=never");
        put(&system, "nm-applet.desktop", "Exec=nm-applet");
        put(&system, "zohara-branding.desktop", "Exec=branding");
        put(&own, "zohara-branding.desktop", "Exec=own-branding");
        put(&own, "a.desktop", "Hidden=true");
        put(&own, "z.desktop", "Exec=own-z");
        std::os::unix::fs::symlink("/dev/null", own.join("b.desktop")).unwrap();
        let path = OsString::from("/usr/bin:/bin");
        let got = commands(&[own, system, dir.join("none")], "Zohara", "foot", Some(&path));
        let names: Vec<&str> = got.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["z.desktop", "zohara-branding.desktop", "d.desktop"], "the system's nm-applet is left out");
        assert_eq!((got[0].1.as_str(), got[1].1.as_str()), ("exec 'own-z'", "exec 'own-branding'"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
