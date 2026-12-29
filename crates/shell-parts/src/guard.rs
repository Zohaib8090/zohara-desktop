//! What the shell keeps from its start: the compositor's own connection for the window pictures (its standard input, made by
//! `compositor/src/session/shell_proc.rs`), and the shell's standing against other programs of the same person.
//!
//! Only a shell started with `--pictures-on-stdin` has the connection. It is taken first and standard input is given to
//! /dev/null, so no program the shell starts can inherit it. Once GTK has started (`close_to_others`) the shell is made
//! non-dumpable: a program of the same person cannot attach to it, read its memory or take its descriptors (the kernel
//! refuses that for a process that is not dumpable; root and the kernel are not stopped).
//!
//! Not before GTK has started: xdg-desktop-portal looks at a program's `/proc/<pid>/root` at its first call, refuses one it
//! cannot look at, and remembers the answer for the connection. GTK reads light or dark, the icons and the text size there,
//! and makes that first call as it starts. In that moment only the kernel's ptrace rule (yama, on by default) protects it.
//!
//! A shell without the connection stays as it is: under Plasma, KWin knows the shell by `/proc/<pid>/exe` and would refuse
//! a non-dumpable one the window list.

use std::{
    fs::File,
    io::IoSliceMut,
    mem::MaybeUninit,
    os::{
        fd::{AsFd, OwnedFd},
        unix::net::{UnixDatagram, UnixStream},
    },
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use rustix::{
    fs::{FileType, fstat},
    io::{FdFlags, fcntl_setfd},
    net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, recvmsg, sockopt},
    process::{DumpableBehavior, set_dumpable_behavior},
    stdio::{dup2_stdin, dup2_stdout, stderr, stdin, stdout},
};

/// The argument that says standard input is the picture connection.
pub const PICTURES_ARG: &str = "--pictures-on-stdin";

/// The argument that says standard output is the keys connection (the on-screen keyboard sends its keys through it).
pub const KEYS_ARG: &str = "--keys-on-stdout";

/// The argument that says the private line's end comes over the picture connection, before anything else there.
pub const LINK_ARG: &str = "--link-with-pictures";

/// The picture connection, taken by `keep_picture_connection` and given to `thumbs_bus::ThumbBus::start` once.
static PICTURES: Mutex<Option<OwnedFd>> = Mutex::new(None);

/// The keys connection, taken by `keep_keys_connection` and given to the on-screen keyboard once.
static KEYS: Mutex<Option<OwnedFd>> = Mutex::new(None);

/// The compositor started this shell (it gave it the picture connection).
static STARTED_BY_COMPOSITOR: AtomicBool = AtomicBool::new(false);

/// Whether this is the compositor's own shell: only it may ask for a screenshot after a delay.
pub fn started_by_compositor() -> bool {
    STARTED_BY_COMPOSITOR.load(Ordering::Relaxed)
}

/// The compositor's process: our parent when it started this shell, else the one that listens on the Wayland socket.
/// A report of a screenshot is taken from that process alone.
pub fn compositor_pid() -> Option<u32> {
    if started_by_compositor() {
        return Some(std::os::unix::process::parent_id());
    }
    let display = std::env::var_os("WAYLAND_DISPLAY")?;
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    listener_of(&Path::new(&runtime).join(display))
}

/// The process that listens on this socket, as the kernel says.
fn listener_of(socket: &Path) -> Option<u32> {
    let stream = UnixStream::connect(socket).ok()?;
    let peer = sockopt::socket_peercred(&stream).ok()?;
    u32::try_from(peer.pid.as_raw_nonzero().get()).ok()
}

/// Has the kernel name the sender of every datagram `socket` is sent from now on.
pub fn name_senders(socket: &UnixDatagram) {
    if let Err(e) = sockopt::set_socket_passcred(socket, true) {
        eprintln!("zohara-shell: senders are not known, so no screenshot is reported: {e}");
    }
}

/// One datagram, and the process that sent it as the kernel says (which a sender cannot make up).
pub fn receive(socket: &UnixDatagram, buffer: &mut [u8]) -> Option<(usize, Option<u32>)> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmCredentials(1))];
    let mut ancillary = RecvAncillaryBuffer::new(&mut space);
    let got = recvmsg(socket, &mut [IoSliceMut::new(buffer)], &mut ancillary, RecvFlags::CMSG_CLOEXEC).ok()?;
    let sender = ancillary.drain().find_map(|m| match m {
        RecvAncillaryMessage::ScmCredentials(c) => u32::try_from(c.pid.as_raw_nonzero().get()).ok(),
        _ => None,
    });
    Some((got.bytes, sender))
}

/// Whether a descriptor is a socket: nothing else can be the picture connection.
fn is_socket(fd: impl AsFd) -> bool {
    fstat(fd).is_ok_and(|s| FileType::from_raw_mode(s.st_mode).is_socket())
}

/// The descriptor that lies beside the next byte of a socket.
fn receive_descriptor(socket: impl AsFd) -> Option<OwnedFd> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut ancillary = RecvAncillaryBuffer::new(&mut space);
    recvmsg(socket, &mut [IoSliceMut::new(&mut [0u8; 1])], &mut ancillary, RecvFlags::CMSG_CLOEXEC).ok()?;
    ancillary.drain().find_map(|m| match m {
        RecvAncillaryMessage::ScmRights(mut descriptors) => descriptors.next(),
        _ => None,
    })
}

/// Takes standard input as the picture connection when `args` say it is one, and points standard input at /dev/null.
/// Called first thing in the shell.
pub fn keep_picture_connection(args: &[String]) {
    if !args.iter().any(|a| a == PICTURES_ARG) || !is_socket(stdin()) {
        return;
    }
    // the line's end comes first, beside one byte that must not be left for the picture connection to read
    if args.iter().any(|a| a == LINK_ARG) {
        match receive_descriptor(stdin()) {
            Some(line) => shell_services::control::adopt_link(line),
            None => eprintln!("zohara-shell: no private line came, so no sign of sharing or recording"),
        }
    }
    let Ok(fd) = stdin().try_clone_to_owned() else { return };
    let pointed = File::open("/dev/null").map(|null| dup2_stdin(&null).is_ok()).unwrap_or(false);
    if !pointed {
        // without /dev/null the connection must at least not be passed on to a program the shell starts
        let _ = fcntl_setfd(stdin(), FdFlags::CLOEXEC);
    }
    if let Ok(mut slot) = PICTURES.lock() {
        *slot = Some(fd);
        STARTED_BY_COMPOSITOR.store(true, Ordering::Relaxed);
    }
}

/// The picture connection, if `keep_picture_connection` kept one; it is given out once.
pub fn take_picture_connection() -> Option<OwnedFd> {
    PICTURES.lock().ok()?.take()
}

/// Takes standard output as the keys connection when `args` say it is one, and points standard output where standard error
/// goes, so that what the shell and the programs it starts print is still logged. Called first thing in the shell, after
/// the picture connection.
pub fn keep_keys_connection(args: &[String]) {
    if !args.iter().any(|a| a == KEYS_ARG) || !is_socket(stdout()) {
        return;
    }
    let Ok(fd) = stdout().try_clone_to_owned() else { return };
    let pointed = dup2_stdout(stderr()).is_ok() || File::options().write(true).open("/dev/null").map(|null| dup2_stdout(&null).is_ok()).unwrap_or(false);
    if !pointed {
        // the connection must at least not be passed on to a program the shell starts
        let _ = fcntl_setfd(stdout(), FdFlags::CLOEXEC);
    }
    if let Ok(mut slot) = KEYS.lock() {
        *slot = Some(fd);
    }
}

/// The keys connection, if `keep_keys_connection` kept one; it is given out once.
pub fn take_keys_connection() -> Option<OwnedFd> {
    KEYS.lock().ok()?.take()
}

/// Makes a shell that has the picture connection non-dumpable: no other program of the same person may attach to it or
/// read its memory. Called once GTK has started, before the pictures' connection is used.
pub fn close_to_others() {
    let kept = PICTURES.lock().is_ok_and(|slot| slot.is_some()) || KEYS.lock().is_ok_and(|slot| slot.is_some());
    if !kept {
        return;
    }
    if let Err(e) = set_dumpable_behavior(DumpableBehavior::NotDumpable) {
        eprintln!("zohara-shell: other programs may still read the shell's memory: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_private_lines_end_is_taken_and_what_follows_is_left() {
        use std::io::{IoSlice, Read, Write};
        let (mut compositor, mut shell) = UnixStream::pair().unwrap();
        let (line, far) = UnixDatagram::pair().unwrap();
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut ancillary = rustix::net::SendAncillaryBuffer::new(&mut space);
        let descriptors = [far.as_fd()];
        ancillary.push(rustix::net::SendAncillaryMessage::ScmRights(&descriptors));
        rustix::net::sendmsg(&compositor, &[IoSlice::new(&[0])], &mut ancillary, rustix::net::SendFlags::NOSIGNAL).unwrap();
        compositor.write_all(b"wayland").unwrap();
        let taken = UnixDatagram::from(receive_descriptor(&shell).expect("the descriptor"));
        taken.send(b"hello").unwrap();
        let mut buffer = [0u8; 16];
        assert_eq!(line.recv(&mut buffer).unwrap(), 5);
        let mut rest = [0u8; 7];
        shell.read_exact(&mut rest).unwrap();
        assert_eq!(&rest, b"wayland", "one byte went with the descriptor, no more");
    }

    #[test]
    fn the_sender_of_a_datagram_and_the_listener_of_a_socket_are_named() {
        let (one, other) = UnixDatagram::pair().unwrap();
        name_senders(&other);
        one.send(b"hello").unwrap();
        let mut buffer = [0u8; 64];
        assert_eq!(receive(&other, &mut buffer), Some((5, Some(std::process::id()))));

        let path = std::env::temp_dir().join(format!("zohara-listener-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let _listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        assert_eq!(listener_of(&path), Some(std::process::id()));
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn only_a_socket_can_be_the_picture_connection() {
        let (one, _other) = std::os::unix::net::UnixStream::pair().unwrap();
        assert!(is_socket(&one));
        assert!(!is_socket(File::open("/dev/null").unwrap()));
    }
}
