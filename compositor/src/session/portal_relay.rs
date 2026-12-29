//! The screen sharing program (xdg-desktop-portal-wlr) is put on the session bus through this relay, so that the person's
//! answer goes to the request it was given for and to no other.
//!
//! That program does not say which request a capture it starts is for, and any program on the session bus may call it
//! itself, also with a screen it names (which skips the picker). Such a program could start its share while the picker was
//! up for another, and be the one given the choice. Here each `SelectSources` and `Start` is handed on only when the one
//! before has been answered, so the request in hand is known whenever the compositor is asked for the picker or for a
//! capture: the picker is for the `SelectSources` in hand, and the choice it gives is taken only by the `Start` of the
//! same session sent by the same program (the bus writes each sender's name; no program can make it up). And only the
//! program that made a session may choose its sources, start it or close it.
//!
//! Everything else is passed on as it is. A program of the same person that attacks this one by other means (reading
//! the PipeWire stream of a running share, which every program may) is not stopped here: the taskbar's sign names it.

use std::{
    collections::{HashMap, VecDeque},
    io::{self, Read, Write},
    os::{
        linux::net::SocketAddrExt,
        unix::net::{SocketAddr, UnixListener, UnixStream},
    },
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// The interfaces of the portal program that are looked at.
const CAST: &str = "org.freedesktop.impl.portal.ScreenCast";
const SESSION: &str = "org.freedesktop.impl.portal.Session";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
/// The longest message passed on, the most calls that wait, and the most sessions whose maker is kept in mind.
const MOST_MESSAGE: usize = 16 << 20;
const MOST_WAITING: usize = 64;
const MOST_SESSIONS: usize = 4096;
/// The portal program answers in this time at the latest (the picker closes by itself sooner).
const ANSWERS_WITHIN: Duration = Duration::from_secs(150);

/// Who asks for which share: the portal session, and the name the bus gives the program that sent the call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub session: String,
    pub sender: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Select,
    Start,
}

/// What the portal program is busy with now.
#[derive(Default)]
struct Now {
    /// The portal program's process: nobody else is taken on.
    pid: u32,
    /// The connection it came on (the program has others, for sound and pictures), and the request.
    current: Option<(u64, Step, Ask)>,
}

impl Now {
    /// What one connection has in hand now; what another has is left alone.
    fn say(&mut self, connection: u64, call: Option<(Step, Ask)>) {
        match call {
            Some((step, ask)) => self.current = Some((connection, step, ask)),
            None => {
                self.current.take_if(|(c, ..)| *c == connection);
            }
        }
    }
}

pub struct Relay {
    address: String,
    now: Arc<Mutex<Now>>,
}

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Relay {
    /// Listens for the portal program and hands what it says on to the bus at `bus` (a D-Bus address).
    pub fn start(bus: &str) -> io::Result<Self> {
        let upstream = Upstream::parse(bus).ok_or_else(|| io::Error::other(format!("the session bus address is not understood: {bus}")))?;
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let name = format!("zohara-portal-bus-{}-{nanos}", std::process::id());
        let listener = UnixListener::bind_addr(&SocketAddr::from_abstract_name(&name)?)?;
        let now = Arc::new(Mutex::new(Now::default()));
        let shared = now.clone();
        thread::Builder::new().name("portal-bus".into()).spawn(move || {
            for (connection, stream) in (0u64..).zip(listener.incoming()) {
                let Ok(stream) = stream else { break };
                if !expected(&stream, &shared) {
                    eprintln!("zohara-session: a program that is not the screen sharing program came to its bus");
                    continue;
                }
                match upstream.connect() {
                    Ok(bus) => serve(stream, bus, shared.clone(), connection),
                    Err(e) => eprintln!("zohara-session: the session bus cannot be reached for screen sharing: {e}"),
                }
            }
        })?;
        Ok(Self { address: format!("unix:abstract={name}"), now })
    }

    /// What the portal program is told the session bus is.
    pub fn address(&self) -> &str {
        &self.address
    }

    /// The portal program's process, once it is started.
    pub fn expect(&self, pid: u32) {
        let mut now = locked(&self.now);
        now.pid = pid;
        now.current = None;
    }

    /// The request the portal program has in hand.
    pub fn current(&self) -> Option<(Step, Ask)> {
        locked(&self.now).current.as_ref().map(|(_, step, ask)| (*step, ask.clone()))
    }
}

fn expected(stream: &UnixStream, now: &Mutex<Now>) -> bool {
    let Ok(peer) = rustix::net::sockopt::socket_peercred(stream) else { return false };
    let pid = u32::try_from(peer.pid.as_raw_nonzero().get()).unwrap_or(0);
    // its number is noted a moment after it is started; once noted, another is turned away at once
    for _ in 0..20 {
        let noted = locked(now).pid;
        if noted != 0 {
            return noted == pid;
        }
        thread::sleep(Duration::from_millis(50));
    }
    false
}

/// Where the session bus is.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Upstream {
    Path(Vec<u8>),
    Abstract(Vec<u8>),
}

impl Upstream {
    /// The first `unix:path=` or `unix:abstract=` of a D-Bus address.
    fn parse(address: &str) -> Option<Self> {
        address.split(';').find_map(|one| {
            one.strip_prefix("unix:")?.split(',').find_map(|pair| {
                let (key, value) = pair.split_once('=')?;
                match key {
                    "path" => Some(Self::Path(unescaped(value))),
                    "abstract" => Some(Self::Abstract(unescaped(value))),
                    _ => None,
                }
            })
        })
    }

    fn connect(&self) -> io::Result<UnixStream> {
        match self {
            Self::Path(path) => UnixStream::connect(<std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(path)),
            Self::Abstract(name) => UnixStream::connect_addr(&SocketAddr::from_abstract_name(name)?),
        }
    }
}

fn unescaped(value: &str) -> Vec<u8> {
    let bytes = value.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%').then(|| value.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(hex.unwrap_or(bytes[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    out
}

/// What a message's header says, as far as it is needed.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Header {
    kind: u8,
    flags: u8,
    serial: u32,
    reply_serial: u32,
    path: String,
    interface: String,
    member: String,
    destination: String,
    sender: String,
    fds: u32,
    little: bool,
    /// Where the body starts.
    body: usize,
}

const CALL: u8 = 1;
const RETURN: u8 = 2;
const ERROR: u8 = 3;
const NO_REPLY: u8 = 1;

fn word(bytes: &[u8], at: usize, little: bool) -> Option<u32> {
    let four: [u8; 4] = bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
    Some(if little { u32::from_le_bytes(four) } else { u32::from_be_bytes(four) })
}

fn aligned(at: usize, to: usize) -> usize {
    at.div_ceil(to) * to
}

/// A string or object path at `at` (length, bytes, a zero), and where it ends.
fn text(bytes: &[u8], at: usize, little: bool) -> Option<(String, usize)> {
    let at = aligned(at, 4);
    let length = word(bytes, at, little)? as usize;
    let end = at.checked_add(4)?.checked_add(length)?;
    let found = std::str::from_utf8(bytes.get(at + 4..end)?).ok()?;
    Some((found.to_owned(), end + 1))
}

/// How long the message that starts `bytes` is, once enough of it is there to say. `Err` for one that is not a message
/// or is too long.
fn length(bytes: &[u8]) -> Result<Option<usize>, ()> {
    let Some(&order) = bytes.first() else { return Ok(None) };
    let little = match order {
        b'l' => true,
        b'B' => false,
        _ => return Err(()),
    };
    if bytes.len() < 16 {
        return Ok(None);
    }
    let body = word(bytes, 4, little).ok_or(())? as usize;
    let fields = word(bytes, 12, little).ok_or(())? as usize;
    if body > MOST_MESSAGE || fields > MOST_MESSAGE {
        return Err(());
    }
    Ok(Some(aligned(16 + fields, 8) + body))
}

/// The header of a whole message.
fn header(message: &[u8]) -> Option<Header> {
    let little = *message.first()? == b'l';
    let mut h = Header { kind: *message.get(1)?, flags: *message.get(2)?, little, ..Header::default() };
    h.serial = word(message, 8, little)?;
    let end = 16usize.checked_add(word(message, 12, little)? as usize)?;
    h.body = aligned(end, 8);
    let mut at = 16;
    while aligned(at, 8) < end {
        at = aligned(at, 8);
        let code = *message.get(at)?;
        // the field's type: one letter for every field there is
        if *message.get(at + 1)? != 1 || *message.get(at + 3)? != 0 {
            return None;
        }
        let kind = *message.get(at + 2)?;
        at += 4;
        match kind {
            b's' | b'o' => {
                let (value, next) = text(message, at, little)?;
                at = next;
                match code {
                    1 => h.path = value,
                    2 => h.interface = value,
                    3 => h.member = value,
                    6 => h.destination = value,
                    7 => h.sender = value,
                    _ => {}
                }
            }
            b'u' => {
                let value = word(message, aligned(at, 4), little)?;
                at = aligned(at, 4) + 4;
                match code {
                    5 => h.reply_serial = value,
                    9 => h.fds = value,
                    _ => {}
                }
            }
            b'g' => at += *message.get(at)? as usize + 2,
            _ => return None,
        }
    }
    Some(h)
}

/// The session a call of the screen cast interface is about: the second of its two object paths.
fn session_of(message: &[u8], h: &Header) -> Option<String> {
    let (_, next) = text(message, h.body, h.little)?;
    Some(text(message, next, h.little)?.0)
}

/// What becomes of a call to the portal program.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Pass,
    Wait,
    Drop,
}

/// The calls in hand and those that wait, for one connection of the portal program.
#[derive(Default)]
struct Line {
    /// The call the portal program has not answered yet: its number, what it is, and when it was handed on.
    busy: Option<(u32, Step, Ask, Instant)>,
    waiting: VecDeque<(u32, Step, Ask, Vec<u8>)>,
    /// Who made each session, the oldest first.
    owners: HashMap<String, String>,
    made: VecDeque<String>,
}

impl Line {
    /// A message from the bus to the portal program.
    fn bus_said(&mut self, h: &Header, message: &[u8]) -> Verdict {
        // the portal program is never sent a descriptor, and this relay passes none on
        if h.fds > 0 {
            return Verdict::Drop;
        }
        if h.kind != CALL {
            return Verdict::Pass;
        }
        // a call may leave the interface out, so the method's name decides
        let on = |interface: &str| h.interface.is_empty() || h.interface == interface;
        if h.member == "Close" && on(SESSION) {
            return match self.owners.get(&h.path) {
                Some(owner) if *owner != h.sender => Verdict::Drop,
                _ => Verdict::Pass,
            };
        }
        let step = match h.member.as_str() {
            "SelectSources" => Step::Select,
            "Start" => Step::Start,
            "CreateSession" => {
                if h.path == PORTAL_PATH
                    && on(CAST)
                    && let Some(session) = session_of(message, h)
                    && !self.owners.contains_key(&session)
                {
                    if self.made.len() >= MOST_SESSIONS
                        && let Some(oldest) = self.made.pop_front()
                    {
                        self.owners.remove(&oldest);
                    }
                    self.made.push_back(session.clone());
                    self.owners.insert(session, h.sender.clone());
                }
                return Verdict::Pass;
            }
            _ => return Verdict::Pass,
        };
        if h.path != PORTAL_PATH || !on(CAST) {
            return Verdict::Pass;
        }
        let Some(session) = session_of(message, h) else { return Verdict::Drop };
        // one that wants no answer would leave us waiting for one
        if h.flags & NO_REPLY != 0 || self.owners.get(&session).is_some_and(|owner| *owner != h.sender) {
            return Verdict::Drop;
        }
        let ask = Ask { session, sender: h.sender.clone() };
        if self.busy.as_ref().is_some_and(|(.., since)| since.elapsed() < ANSWERS_WITHIN) {
            if self.waiting.len() >= MOST_WAITING {
                return Verdict::Drop;
            }
            self.waiting.push_back((h.serial, step, ask, message.to_vec()));
            return Verdict::Wait;
        }
        self.busy = Some((h.serial, step, ask, Instant::now()));
        Verdict::Pass
    }

    /// A message from the portal program. When it answers the call in hand, gives the next one, to be handed on now.
    fn portal_said(&mut self, h: &Header) -> Option<Vec<u8>> {
        let answers = matches!(h.kind, RETURN | ERROR)
            && self.busy.as_ref().is_some_and(|(serial, _, ask, _)| *serial == h.reply_serial && ask.sender == h.destination);
        if !answers {
            return None;
        }
        self.busy = None;
        let (serial, step, ask, message) = self.waiting.pop_front()?;
        self.busy = Some((serial, step, ask, Instant::now()));
        Some(message)
    }

    fn current(&self) -> Option<(Step, Ask)> {
        self.busy.as_ref().map(|(_, step, ask, _)| (*step, ask.clone()))
    }
}

/// Reads until `buffer` holds more. False at the end.
fn more(from: &mut UnixStream, buffer: &mut Vec<u8>) -> bool {
    let mut chunk = [0u8; 16384];
    loop {
        match from.read(&mut chunk) {
            Ok(0) => return false,
            Ok(n) => {
                buffer.extend_from_slice(&chunk[..n]);
                return true;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
    }
}

/// What the portal program says, up to the end of its sign-in: passed on as it comes, as some sign in a line at a time
/// and wait for each answer. What follows `BEGIN` is left in `buffer`.
fn sign_in(from: &mut UnixStream, to: &mut UnixStream, buffer: &mut Vec<u8>) -> bool {
    const BEGIN: &[u8] = b"BEGIN\r\n";
    // the end of what was passed on already, where the word may have begun
    let mut before: Vec<u8> = Vec::new();
    loop {
        if buffer.is_empty() && !more(from, buffer) {
            return false;
        }
        let passed = before.len();
        before.extend_from_slice(buffer);
        if let Some(at) = before.windows(BEGIN.len()).position(|w| w == BEGIN) {
            let rest = buffer.split_off(at + BEGIN.len() - passed);
            let sent = to.write_all(buffer).is_ok();
            *buffer = rest;
            return sent;
        }
        if to.write_all(buffer).is_err() {
            return false;
        }
        buffer.clear();
        before.drain(..before.len().saturating_sub(BEGIN.len() - 1));
    }
}

/// The messages at the start of `buffer`, one at a time.
fn next_message(from: &mut UnixStream, buffer: &mut Vec<u8>) -> Option<Vec<u8>> {
    loop {
        if let Some(whole) = length(buffer).ok()?
            && buffer.len() >= whole
        {
            let rest = buffer.split_off(whole);
            return Some(std::mem::replace(buffer, rest));
        }
        if !more(from, buffer) {
            return None;
        }
    }
}

/// Passes one connection of the portal program on, both ways, on two threads.
fn serve(portal: UnixStream, bus: UnixStream, now: Arc<Mutex<Now>>, connection: u64) {
    let copies = (portal.try_clone(), portal.try_clone(), bus.try_clone(), bus.try_clone());
    let (Ok(to_portal), Ok(portal_end), Ok(to_bus), Ok(bus_end)) = copies else { return };
    let line = Arc::new(Mutex::new(Line::default()));
    let to_portal = Arc::new(Mutex::new(to_portal));
    {
        let (line, to_portal, now) = (line.clone(), to_portal.clone(), now.clone());
        let (mut portal, mut to_bus) = (portal, to_bus);
        thread::spawn(move || {
            let mut buffer = Vec::new();
            if sign_in(&mut portal, &mut to_bus, &mut buffer) {
                while let Some(message) = next_message(&mut portal, &mut buffer) {
                    if let Some(h) = header(&message) {
                        // one lock at a time on both threads, so neither can wait for the other for good
                        let next = {
                            let mut line = locked(&line);
                            let next = line.portal_said(&h);
                            if next.is_some() || line.current().is_none() {
                                locked(&now).say(connection, line.current());
                            }
                            next
                        };
                        if let Some(next) = next
                            && locked(&to_portal).write_all(&next).is_err()
                        {
                            break;
                        }
                    }
                    if to_bus.write_all(&message).is_err() {
                        break;
                    }
                }
            }
            locked(&now).say(connection, None);
            let _ = to_bus.shutdown(std::net::Shutdown::Both);
            let _ = portal_end.shutdown(std::net::Shutdown::Both);
        });
    }
    thread::spawn(move || {
        let (mut bus, mut buffer) = (bus, Vec::new());
        // the bus answers the sign-in with lines; a message starts with the letter of its byte order
        loop {
            while buffer.is_empty() {
                if !more(&mut bus, &mut buffer) {
                    return end(&bus_end, &to_portal);
                }
            }
            if matches!(buffer[0], b'l' | b'B') {
                break;
            }
            if let Some(at) = buffer.windows(2).position(|w| w == b"\r\n") {
                let rest = buffer.split_off(at + 2);
                if locked(&to_portal).write_all(&buffer).is_err() {
                    return end(&bus_end, &to_portal);
                }
                buffer = rest;
            } else if buffer.len() > 4096 || !more(&mut bus, &mut buffer) {
                return end(&bus_end, &to_portal);
            }
        }
        while let Some(message) = next_message(&mut bus, &mut buffer) {
            let Some(h) = header(&message) else { continue };
            let verdict = {
                let mut line = locked(&line);
                let verdict = line.bus_said(&h, &message);
                // said before the call is handed on: the portal program cannot act on it sooner
                if line.current().is_some() {
                    locked(&now).say(connection, line.current());
                }
                verdict
            };
            match verdict {
                Verdict::Pass if locked(&to_portal).write_all(&message).is_err() => break,
                Verdict::Drop => eprintln!("zohara-session: a call to the screen sharing program was not passed on ({})", h.member),
                _ => {}
            }
        }
        end(&bus_end, &to_portal);
    });
}

fn end(bus: &UnixStream, portal: &Mutex<UnixStream>) {
    let _ = bus.shutdown(std::net::Shutdown::Both);
    let _ = locked(portal).shutdown(std::net::Shutdown::Both);
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::{message::Message, zvariant::ObjectPath};

    fn call(sender: &str, member: &str, session: &str) -> Vec<u8> {
        let request = ObjectPath::try_from("/org/freedesktop/portal/desktop/request/a/b").unwrap();
        let session = ObjectPath::try_from(session.to_owned()).unwrap();
        let message = Message::method_call(PORTAL_PATH, member)
            .unwrap()
            .sender(sender)
            .unwrap()
            .destination("org.freedesktop.impl.portal.desktop.wlr")
            .unwrap()
            .interface(CAST)
            .unwrap()
            .build(&(request, session, "app", HashMap::<&str, zbus::zvariant::Value>::new()))
            .unwrap();
        message.data().bytes().to_vec()
    }

    fn take(line: &mut Line, message: &[u8]) -> Verdict {
        line.bus_said(&header(message).unwrap(), message)
    }

    /// The portal program's answer to `call`.
    fn answer(line: &mut Line, call: &[u8]) -> Option<Vec<u8>> {
        let h = header(call).unwrap();
        line.portal_said(&Header { kind: RETURN, reply_serial: h.serial, destination: h.sender, ..Header::default() })
    }

    #[test]
    fn a_messages_header_and_session_are_read() {
        let bytes = call(":1.7", "Start", "/s/one");
        assert_eq!(length(&bytes), Ok(Some(bytes.len())));
        assert_eq!(length(&bytes[..15]), Ok(None));
        assert!(length(b"x123456789012345").is_err());
        let h = header(&bytes).unwrap();
        assert_eq!((h.kind, h.member.as_str(), h.sender.as_str(), h.path.as_str(), h.interface.as_str()), (CALL, "Start", ":1.7", PORTAL_PATH, CAST));
        assert_eq!(session_of(&bytes, &h).as_deref(), Some("/s/one"));
        // cut off anywhere, it is refused and nothing panics
        for end in 0..bytes.len() {
            let _ = header(&bytes[..end]).map(|h| session_of(&bytes[..end], &h));
        }
    }

    #[test]
    fn one_call_is_handed_on_at_a_time() {
        let mut line = Line::default();
        let (a, b) = (call(":1.1", "SelectSources", "/s/a"), call(":1.2", "Start", "/s/b"));
        assert_eq!(take(&mut line, &a), Verdict::Pass);
        assert_eq!(line.current(), Some((Step::Select, Ask { session: "/s/a".into(), sender: ":1.1".into() })));
        assert_eq!(take(&mut line, &b), Verdict::Wait, "the portal program is busy with the first");
        assert_eq!(line.current().unwrap().1.session, "/s/a");
        // an answer to something else, or to another program, moves nothing
        let h = header(&a).unwrap();
        let other = Header { kind: RETURN, reply_serial: h.serial, destination: ":1.9".into(), ..Header::default() };
        assert_eq!(line.portal_said(&other), None);
        assert_eq!(line.current().unwrap().1.session, "/s/a");
        assert_eq!(answer(&mut line, &a), Some(b.clone()), "now the second goes");
        assert_eq!(line.current(), Some((Step::Start, Ask { session: "/s/b".into(), sender: ":1.2".into() })));
        assert_eq!(answer(&mut line, &b), None);
        assert_eq!(line.current(), None);
    }

    #[test]
    fn only_the_maker_of_a_session_may_choose_start_or_close_it() {
        let mut line = Line::default();
        assert_eq!(take(&mut line, &call(":1.1", "CreateSession", "/s/a")), Verdict::Pass);
        // a second one of the same name changes nothing about who made it
        assert_eq!(take(&mut line, &call(":1.2", "CreateSession", "/s/a")), Verdict::Pass);
        for member in ["SelectSources", "Start"] {
            assert_eq!(take(&mut line, &call(":1.2", member, "/s/a")), Verdict::Drop, "{member}");
        }
        assert_eq!(line.current(), None);
        let close = |sender: &str| {
            let message = Message::method_call("/s/a", "Close").unwrap().sender(sender).unwrap().interface(SESSION).unwrap().build(&()).unwrap();
            message.data().bytes().to_vec()
        };
        assert_eq!(take(&mut line, &close(":1.2")), Verdict::Drop);
        assert_eq!(take(&mut line, &close(":1.1")), Verdict::Pass);
        assert_eq!(take(&mut line, &call(":1.1", "Start", "/s/a")), Verdict::Pass);
    }

    #[test]
    fn a_call_that_wants_no_answer_is_not_passed_on_and_no_queue_grows_without_end() {
        let mut line = Line::default();
        let first = call(":1.1", "Start", "/s/a");
        let mut silent = header(&first).unwrap();
        silent.flags = NO_REPLY;
        assert_eq!(line.bus_said(&silent, &first), Verdict::Drop);
        assert_eq!(take(&mut line, &first), Verdict::Pass);
        for _ in 0..MOST_WAITING {
            assert_eq!(take(&mut line, &call(":1.2", "Start", "/s/b")), Verdict::Wait);
        }
        assert_eq!(take(&mut line, &call(":1.2", "Start", "/s/b")), Verdict::Drop);
    }

    #[test]
    fn the_session_bus_address_is_read() {
        assert_eq!(Upstream::parse("unix:path=/run/user/1000/bus"), Some(Upstream::Path(b"/run/user/1000/bus".to_vec())));
        assert_eq!(Upstream::parse("unix:abstract=/tmp/dbus-x,guid=12"), Some(Upstream::Abstract(b"/tmp/dbus-x".to_vec())));
        assert_eq!(Upstream::parse("tcp:host=x;unix:path=/a%20b"), Some(Upstream::Path(b"/a b".to_vec())));
        assert_eq!(Upstream::parse("tcp:host=x"), None);
    }

    /// The relay with a made-up bus on one side and a made-up portal program (this process) on the other.
    #[test]
    fn a_connection_is_passed_on_both_ways_and_calls_are_held_back() {
        let bus_name = format!("zohara-test-bus-{}", std::process::id());
        let bus_listener = UnixListener::bind_addr(&SocketAddr::from_abstract_name(&bus_name).unwrap()).unwrap();
        let relay = Relay::start(&format!("unix:abstract={bus_name}")).unwrap();
        relay.expect(std::process::id());
        let name = relay.address().strip_prefix("unix:abstract=").unwrap();
        let mut portal = UnixStream::connect_addr(&SocketAddr::from_abstract_name(name).unwrap()).unwrap();
        let (mut bus, _) = bus_listener.accept().unwrap();
        for stream in [&portal, &bus] {
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        }
        let read = |from: &mut UnixStream, n: usize| {
            let mut got = vec![0; n];
            from.read_exact(&mut got).unwrap();
            got
        };
        // a line at a time, each answered, with the last word cut in two
        portal.write_all(b"\0AUTH EXTERNAL\r\n").unwrap();
        assert_eq!(read(&mut bus, 16), b"\0AUTH EXTERNAL\r\n");
        bus.write_all(b"OK 1234\r\n").unwrap();
        assert_eq!(read(&mut portal, 9), b"OK 1234\r\n");
        portal.write_all(b"BEG").unwrap();
        assert_eq!(read(&mut bus, 3), b"BEG");
        portal.write_all(b"IN\r\n").unwrap();
        assert_eq!(read(&mut bus, 4), b"IN\r\n");
        let (a, b) = (call(":1.1", "SelectSources", "/s/a"), call(":1.2", "Start", "/s/b"));
        bus.write_all(&a).unwrap();
        bus.write_all(&b).unwrap();
        assert_eq!(read(&mut portal, a.len()), a);
        assert_eq!(relay.current().map(|(s, a)| (s, a.sender)), Some((Step::Select, ":1.1".into())));
        portal.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
        assert!(portal.read(&mut [0; 1]).is_err(), "the second waits");
        portal.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let serial = header(&a).unwrap().serial;
        let done = Message::method_return(&zbus::message::Message::method_call("/x", "Y").unwrap().sender(":1.1").unwrap().serial(std::num::NonZeroU32::new(serial).unwrap()).build(&()).unwrap().header())
            .unwrap()
            .build(&())
            .unwrap();
        let done = done.data().bytes().to_vec();
        portal.write_all(&done).unwrap();
        assert_eq!(read(&mut portal, b.len()), b, "the second follows the answer");
        assert_eq!(read(&mut bus, done.len()), done);
        assert_eq!(relay.current().map(|(s, a)| (s, a.sender)), Some((Step::Start, ":1.2".into())));
        // another connection of the same program (for sound, say) takes nothing out of its hand
        let mut second = UnixStream::connect_addr(&SocketAddr::from_abstract_name(name).unwrap()).unwrap();
        let (mut its_bus, _) = bus_listener.accept().unwrap();
        second.write_all(b"\0AUTH EXTERNAL\r\nBEGIN\r\n").unwrap();
        its_bus.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        assert_eq!(read(&mut its_bus, 23), b"\0AUTH EXTERNAL\r\nBEGIN\r\n");
        second.write_all(&done).unwrap();
        assert_eq!(read(&mut its_bus, done.len()), done);
        drop(second);
        thread::sleep(Duration::from_millis(100));
        assert_eq!(relay.current().map(|(s, a)| (s, a.sender)), Some((Step::Start, ":1.2".into())));
        drop(portal);
        for _ in 0..100 {
            if relay.current().is_none() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(relay.current(), None, "a portal program that is gone is busy with nothing");
    }
}
