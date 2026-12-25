//! Administrator password requests on the system bus: the shell registers as polkit's authentication agent for its
//! login session, and answers polkit's requests with its own dialog. The password is checked only by polkit's helper
//! (the socket-activated `polkit-agent-helper-1`, or the setuid one as a fallback), never by this code. Only polkit may
//! call the agent object; one request is on the screen at a time, up to four wait behind it. The password goes from
//! the dialog to the helper's thread as bytes and is wiped after it is written. It is never logged, stored in a
//! property or put in an argument. The rules are in `shell_model::polkit`.

use std::cell::{Cell, RefCell};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use gtk4::glib::{self, Variant, VariantDict, VariantTy, variant::ToVariant};
use gtk4::gio;
use shell_model::polkit::{
    BAD_ANSWER, HELPER, HELPER_SECS, Line, MOST_LINE, MOST_MESSAGE, MOST_TEXT, MOST_USERS, SOCKET, Subject, WRONG, Waiting,
    answer_ok, asking_pid, clean_text, cookie_ok, cut_text, detail_lines, helper_line, pick_user, start_time, subject_for, user_for_uid,
    wipe,
};

const SERVICE: &str = "org.freedesktop.PolicyKit1";
const AUTHORITY: &str = "org.freedesktop.PolicyKit1.Authority";
const AUTHORITY_PATH: &str = "/org/freedesktop/PolicyKit1/Authority";
const AGENT: &str = "org.freedesktop.PolicyKit1.AuthenticationAgent";
const AGENT_PATH: &str = "/org/zohara/shell/polkit/agent";
/// Short calls to polkit: registration and its removal.
const CALL_MS: u32 = 5_000;
const CANCELLED: &str = "org.freedesktop.PolicyKit1.Error.Cancelled";
const FAILED: &str = "org.freedesktop.PolicyKit1.Error.Failed";
const REJECTED: &str = "org.freedesktop.DBus.Error.AccessDenied";
const INVALID: &str = "org.freedesktop.DBus.Error.InvalidArgs";
const UNKNOWN: &str = "org.freedesktop.DBus.Error.UnknownMethod";

const AGENT_XML: &str = r#"<node><interface name="org.freedesktop.PolicyKit1.AuthenticationAgent">
<method name="BeginAuthentication">
<arg name="action_id" type="s" direction="in"/><arg name="message" type="s" direction="in"/>
<arg name="icon_name" type="s" direction="in"/><arg name="details" type="a{ss}" direction="in"/>
<arg name="cookie" type="s" direction="in"/><arg name="identities" type="a(sa{sv})" direction="in"/>
</method>
<method name="CancelAuthentication"><arg name="cookie" type="s" direction="in"/></method>
</interface></node>"#;

/// Most detail pairs read from polkit's message before the bounds of `shell_model::polkit` apply.
const MOST_DETAILS_READ: usize = 64;
/// The longest passwd file read, in bytes.
const PASSWD_MOST: u64 = 1 << 20;

/// One request as the dialog shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    /// polkit's message, as plain text
    pub message: String,
    /// the action's id
    pub action: String,
    /// the detail lines polkit sent (key and value)
    pub details: Vec<(String, String)>,
    /// the users the request can be for, by user id, with their names
    pub users: Vec<(u32, String)>,
    /// the user chosen first: the person's own when offered
    pub pick: Option<u32>,
}

/// What the dialog is told, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ui {
    /// a request is on the screen now (the dialog clears its field)
    Show(Asked),
    /// the helper asks a question; a hidden one is a password, a shown one a code
    Ask { hidden: bool, text: String },
    /// a message: the password was not right, or the helper said something
    Say(String),
    /// the password was not right: the field asks for it again
    Retry(String),
    /// no request is on the screen
    Hide,
}

/// How one session with the helper ended.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Granted,
    Wrong,
    Failed(String),
}

/// What the helper's thread tells the main loop. Strings only: nothing that is not text leaves the thread.
#[derive(Debug)]
enum Event {
    Ask { hidden: bool, text: String },
    Say(String),
    Done(Outcome),
}

/// A request polkit made and has not had an answer to.
struct Pending {
    cookie: String,
    asked: Asked,
    invocation: gio::DBusMethodInvocation,
}

/// The request on the screen, with its helper session while one runs.
struct Current {
    pending: Pending,
    session: Option<Session>,
    serial: u64,
}

/// The channel to a helper session: answers go in, and the stream is shut when the session is dropped.
struct Session {
    answers: mpsc::Sender<Vec<u8>>,
    stop: Option<UnixStream>,
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(stream) = self.stop.take() {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
    }
}

#[derive(Default)]
struct Inner {
    connection: RefCell<Option<gio::DBusConnection>>,
    watch: RefCell<Option<gio::WatcherId>>,
    /// the unique name polkit has on the bus: only its calls reach the agent
    owner: RefCell<Option<String>>,
    registered: Cell<bool>,
    current: RefCell<Option<Current>>,
    waiting: RefCell<Waiting<Pending>>,
    serial: Cell<u64>,
    listener: RefCell<Option<Rc<dyn Fn(Ui)>>>,
}

/// The shell's polkit agent, one for the program.
#[derive(Clone)]
pub struct Agent(Rc<Inner>);

impl Agent {
    /// Starts the agent: connects to the system bus, exports the agent object and registers it with polkit for this
    /// login session. `listener` is told what the dialog shows. Nothing is registered when the session cannot be named.
    pub fn start(listener: Rc<dyn Fn(Ui)>) -> Agent {
        let agent = Agent(Rc::default());
        *agent.0.listener.borrow_mut() = Some(listener);
        let this = agent.clone();
        gio::bus_get(gio::BusType::System, gio::Cancellable::NONE, move |got| match got {
            Ok(connection) => this.connected(connection),
            Err(err) => eprintln!("zohara-shell: polkit: no system bus: {err}"),
        });
        agent
    }

    /// Whether polkit accepted the registration.
    pub fn is_registered(&self) -> bool {
        self.0.registered.get()
    }

    /// Whether a request is on the screen or waiting.
    pub fn busy(&self) -> bool {
        self.0.current.borrow().is_some() || !self.0.waiting.borrow().is_empty()
    }

    /// The person allowed the request for `uid`, with this password. The bytes are wiped whatever happens.
    pub fn allow(&self, uid: u32, mut password: Vec<u8>) {
        let name = self
            .0
            .current
            .borrow()
            .as_ref()
            .filter(|c| c.session.is_none())
            .and_then(|c| c.pending.asked.users.iter().find(|(u, _)| *u == uid).map(|(_, n)| n.clone()));
        let Some(name) = name else {
            wipe(&mut password);
            return;
        };
        if !answer_ok(&password) {
            wipe(&mut password);
            return self.tell(Ui::Say(BAD_ANSWER.to_owned()));
        }
        self.start_session(&name, Some(password));
    }

    /// The answer to a question the helper asked (a code, or the password again). Wiped after it is sent.
    pub fn reply(&self, mut answer: Vec<u8>) {
        let sent = self.0.current.borrow().as_ref().and_then(|c| c.session.as_ref()).map(|s| s.answers.clone());
        match sent {
            Some(sender) if answer_ok(&answer) => {
                // a session that has gone gives the bytes back: they are wiped here
                if let Err(mpsc::SendError(mut back)) = sender.send(answer) {
                    wipe(&mut back);
                }
            }
            _ => wipe(&mut answer),
        }
    }

    /// The person said no, or the screen locked: the request on the screen is refused with polkit's own cancel.
    pub fn cancel(&self) {
        self.end(Err((CANCELLED, "Authentication was cancelled.".to_owned())));
    }

    /// Refuses the request on the screen and every one that waits (the screen locked: none may come up behind it).
    pub fn cancel_all(&self) {
        self.drop_waiting("Authentication was cancelled.");
        self.cancel();
    }

    fn drop_waiting(&self, text: &str) {
        while let Some(pending) = self.0.waiting.borrow_mut().pop() {
            pending.invocation.return_dbus_error(CANCELLED, text);
        }
    }

    /// Removes the agent from polkit and refuses everything it holds. Called when the shell ends.
    pub fn shut_down(&self) {
        self.drop_waiting("The shell ended.");
        self.cancel();
        if self.0.registered.replace(false)
            && let Some(connection) = self.0.connection.borrow().clone()
            && let Some(subject) = subject_variant()
        {
            // polkit takes the path as a string, not as an object path
            let arg = Variant::tuple_from_iter([subject, AGENT_PATH.to_variant()]);
            call(&connection, SERVICE, AUTHORITY_PATH, AUTHORITY, "UnregisterAuthenticationAgent", Some(&arg), CALL_MS, |_| {});
        }
    }

    fn connected(&self, connection: gio::DBusConnection) {
        if let Err(err) = self.export(&connection) {
            eprintln!("zohara-shell: polkit: {err}");
            return;
        }
        *self.0.connection.borrow_mut() = Some(connection.clone());
        let (came, went) = (self.clone(), self.clone());
        let watch = gio::bus_watch_name_on_connection(
            &connection,
            SERVICE,
            gio::BusNameWatcherFlags::AUTO_START,
            move |_, _, owner| came.owner_came(owner),
            move |_, _| went.owner_went(),
        );
        *self.0.watch.borrow_mut() = Some(watch);
    }

    fn export(&self, connection: &gio::DBusConnection) -> Result<(), glib::Error> {
        let info = gio::DBusNodeInfo::for_xml(AGENT_XML)?;
        let Some(interface) = info.lookup_interface(AGENT) else {
            return Ok(());
        };
        let this = self.clone();
        connection
            .register_object(AGENT_PATH, &interface)
            .method_call(move |_, sender, _, _, method, args, invocation| {
                this.agent_call(sender.unwrap_or_default(), method, &args, invocation);
            })
            .build()?;
        Ok(())
    }

    /// polkit is on the bus: the agent is registered with it.
    fn owner_came(&self, owner: &str) {
        *self.0.owner.borrow_mut() = Some(owner.to_owned());
        self.register();
    }

    /// polkit is gone: its request is dropped, and the agent is registered again when it comes back.
    fn owner_went(&self) {
        self.0.owner.borrow_mut().take();
        self.0.registered.set(false);
        self.cancel_all();
    }

    fn register(&self) {
        let Some(connection) = self.0.connection.borrow().clone() else {
            return;
        };
        let Some(subject) = subject_variant() else {
            eprintln!("zohara-shell: polkit: no login session or process to register for");
            return;
        };
        let locale = clean_text(&std::env::var("LANG").unwrap_or_default(), 32);
        let locale = if locale.is_empty() { "C".to_owned() } else { locale };
        let arg = register_args(subject, &locale);
        let this = self.clone();
        call(&connection, SERVICE, AUTHORITY_PATH, AUTHORITY, "RegisterAuthenticationAgent", Some(&arg), CALL_MS, move |reply| {
            match reply {
                Ok(_) => {
                    this.0.registered.set(true);
                    eprintln!("zohara-shell: polkit: agent registered");
                }
                Err(err) => eprintln!("zohara-shell: polkit: not registered: {}", remote_name(&err)),
            }
        });
    }

    /// polkit calls the agent. Only polkit itself is answered.
    fn agent_call(&self, sender: &str, method: &str, args: &Variant, invocation: gio::DBusMethodInvocation) {
        let from_polkit = !sender.is_empty() && self.0.owner.borrow().as_deref() == Some(sender);
        if !from_polkit {
            return invocation.return_dbus_error(REJECTED, "not from polkit");
        }
        match method {
            "BeginAuthentication" => self.begin(args, invocation),
            "CancelAuthentication" => {
                let cookie = args.child_value(0).str().unwrap_or_default().to_owned();
                self.cancel_cookie(&cookie);
                invocation.return_value(None);
            }
            _ => invocation.return_dbus_error(UNKNOWN, "no such method"),
        }
    }

    /// A request from polkit: shown now, or waits behind the one on the screen.
    fn begin(&self, args: &Variant, invocation: gio::DBusMethodInvocation) {
        let text = |i: usize| args.child_value(i).str().unwrap_or_default().to_owned();
        let cookie = text(4);
        if !cookie_ok(&cookie) {
            return invocation.return_dbus_error(INVALID, "bad cookie");
        }
        let offered = read_identities(&args.child_value(5));
        let users = named(&offered);
        let details = read_details(&args.child_value(3));
        let path = asking_pid(&details).and_then(program_of);
        let asked = Asked {
            message: cut_text(&text(1), MOST_MESSAGE),
            action: clean_text(&text(0), MOST_TEXT),
            details: detail_lines(&details, path.as_deref()),
            pick: pick_user(&offered, own_uid()),
            users,
        };
        let pending = Pending { cookie, asked, invocation };
        if self.0.current.borrow().is_none() {
            return self.show(pending);
        }
        let full = self.0.waiting.borrow_mut().push(pending);
        if let Err(pending) = full {
            pending.invocation.return_dbus_error(FAILED, "too many requests are waiting");
        }
    }

    fn show(&self, pending: Pending) {
        let serial = self.0.serial.get() + 1;
        self.0.serial.set(serial);
        let asked = pending.asked.clone();
        *self.0.current.borrow_mut() = Some(Current { pending, session: None, serial });
        self.tell(Ui::Show(asked));
    }

    /// Takes the request on the screen and answers polkit with `reply`, then shows the next one that waits.
    fn end(&self, reply: Result<(), (&'static str, String)>) {
        let taken = self.0.current.borrow_mut().take();
        let Some(mut current) = taken else {
            return;
        };
        current.session.take();
        match reply {
            Ok(()) => current.pending.invocation.return_value(None),
            Err((name, text)) => current.pending.invocation.return_dbus_error(name, &text),
        }
        self.tell(Ui::Hide);
        self.next();
    }

    fn next(&self) {
        let next = self.0.waiting.borrow_mut().pop();
        if let Some(pending) = next {
            self.show(pending);
        }
    }

    fn cancel_cookie(&self, cookie: &str) {
        let on_screen = self.0.current.borrow().as_ref().is_some_and(|c| c.pending.cookie == cookie);
        if on_screen {
            return self.cancel();
        }
        let took = self.0.waiting.borrow_mut().take(|p| p.cookie == cookie);
        if let Some(pending) = took {
            pending.invocation.return_dbus_error(CANCELLED, "Authentication was cancelled.");
        }
    }

    /// Starts a helper session for `user` with the first password, and listens to what it says.
    fn start_session(&self, user: &str, mut initial: Option<Vec<u8>>) {
        let found = self.0.current.borrow().as_ref().map(|c| (c.serial, c.pending.cookie.clone()));
        let Some((serial, cookie)) = found else {
            return wipe_secret(initial);
        };
        let link = match open_helper(user) {
            Ok(link) => link,
            Err(text) => {
                wipe_secret(initial.take());
                return self.end(Err((FAILED, text)));
            }
        };
        let (answers_tx, answers_rx) = mpsc::channel::<Vec<u8>>();
        let (events_tx, events_rx) = mpsc::channel::<(u64, Event)>();
        let stop = link.stop.as_ref().and_then(|s| s.try_clone().ok());
        let user = user.to_owned();
        let spawned = std::thread::Builder::new().name("zohara-admin-helper".into()).spawn(move || {
            helper_session(link, &user, &cookie, initial, &answers_rx, serial, &events_tx);
        });
        if spawned.is_err() {
            return self.end(Err((FAILED, "The helper could not be started.".to_owned())));
        }
        // the helper's thread says what it has to the main loop, which is looked at every 50 ms until the thread is done
        let this = self.clone();
        glib::timeout_add_local(Duration::from_millis(50), move || loop {
            match events_rx.try_recv() {
                Ok((serial, event)) => this.event(serial, event),
                Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => return glib::ControlFlow::Break,
            }
        });
        if let Some(current) = self.0.current.borrow_mut().as_mut()
            && current.serial == serial
        {
            current.session = Some(Session { answers: answers_tx, stop });
        }
    }

    fn event(&self, serial: u64, event: Event) {
        let live = self.0.current.borrow().as_ref().is_some_and(|c| c.serial == serial);
        if !live {
            return;
        }
        match event {
            Event::Ask { hidden, text } => self.tell(Ui::Ask { hidden, text: clean_text(&text, MOST_MESSAGE) }),
            Event::Say(text) => self.tell(Ui::Say(clean_text(&text, MOST_MESSAGE))),
            Event::Done(Outcome::Granted) => self.end(Ok(())),
            Event::Done(Outcome::Failed(text)) => self.end(Err((FAILED, text))),
            Event::Done(Outcome::Wrong) => {
                if let Some(current) = self.0.current.borrow_mut().as_mut() {
                    current.session = None;
                }
                self.tell(Ui::Retry(WRONG.to_owned()));
            }
        }
    }

    fn tell(&self, ui: Ui) {
        let listener = self.0.listener.borrow().clone();
        if let Some(listener) = listener {
            listener(ui);
        }
    }
}

/// The helper's side of one request, on its own thread: the user and cookie are written, then each question of the
/// helper is answered with the first password or with a reply from the dialog. The helper ends with SUCCESS or FAILURE.
fn helper_session(
    link: Link,
    user: &str,
    cookie: &str,
    initial: Option<Vec<u8>>,
    answers: &mpsc::Receiver<Vec<u8>>,
    serial: u64,
    events: &mpsc::Sender<(u64, Event)>,
) {
    let Link { mut reader, mut writer, child, stop } = link;
    // only the socket's helper is told the user: the started one has it as its argument, and would take the line for
    // the cookie and the cookie for a password
    let user = child.is_none().then_some(user);
    let say = |event: Event| {
        let _ = events.send((serial, event));
    };
    let mut initial = initial;
    let outcome = converse(&mut reader, &mut writer, user, cookie, &mut initial, answers, &say);
    wipe_secret(initial.take());
    say(Event::Done(outcome));
    drop(writer);
    drop(reader);
    drop(stop);
    if let Some(mut child) = child {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn converse(
    reader: &mut Box<dyn BufRead + Send>,
    writer: &mut Box<dyn std::io::Write + Send>,
    user: Option<&str>,
    cookie: &str,
    initial: &mut Option<Vec<u8>>,
    answers: &mpsc::Receiver<Vec<u8>>,
    say: &dyn Fn(Event),
) -> Outcome {
    let told = user.map_or(Ok(()), |user| send(writer.as_mut(), user.as_bytes()));
    if told.is_err() || send(writer.as_mut(), cookie.as_bytes()).is_err() {
        return Outcome::Failed("The helper did not take the request.".to_owned());
    }
    loop {
        let mut line = String::new();
        // a line is read up to its bound: a helper that never ends one cannot fill the memory
        match (&mut *reader).take(MOST_LINE as u64 + 1).read_line(&mut line) {
            Ok(0) => return Outcome::Failed("The helper stopped.".to_owned()),
            Ok(_) => {}
            Err(_) => return Outcome::Failed("The helper did not answer in time.".to_owned()),
        }
        match helper_line(&line) {
            Line::Hidden(text) => {
                let answer = match initial.take() {
                    Some(first) => first,
                    None => {
                        say(Event::Ask { hidden: true, text });
                        match answers.recv_timeout(Duration::from_secs(HELPER_SECS)) {
                            Ok(answer) => answer,
                            Err(_) => return Outcome::Failed("No answer was given.".to_owned()),
                        }
                    }
                };
                let sent = write_answer(writer.as_mut(), answer);
                if sent.is_err() {
                    return Outcome::Failed("The helper did not take the answer.".to_owned());
                }
            }
            Line::Shown(text) => {
                say(Event::Ask { hidden: false, text });
                match answers.recv_timeout(Duration::from_secs(HELPER_SECS)) {
                    Ok(answer) => {
                        if write_answer(writer.as_mut(), answer).is_err() {
                            return Outcome::Failed("The helper did not take the answer.".to_owned());
                        }
                    }
                    Err(_) => return Outcome::Failed("No answer was given.".to_owned()),
                }
            }
            Line::Error(text) | Line::Info(text) => say(Event::Say(text)),
            Line::Success => return Outcome::Granted,
            Line::Failure => return Outcome::Wrong,
            Line::Other => {}
        }
    }
}

/// Wipes a password that will not be sent, if there is one.
fn wipe_secret(secret: Option<Vec<u8>>) {
    if let Some(mut bytes) = secret {
        wipe(&mut bytes);
    }
}

/// Writes an answer and its line break, then wipes the bytes whatever happened.
fn write_answer(writer: &mut dyn Write, mut answer: Vec<u8>) -> std::io::Result<()> {
    let sent = if answer_ok(&answer) { send(writer, &answer) } else { Err(std::io::ErrorKind::InvalidInput.into()) };
    wipe(&mut answer);
    sent
}

/// One line to the helper.
fn send(writer: &mut dyn Write, bytes: &[u8]) -> std::io::Result<()> {
    writer.write_all(bytes)?;
    writer.write_all(b"\n")?;
    writer.flush()
}

/// The arguments of `RegisterAuthenticationAgent`: the subject, the language and the agent's path, which polkit takes
/// as a plain string (`(sa{sv})ss`).
fn register_args(subject: Variant, locale: &str) -> Variant {
    Variant::tuple_from_iter([subject, locale.to_variant(), AGENT_PATH.to_variant()])
}

/// The program of a process: the file it runs. A process that hides its file is called unknown: its command line says
/// whatever the process wants.
fn program_of(pid: u32) -> Option<String> {
    Some(match std::fs::read_link(format!("/proc/{pid}/exe")) {
        Ok(path) => path.to_string_lossy().into_owned(),
        Err(_) => format!("an unknown program (process {pid})"),
    })
}

/// The pipes to one helper: the socket it listens on, or a helper started as a fallback.
struct Link {
    reader: Box<dyn BufRead + Send>,
    writer: Box<dyn Write + Send>,
    child: Option<Child>,
    stop: Option<UnixStream>,
}

/// Connects to the socket-activated helper, else starts the setuid helper with the user's name.
fn open_helper(user: &str) -> Result<Link, String> {
    if let Ok(stream) = UnixStream::connect(SOCKET) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(HELPER_SECS)));
        let reader = stream.try_clone().map_err(|_| "The helper could not be reached.".to_owned())?;
        let stop = stream.try_clone().ok();
        return Ok(Link { reader: Box::new(BufReader::new(reader)), writer: Box::new(stream), child: None, stop });
    }
    let mut child = Command::new(HELPER)
        .arg(user)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "The helper could not be started.".to_owned())?;
    let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        return Err("The helper could not be talked to.".to_owned());
    };
    Ok(Link { reader: Box::new(BufReader::new(stdout)), writer: Box::new(stdin), child: Some(child), stop: None })
}

/// The subject this agent registers for, as polkit reads it: the login session, else this process with its start time.
fn subject_variant() -> Option<Variant> {
    let session = std::env::var("XDG_SESSION_ID").ok();
    let process = std::fs::read_to_string("/proc/self/stat").ok().and_then(|s| start_time(&s)).map(|start| (std::process::id(), start));
    let dict = VariantDict::new(None);
    match subject_for(session.as_deref(), process)? {
        Subject::Session(id) => {
            dict.insert_value("session-id", &id.to_variant());
            Some(Variant::tuple_from_iter(["unix-session".to_variant(), dict.end()]))
        }
        Subject::Process { pid, start } => {
            dict.insert_value("pid", &pid.to_variant());
            dict.insert_value("start-time", &start.to_variant());
            Some(Variant::tuple_from_iter(["unix-process".to_variant(), dict.end()]))
        }
    }
}

/// The user ids polkit offers, from its `a(sa{sv})` of identities. Only `unix-user` entries count.
fn read_identities(value: &Variant) -> Vec<u32> {
    (0..value.n_children())
        .filter_map(|i| {
            let identity = value.child_value(i);
            if identity.child_value(0).str() != Some("unix-user") {
                return None;
            }
            let dict = identity.child_value(1);
            VariantDict::new(Some(&dict)).lookup::<u32>("uid").ok().flatten()
        })
        .take(MOST_USERS)
        .collect()
}

/// The detail pairs from polkit's `a{ss}`.
fn read_details(value: &Variant) -> Vec<(String, String)> {
    (0..value.n_children().min(MOST_DETAILS_READ))
        .map(|i| {
            let pair = value.child_value(i);
            (pair.child_value(0).str().unwrap_or_default().to_owned(), pair.child_value(1).str().unwrap_or_default().to_owned())
        })
        .collect()
}

/// The offered user ids with their names from the passwd file.
fn named(offered: &[u32]) -> Vec<(u32, String)> {
    let mut passwd = String::new();
    let read = std::fs::File::open("/etc/passwd").and_then(|f| f.take(PASSWD_MOST).read_to_string(&mut passwd));
    if read.is_err() {
        return Vec::new();
    }
    offered.iter().filter_map(|uid| user_for_uid(&passwd, *uid).map(|name| (*uid, name))).collect()
}

/// This process's user id: the owner of its `/proc` entry.
fn own_uid() -> u32 {
    std::fs::metadata("/proc/self").map(|m| m.uid()).unwrap_or(u32::MAX)
}

fn remote_name(err: &glib::Error) -> String {
    gio::DBusError::remote_error(err).map(|name| name.to_string()).unwrap_or_default()
}

/// A short call to polkit whose answer goes to `done`.
fn call(
    connection: &gio::DBusConnection,
    dest: &str,
    path: &str,
    interface: &str,
    method: &str,
    args: Option<&Variant>,
    ms: u32,
    done: impl FnOnce(Result<Variant, glib::Error>) + 'static,
) {
    connection.call(
        Some(dest),
        path,
        interface,
        method,
        args,
        None::<&VariantTy>,
        gio::DBusCallFlags::NONE,
        ms as i32,
        gio::Cancellable::NONE,
        done,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identities_keep_only_unix_users_with_a_uid() {
        let value = Variant::parse(
            Some(VariantTy::new("a(sa{sv})").unwrap()),
            "[('unix-user', {'uid': <uint32 1000>}), ('unix-group', {'gid': <uint32 4>}), ('unix-user', {'uid': <uint32 0>})]",
        )
        .unwrap();
        assert_eq!(read_identities(&value), vec![1000, 0]);
    }

    #[test]
    fn details_read_as_pairs() {
        let value = Variant::parse(Some(VariantTy::new("a{ss}").unwrap()), "{'polkit.message': 'Install', 'command': '/usr/bin/x'}").unwrap();
        let mut pairs = read_details(&value);
        pairs.sort();
        assert_eq!(pairs, vec![("command".to_owned(), "/usr/bin/x".to_owned()), ("polkit.message".to_owned(), "Install".to_owned())]);
    }

    #[test]
    fn the_own_user_id_is_read() {
        assert_ne!(own_uid(), u32::MAX);
    }

    #[test]
    fn registration_is_sent_as_polkit_expects_it() {
        let dict = VariantDict::new(None);
        dict.insert_value("session-id", &"c1".to_variant());
        let subject = Variant::tuple_from_iter(["unix-session".to_variant(), dict.end()]);
        assert_eq!(register_args(subject, "C").type_().as_str(), "((sa{sv})ss)");
    }

    /// What a helper is written, for a session with the user told or not.
    fn written(user: Option<&str>) -> (Outcome, Vec<u8>) {
        struct Sink(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
        impl Write for Sink {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let out = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut writer: Box<dyn Write + Send> = Box::new(Sink(out.clone()));
        let mut reader: Box<dyn BufRead + Send> = Box::new(BufReader::new(&b"PAM_PROMPT_ECHO_OFF Password: \nSUCCESS\n"[..]));
        let (_tx, rx) = mpsc::channel();
        let outcome = converse(&mut reader, &mut writer, user, "cookie", &mut Some(b"pw".to_vec()), &rx, &|_| {});
        let bytes = out.lock().unwrap().clone();
        (outcome, bytes)
    }

    #[test]
    fn the_started_helper_is_not_written_the_user_line() {
        assert_eq!(written(Some("zed")), (Outcome::Granted, b"zed\ncookie\npw\n".to_vec()));
        assert_eq!(written(None), (Outcome::Granted, b"cookie\npw\n".to_vec()));
    }

    #[test]
    fn the_program_of_a_process_is_found() {
        let me = program_of(std::process::id());
        assert_eq!(me, std::env::current_exe().ok().map(|p| p.to_string_lossy().into_owned()));
        // no such process, like one that hides its file, is not named by what it says of itself
        assert_eq!(program_of(u32::MAX), Some(format!("an unknown program (process {})", u32::MAX)));
    }

    #[test]
    fn a_short_answer_is_wiped_and_sent_with_its_break() {
        let mut out: Vec<u8> = Vec::new();
        assert!(write_answer(&mut out, b"pw".to_vec()).is_ok());
        assert_eq!(out, b"pw\n");
        assert!(write_answer(&mut out, b"bad\nline".to_vec()).is_err());
    }
}
