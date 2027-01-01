//! What `logind` can do here, and which programs hold back a sleep or a shutdown. Asked through `busctl`, so the GTK
//! thread must not call the functions that wait. `ZOHARA_LOGIND_BUS` names another bus (tests, a stand-in `logind`).

use std::{process::Command, sync::OnceLock};

/// The most of an answer that is read, and the most programs named from it.
const LONGEST: usize = 256 * 1024;
const MOST: usize = 16;

/// A program that asks `logind` not to sleep or not to shut down, in words safe to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blocker {
    pub who: String,
    pub why: String,
}

/// Which of the two extra entries the machine has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Can {
    pub hibernate: bool,
    pub firmware: bool,
}

static CAN: OnceLock<Can> = OnceLock::new();

/// Asks once, on a thread of its own. Until the answer is there nothing extra is offered.
pub fn ask_in_background() {
    std::thread::spawn(|| {
        let yes = |method| call(method).is_some_and(|out| says_yes(&out));
        let _ = CAN.set(Can { hibernate: yes("CanHibernate"), firmware: yes("CanRebootToFirmwareSetup") });
    });
}

/// The answer as far as it is known.
pub fn can() -> Can {
    CAN.get().copied().unwrap_or_default()
}

/// The programs that block `what` ("sleep" or "shutdown"). Waits for `busctl`. None when `logind` could not be asked.
pub fn blockers(what: &str) -> Option<Vec<Blocker>> {
    call("ListInhibitors").map(|out| blockers_from(&out, what))
}

fn call(method: &str) -> Option<String> {
    let mut command = Command::new("busctl");
    match std::env::var("ZOHARA_LOGIND_BUS") {
        Ok(address) => command.arg(format!("--address={address}")),
        Err(_) => command.arg("--system"),
    };
    let out = command
        .args(["--timeout=3", "--json=short", "call", "org.freedesktop.login1", "/org/freedesktop/login1"])
        .args(["org.freedesktop.login1.Manager", method])
        .output()
        .ok()?;
    (out.status.success() && out.stdout.len() <= LONGEST).then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Whether a `Can...` answer is "yes" ("challenge", which needs a password, is not offered).
fn says_yes(json: &str) -> bool {
    data_strings(json).first().is_some_and(|answer| answer == "yes")
}

/// From `ListInhibitors` (`a(ssssuu)`: what, who, why, mode, uid, pid): those in "block" mode that name `what`. Delay
/// locks only take a moment, and our own are not somebody else's wish. Junk gives an empty list.
pub fn blockers_from(json: &str, what: &str) -> Vec<Blocker> {
    let strings = data_strings(json);
    if strings.len() % 4 != 0 {
        return Vec::new();
    }
    let words = |text: &str, unnamed: &str| {
        if text.trim().is_empty() { unnamed.to_owned() } else { shell_model::session_end::clean_title(text) }
    };
    strings
        .chunks_exact(4)
        .filter(|row| row[3] == "block" && row[1] != "Zohara" && row[0].split(':').any(|w| w == what))
        .take(MOST)
        .map(|row| Blocker { who: words(&row[1], "A program"), why: words(&row[2], "no reason given") })
        .collect()
}

/// Every string inside the `data` of a `busctl --json` answer, in order. An unfinished string gives none at all.
fn data_strings(json: &str) -> Vec<String> {
    let Some((_, data)) = json.split_once("\"data\":") else { return Vec::new() };
    let mut out = Vec::new();
    let mut chars = data.chars();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut text = String::new();
        loop {
            match chars.next() {
                None => return Vec::new(),
                Some('"') => break,
                Some('\\') => match chars.next() {
                    None => return Vec::new(),
                    Some('n') => text.push('\n'),
                    Some('t') => text.push('\t'),
                    Some('r' | 'b' | 'f') => text.push(' '),
                    Some('u') => {
                        let hex: String = chars.by_ref().take(4).collect();
                        let code = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32);
                        text.push(code.unwrap_or('\u{fffd}'));
                    }
                    Some(other) => text.push(other),
                },
                Some(other) => text.push(other),
            }
        }
        out.push(text);
    }
    out
}

/// Whether `/etc/passwd` lists more than one person who can sign in: only then is Switch user offered.
pub fn several_people(passwd: &str) -> bool {
    let person = |line: &&str| {
        let parts: Vec<&str> = line.split(':').collect();
        let uid = parts.get(2).and_then(|u| u.parse::<u32>().ok()).unwrap_or(0);
        let shell = parts.get(6).copied().unwrap_or_default();
        (1000..60000).contains(&uid) && !shell.ends_with("/nologin") && !shell.ends_with("/false")
    };
    passwd.lines().filter(person).count() > 1
}

/// `several_people` of this computer.
pub fn can_switch_user() -> bool {
    std::fs::read_to_string("/etc/passwd").is_ok_and(|p| several_people(&p))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(rows: &str) -> String {
        format!("{{\"type\":\"a(ssssuu)\",\"data\":[[{rows}]]}}")
    }

    #[test]
    fn only_other_programs_blocks_of_the_thing_asked_are_named() {
        let json = list(
            "[\"shutdown:sleep\",\"Backup\",\"Copying files\",\"block\",1000,5],\
             [\"sleep\",\"UPower\",\"Pause device polling\",\"delay\",0,1],\
             [\"idle\",\"Player\",\"playing\",\"block\",1000,2],\
             [\"handle-power-key:handle-lid-switch\",\"KDE\",\"keys\",\"block\",1000,3],\
             [\"sleep\",\"Zohara\",\"lock first\",\"block\",1000,4],\
             [\"shutdown\",\"Burner\",\"Writing a disc\",\"block\",1000,6]",
        );
        let who = |what| blockers_from(&json, what).into_iter().map(|b| b.who).collect::<Vec<_>>();
        assert_eq!(who("sleep"), ["Backup"]);
        assert_eq!(who("shutdown"), ["Backup", "Burner"]);
        assert_eq!(blockers_from(&json, "sleep")[0].why, "Copying files");
    }

    #[test]
    fn hostile_words_are_cleaned_and_cut_and_the_list_is_short() {
        let row = format!("[\"sleep\",\"a\\nb\\u202e\\u0007\",\"{}\",\"block\",1,1]", "w".repeat(500));
        let found = blockers_from(&list(&row), "sleep");
        assert_eq!(found[0].who, "a b");
        assert_eq!(found[0].why.chars().count(), shell_model::session_end::TITLE_CHARS);
        let empty = blockers_from(&list("[\"sleep\",\"\",\"say \\\"no\\\"\",\"block\",1,1]"), "sleep");
        assert_eq!((empty[0].who.as_str(), empty[0].why.as_str()), ("A program", "say \"no\""));
        let many = vec!["[\"sleep\",\"p\",\"q\",\"block\",1,1]"; 40].join(",");
        assert_eq!(blockers_from(&list(&many), "sleep").len(), MOST);
    }

    #[test]
    fn junk_gives_an_empty_list() {
        for junk in ["", "nonsense", "{\"data\":", "{\"data\":[[[\"sleep\",\"a", &list("[\"sleep\",\"a\",\"b\",1,1]"), &list("")] {
            assert!(blockers_from(junk, "sleep").is_empty(), "{junk}");
        }
    }

    #[test]
    fn only_a_plain_yes_offers_an_entry() {
        assert!(says_yes("{\"type\":\"s\",\"data\":[\"yes\"]}"));
        for no in ["{\"type\":\"s\",\"data\":[\"challenge\"]}", "{\"type\":\"s\",\"data\":[\"na\"]}", "yes", ""] {
            assert!(!says_yes(no), "{no}");
        }
        assert_eq!(Can::default(), Can { hibernate: false, firmware: false });
    }
}
