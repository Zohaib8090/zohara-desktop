//! Administrator password requests (polkit's authentication agent): what the helper says, which user a request is for,
//! how long a request may wait, and which text the dialog shows. Everything polkit, a program or the helper sends is
//! text of its own choosing, so each of it is bounded here. The password is never kept by this module: it is a byte
//! vector that the caller wipes after use. Pure logic, no bus and no display.

use std::collections::VecDeque;

/// The longest message shown, in characters.
pub const MOST_MESSAGE: usize = 400;
/// The longest action, detail, user name or program text shown, in characters.
pub const MOST_TEXT: usize = 300;
/// The longest cookie polkit may send (it is a short random text).
pub const MOST_COOKIE: usize = 256;
/// The longest line the helper may send; a longer one is not read.
pub const MOST_LINE: usize = 4096;
/// The longest password passed on to the helper, in bytes.
pub const MOST_ANSWER: usize = 1024;
/// Most detail lines shown under Details.
pub const MOST_DETAILS: usize = 8;
/// Most identities (users) offered for one request.
pub const MOST_USERS: usize = 8;
/// Most requests that may wait behind the one on the screen.
pub const MOST_WAITING: usize = 4;
/// Allow does nothing for this long after the dialog shows, so that a key held from before does not pass.
pub const ALLOW_WAIT_MS: u64 = 500;
/// How long one answer of the helper may take, in seconds.
pub const HELPER_SECS: u64 = 120;
/// The socket of the helper that polkit's agents use (socket-activated), and the setuid helper as a fallback.
pub const SOCKET: &str = "/run/polkit/agent-helper.socket";
pub const HELPER: &str = "/usr/lib/polkit-1/polkit-agent-helper-1";

/// What the dialog says when the password was not right.
pub const WRONG: &str = "That password is not right. Try again.";
/// What the dialog says when a password cannot be sent (a line break or an empty one).
pub const BAD_ANSWER: &str = "That cannot be used as a password here.";

/// Characters that reorder the text around them: a program could use them to make a path or a message read as another.
fn reorders(c: char) -> bool {
    matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Text with its control characters and line breaks turned into single spaces, its ends cut, and at most `most`
/// characters. Characters that change the reading order are dropped.
pub fn clean_text(text: &str, most: usize) -> String {
    let mut out = String::new();
    let mut count = 0;
    let mut space = false;
    for c in text.chars().filter(|c| !reorders(*c)) {
        if c.is_whitespace() || c.is_control() {
            space = !out.is_empty();
            continue;
        }
        if count >= most {
            break;
        }
        if space && count + 1 < most {
            out.push(' ');
            count += 1;
        }
        space = false;
        out.push(c);
        count += 1;
    }
    out
}

/// The same, but a text that is too long says so and keeps its end too: a long harmless start must not hide what follows.
pub fn cut_text(text: &str, most: usize) -> String {
    let whole = clean_text(text, usize::MAX);
    let count = whole.chars().count();
    if count <= most {
        return whole;
    }
    let (start, end) = (most * 2 / 3, most / 3);
    let first: String = whole.chars().take(start).collect();
    let last: String = whole.chars().skip(count - end).collect();
    format!("{first} [... {} characters left out ...] {last}", count - start - end)
}

/// One line the helper sends, as the dialog needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// a question with its answer hidden (a password)
    Hidden(String),
    /// a question whose answer is shown (a code)
    Shown(String),
    /// a message the helper gives about an error
    Error(String),
    /// a message for the person
    Info(String),
    /// the password was right and the request is granted
    Success,
    /// the password was not right, or the helper gave up
    Failure,
    /// anything else, or a line too long to read
    Other,
}

/// Reads one line of the helper: `PAM_PROMPT_ECHO_OFF text`, `PAM_PROMPT_ECHO_ON text`, `PAM_ERROR_MSG text`,
/// `PAM_TEXT_INFO text`, or `SUCCESS` and `FAILURE` on their own.
pub fn helper_line(line: &str) -> Line {
    if line.len() > MOST_LINE {
        return Line::Other;
    }
    let line = line.trim_end_matches(['\r', '\n']);
    match line {
        "SUCCESS" => return Line::Success,
        "FAILURE" => return Line::Failure,
        _ => {}
    }
    let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
    let text = clean_text(&unescape(rest), MOST_MESSAGE);
    match word {
        "PAM_PROMPT_ECHO_OFF" => Line::Hidden(text),
        "PAM_PROMPT_ECHO_ON" => Line::Shown(text),
        "PAM_ERROR_MSG" => Line::Error(text),
        "PAM_TEXT_INFO" => Line::Info(text),
        _ => Line::Other,
    }
}

/// The helper writes its text escaped (`g_strescape`): a backslash and a letter, or up to three octal digits for each
/// byte that is not plain ASCII. A translated question is read back here.
pub fn unescape(text: &str) -> String {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.bytes().peekable();
    while let Some(byte) = bytes.next() {
        if byte != b'\\' {
            out.push(byte);
            continue;
        }
        match bytes.next() {
            Some(first @ b'0'..=b'7') => {
                let mut value = u32::from(first - b'0');
                for _ in 0..2 {
                    let Some(next) = bytes.next_if(|b| (b'0'..=b'7').contains(b)) else { break };
                    value = value * 8 + u32::from(next - b'0');
                }
                out.push(value as u8);
            }
            Some(b'n') => out.push(b'\n'),
            Some(b't') => out.push(b'\t'),
            Some(b'r') => out.push(b'\r'),
            Some(b'b') => out.push(8),
            Some(b'f') => out.push(12),
            Some(b'v') => out.push(11),
            Some(other) => out.push(other),
            None => {}
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether a cookie from polkit is a short text of printable characters.
pub fn cookie_ok(cookie: &str) -> bool {
    !cookie.is_empty() && cookie.len() <= MOST_COOKIE && cookie.chars().all(|c| c.is_ascii_graphic())
}

/// Whether an answer can be written to the helper as one line: no line break, no zero byte, not empty, not too long.
pub fn answer_ok(answer: &[u8]) -> bool {
    !answer.is_empty() && answer.len() <= MOST_ANSWER && !answer.iter().any(|b| matches!(b, b'\n' | b'\r' | 0))
}

/// Overwrites a password's bytes with zeros and empties it. The black box keeps the writes from being dropped.
pub fn wipe(bytes: &mut Vec<u8>) {
    bytes.iter_mut().for_each(|b| *b = 0);
    std::hint::black_box(&bytes);
    bytes.clear();
}

/// Requests that wait behind the one on the screen, first in first out, at most `MOST_WAITING`.
#[derive(Debug)]
pub struct Waiting<T> {
    items: VecDeque<T>,
}

impl<T> Default for Waiting<T> {
    fn default() -> Self {
        Self { items: VecDeque::new() }
    }
}

impl<T> Waiting<T> {
    /// Adds one at the back. A full line gives the item back.
    pub fn push(&mut self, item: T) -> Result<(), T> {
        if self.items.len() >= MOST_WAITING {
            return Err(item);
        }
        self.items.push_back(item);
        Ok(())
    }

    pub fn pop(&mut self) -> Option<T> {
        self.items.pop_front()
    }

    /// Takes the first item for which `is` says yes, so that its caller can answer it.
    pub fn take(&mut self, is: impl Fn(&T) -> bool) -> Option<T> {
        let at = self.items.iter().position(is)?;
        self.items.remove(at)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// The subject this agent registers for: its login session when polkit can name it, else this process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    Session(String),
    Process { pid: u32, start: u64 },
}

/// A session id as the login manager gives it (`XDG_SESSION_ID`): short, of letters, digits and a few signs.
pub fn session_id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// The subject: the session when its id is good, else the process with its start time.
pub fn subject_for(session: Option<&str>, process: Option<(u32, u64)>) -> Option<Subject> {
    match (session, process) {
        (Some(id), _) if session_id_ok(id) => Some(Subject::Session(id.to_owned())),
        (_, Some((pid, start))) => Some(Subject::Process { pid, start }),
        _ => None,
    }
}

/// The start time of a process from its `/proc/<pid>/stat` line (field 22). The command name may hold spaces and
/// brackets, so the fields are counted from its last closing bracket.
pub fn start_time(stat: &str) -> Option<u64> {
    let after = stat.get(stat.rfind(')')? + 1..)?;
    after.split_whitespace().nth(19)?.parse().ok()
}

/// The user name of a user id, from a line of `/etc/passwd`. Names of an odd shape are not used.
pub fn user_for_uid(passwd: &str, uid: u32) -> Option<String> {
    passwd.lines().find_map(|line| {
        let mut fields = line.split(':');
        let name = fields.next()?;
        let id: u32 = fields.nth(1)?.parse().ok()?;
        let good = !name.is_empty()
            && name.len() <= 32
            && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
        (id == uid && good).then(|| name.to_owned())
    })
}

/// The user the dialog starts with: the person's own when polkit offers it, else the first offered.
pub fn pick_user(offered: &[u32], me: u32) -> Option<u32> {
    if offered.contains(&me) { Some(me) } else { offered.first().copied() }
}

/// The process polkit says asks, from its details: the subject, else the caller.
pub fn asking_pid(details: &[(String, String)]) -> Option<u32> {
    ["polkit.subject-pid", "polkit.caller-pid"]
        .iter()
        .find_map(|wanted| details.iter().find(|(key, _)| key == wanted)?.1.parse().ok().filter(|pid| *pid > 0))
}

/// The detail lines shown under Details: the program and its command line first, then the rest by name, polkit's own
/// (`polkit.*`) left out. `path` is the program that asks, as the system knows it, and stands first. At most
/// `MOST_DETAILS`, each key and value bounded.
pub fn detail_lines(details: &[(String, String)], path: Option<&str>) -> Vec<(String, String)> {
    let rank = |key: &str| match key {
        "program" => 0,
        "command_line" => 1,
        _ => 2,
    };
    let mut kept: Vec<&(String, String)> = details.iter().filter(|(key, _)| !key.starts_with("polkit.")).collect();
    kept.sort_by(|a, b| (rank(&a.0), &a.0).cmp(&(rank(&b.0), &b.0)));
    path.map(|path| ("Asked by".to_owned(), cut_text(path, MOST_TEXT)))
        .into_iter()
        .chain(kept.iter().map(|(key, value)| (clean_text(key, 64), cut_text(value, MOST_TEXT))))
        .filter(|(key, value)| !key.is_empty() && !value.is_empty())
        .take(MOST_DETAILS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_text_strips_breaks_and_bounds_length() {
        assert_eq!(clean_text("  Install\n\tpackages\u{7}  now ", 100), "Install packages now");
        assert_eq!(clean_text("abcdef", 3), "abc");
        assert_eq!(clean_text("", 10), "");
        assert_eq!(clean_text("\n\n  ", 10), "");
    }

    #[test]
    fn a_cut_text_says_so_and_shows_its_end() {
        assert_eq!(cut_text("short  text", 30), "short text");
        let long = format!("sh -c 'echo {}; rm -rf /'", "nice ".repeat(200));
        let cut = cut_text(&long, 300);
        assert!(cut.starts_with("sh -c 'echo nice") && cut.ends_with("; rm -rf /'") && cut.contains("characters left out"), "{cut}");
        assert!(cut.chars().count() < 350);
    }

    #[test]
    fn helper_lines_are_read_by_their_word() {
        assert_eq!(helper_line("PAM_PROMPT_ECHO_OFF Password: "), Line::Hidden("Password:".into()));
        assert_eq!(helper_line("PAM_PROMPT_ECHO_ON Code:\r\n"), Line::Shown("Code:".into()));
        assert_eq!(helper_line("PAM_ERROR_MSG Failed"), Line::Error("Failed".into()));
        assert_eq!(helper_line("PAM_TEXT_INFO Touch the sensor"), Line::Info("Touch the sensor".into()));
        assert_eq!(helper_line("SUCCESS"), Line::Success);
        assert_eq!(helper_line("FAILURE\n"), Line::Failure);
        assert_eq!(helper_line("PAM_SOMETHING else"), Line::Other);
        assert_eq!(helper_line(""), Line::Other);
    }

    #[test]
    fn a_very_long_helper_line_is_not_read() {
        let long = format!("PAM_PROMPT_ECHO_OFF {}", "a".repeat(MOST_LINE));
        assert_eq!(helper_line(&long), Line::Other);
    }

    #[test]
    fn helper_message_text_is_bounded() {
        match helper_line(&format!("PAM_TEXT_INFO {}", "x".repeat(3000))) {
            Line::Info(text) => assert_eq!(text.chars().count(), MOST_MESSAGE),
            other => panic!("not info: {other:?}"),
        }
    }

    #[test]
    fn cookies_must_be_short_and_printable() {
        assert!(cookie_ok("abc-123_XYZ"));
        assert!(!cookie_ok(""));
        assert!(!cookie_ok("has a space"));
        assert!(!cookie_ok("new\nline"));
        assert!(!cookie_ok(&"a".repeat(MOST_COOKIE + 1)));
    }

    #[test]
    fn answers_cannot_break_the_line_or_be_empty() {
        assert!(answer_ok(b"secret"));
        assert!(!answer_ok(b""));
        assert!(!answer_ok(b"two\nlines"));
        assert!(!answer_ok(b"nul\0byte"));
        assert!(!answer_ok(&vec![b'a'; MOST_ANSWER + 1]));
    }

    #[test]
    fn wiping_empties_the_bytes() {
        let mut secret = b"abc1234".to_vec();
        wipe(&mut secret);
        assert!(secret.is_empty());
    }

    #[test]
    fn the_queue_takes_four_and_gives_the_fifth_back() {
        let mut waiting = Waiting::default();
        for n in 0..MOST_WAITING {
            assert!(waiting.push(n).is_ok());
        }
        assert_eq!(waiting.push(9), Err(9));
        assert_eq!(waiting.len(), MOST_WAITING);
        assert_eq!(waiting.pop(), Some(0));
        assert!(waiting.push(9).is_ok());
        assert_eq!(waiting.take(|n| *n == 2), Some(2));
        assert_eq!(waiting.take(|n| *n == 2), None);
        assert_eq!(waiting.pop(), Some(1));
        assert_eq!(waiting.pop(), Some(3));
        assert_eq!(waiting.pop(), Some(9));
        assert!(waiting.is_empty());
    }

    #[test]
    fn allow_waits_half_a_second() {
        assert_eq!(ALLOW_WAIT_MS, 500);
    }

    #[test]
    fn the_subject_is_the_session_or_the_process() {
        assert_eq!(subject_for(Some("c2"), Some((7, 9))), Some(Subject::Session("c2".into())));
        assert_eq!(subject_for(Some("bad id;"), Some((7, 9))), Some(Subject::Process { pid: 7, start: 9 }));
        assert_eq!(subject_for(None, None), None);
        assert!(!session_id_ok(""));
    }

    #[test]
    fn start_time_is_field_22_after_the_command_name() {
        let stat = "1234 (zohara (x) shell) S 1 1 1 0 -1 4194560 1 0 0 0 0 0 0 0 20 0 1 0 987654 1000 1 ...";
        assert_eq!(start_time(stat), Some(987654));
        assert_eq!(start_time("garbage"), None);
    }

    #[test]
    fn a_user_is_found_by_id_from_passwd() {
        let passwd = "root:x:0:0:root:/root:/bin/bash\nsam:x:1000:1000::/home/sam:/bin/sh\nodd name:x:1001:1::/:/bin/sh\n";
        assert_eq!(user_for_uid(passwd, 1000), Some("sam".into()));
        assert_eq!(user_for_uid(passwd, 0), Some("root".into()));
        assert_eq!(user_for_uid(passwd, 1001), None);
        assert_eq!(user_for_uid(passwd, 4242), None);
    }

    #[test]
    fn the_person_is_picked_when_offered() {
        assert_eq!(pick_user(&[0, 1000], 1000), Some(1000));
        assert_eq!(pick_user(&[0, 1000], 1001), Some(0));
        assert_eq!(pick_user(&[], 1000), None);
    }

    #[test]
    fn details_are_bounded_in_count_and_length() {
        let many: Vec<(String, String)> = (0..20).map(|n| (format!("k{n}"), "v".repeat(1000))).collect();
        let shown = detail_lines(&many, None);
        assert_eq!(shown.len(), MOST_DETAILS);
        assert!(shown[0].1.chars().count() < MOST_TEXT + 50, "with the words that say it was cut");
        assert!(detail_lines(&[(" \n".into(), "x".into())], None).is_empty());
    }

    #[test]
    fn the_program_stands_first_and_polkits_own_details_are_left_out() {
        let pairs = |list: &[(&str, &str)]| list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>();
        let details = pairs(&[("user", "root"), ("polkit.subject-pid", "41"), ("command_line", "/usr/bin/id -u"), ("program", "/usr/bin/id")]);
        let keys: Vec<String> = detail_lines(&details, Some("/usr/bin/bash")).into_iter().map(|(k, _)| k).collect();
        assert_eq!(keys, ["Asked by", "program", "command_line", "user"]);
        assert_eq!(asking_pid(&details), Some(41));
        assert_eq!(asking_pid(&pairs(&[("polkit.caller-pid", "7")])), Some(7));
        assert_eq!(asking_pid(&pairs(&[("polkit.subject-pid", "0; rm")])), None);
        assert_eq!(asking_pid(&[]), None);
    }

    #[test]
    fn text_cannot_be_turned_round() {
        assert_eq!(clean_text("/tmp/\u{202e}gpj.exe\u{2066}", 100), "/tmp/gpj.exe");
        assert_eq!(clean_text("a\u{200c}b", 100), "a\u{200c}b", "the joiners of a language stay");
    }

    #[test]
    fn a_translated_question_is_read_back() {
        assert_eq!(helper_line("PAM_PROMPT_ECHO_OFF Passw\\303\\266rter: "), Line::Hidden("Passw\u{f6}rter:".into()));
        assert_eq!(helper_line("PAM_TEXT_INFO say \\\"hi\\\"\\n now \\\\ ok"), Line::Info("say \"hi\" now \\ ok".into()));
        assert_eq!(unescape("ends with \\"), "ends with ");
    }
}
