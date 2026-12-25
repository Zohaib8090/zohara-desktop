//! Reads what is copied, for the clipboard history. It uses the data control protocol, which the compositor offers to
//! every program that is not an X program (`x11::may_use`), so the shell needs no more access than before. Its own
//! thread runs the Wayland connection; each copy is read on a thread of its own with a time limit and a size cap, so a
//! program that is slow or stuck never holds the shell up. Nothing read is written to disk or to a log.

use std::{
    io::pipe,
    os::fd::{AsFd, OwnedFd},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::Errno,
};
use shell_model::clipboard::{Clip, Want, clip_from_bytes, want};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_registry, wl_seat::WlSeat},
};
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1::{self, ZwlrDataControlDeviceV1},
    zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
    zwlr_data_control_offer_v1::{self, ZwlrDataControlOfferV1},
};

/// How long one copy may take to be read. A program that is slower is not kept.
const WAIT: Duration = Duration::from_secs(2);
/// Reads at once. A copy that comes while this many are on their way is not read.
const MOST_READS: usize = 2;

/// Starts the watcher. The copies it reads come on the returned channel. If the compositor offers no data control,
/// nothing comes and the reason is printed, without any content.
pub fn start() -> Receiver<Clip> {
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("clipboard-watch".into())
        .spawn(move || {
            if let Err(e) = run(tx) {
                eprintln!("shell-surface: clipboard history is off: {e}");
            }
        });
    if let Err(e) = spawned {
        eprintln!("shell-surface: clipboard history is off: {e}");
    }
    rx
}

/// The MIME types of an offer, collected as the compositor announces them.
#[derive(Default)]
struct Mimes(Mutex<Vec<String>>);

impl Mimes {
    fn list(&self) -> Vec<String> {
        self.0.lock().map(|m| m.clone()).unwrap_or_default()
    }

    fn add(&self, mime: String) {
        if let Ok(mut m) = self.0.lock() {
            m.push(mime);
        }
    }
}

struct Watch {
    tx: Sender<Clip>,
    conn: Connection,
    reading: Arc<AtomicUsize>,
}

fn run(tx: Sender<Clip>) -> Result<(), String> {
    let conn = Connection::connect_to_env().map_err(|e| e.to_string())?;
    let (globals, mut queue) = registry_queue_init::<Watch>(&conn).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    // version 1 only: version 2 adds the primary selection, an offer for every bit of text marked with the mouse,
    // which would each have to be destroyed and is not wanted here
    let manager: ZwlrDataControlManagerV1 =
        globals.bind(&qh, 1..=1, ()).map_err(|e| e.to_string())?;
    let seat: WlSeat = globals.bind(&qh, 1..=9, ()).map_err(|e| e.to_string())?;
    let mut watch = Watch {
        tx,
        conn: conn.clone(),
        reading: Arc::new(AtomicUsize::new(0)),
    };
    let _device = manager.get_data_device(&seat, &qh, ());
    conn.flush().map_err(|e| e.to_string())?;
    loop {
        queue
            .blocking_dispatch(&mut watch)
            .map_err(|e| e.to_string())?;
    }
}

impl Watch {
    /// The selection changed to `offer`: asks for the one type worth keeping, and reads it elsewhere.
    fn selection(&self, offer: &ZwlrDataControlOfferV1) {
        let mimes = offer.data::<Mimes>().map(Mimes::list).unwrap_or_default();
        let refs: Vec<&str> = mimes.iter().map(String::as_str).collect();
        let Some(kind) = want(&refs) else {
            offer.destroy();
            return;
        };
        if self.reading.load(Ordering::SeqCst) >= MOST_READS {
            offer.destroy();
            return;
        }
        let Ok((read, write)) = pipe() else {
            offer.destroy();
            return;
        };
        offer.receive(kind.mime().to_owned(), write.as_fd());
        drop(write);
        offer.destroy();
        let _ = self.conn.flush();
        self.reading.fetch_add(1, Ordering::SeqCst);
        let (tx, reading) = (self.tx.clone(), Arc::clone(&self.reading));
        let spawned = std::thread::Builder::new()
            .name("clipboard-read".into())
            .spawn(move || {
                if let Some(clip) = read_copy(read.into(), kind) {
                    let _ = tx.send(clip);
                }
                reading.fetch_sub(1, Ordering::SeqCst);
            });
        if spawned.is_err() {
            self.reading.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// Reads one copy within [`WAIT`] and up to the size cap. Anything late, too big or not usable is dropped.
fn read_copy(read: OwnedFd, kind: Want) -> Option<Clip> {
    let deadline = Instant::now() + WAIT;
    let limit = kind.read_limit();
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    loop {
        let left = deadline.checked_duration_since(Instant::now())?;
        let timeout = Timespec {
            tv_sec: i64::try_from(left.as_secs()).unwrap_or(i64::MAX),
            tv_nsec: i64::from(left.subsec_nanos()),
        };
        let mut fds = [PollFd::new(&read, PollFlags::IN | PollFlags::HUP)];
        match poll(&mut fds, Some(&timeout)) {
            Ok(0) => return None,
            Ok(_) => {}
            Err(Errno::INTR) => continue,
            Err(_) => return None,
        }
        // ready to read: a read here does not wait
        match rustix::io::read(read.as_fd(), &mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if bytes.len() + n > limit {
                    return None;
                }
                bytes.extend_from_slice(&chunk[..n]);
            }
            Err(Errno::AGAIN | Errno::INTR) => continue,
            Err(_) => return None,
        }
    }
    clip_from_bytes(kind, bytes)
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Watch {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlSeat, ()> for Watch {
    fn event(
        _: &mut Self,
        _: &WlSeat,
        _: wayland_client::protocol::wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrDataControlManagerV1, ()> for Watch {
    fn event(
        _: &mut Self,
        _: &ZwlrDataControlManagerV1,
        _: <ZwlrDataControlManagerV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrDataControlDeviceV1, ()> for Watch {
    fn event(
        state: &mut Self,
        _: &ZwlrDataControlDeviceV1,
        event: zwlr_data_control_device_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // only what is copied with Ctrl+C: the primary selection is not announced to version 1
        if let zwlr_data_control_device_v1::Event::Selection { id: Some(offer) } = event {
            state.selection(&offer);
        }
    }

    event_created_child!(Watch, ZwlrDataControlDeviceV1, [
        zwlr_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ZwlrDataControlOfferV1, Mimes::default()),
    ]);
}

impl Dispatch<ZwlrDataControlOfferV1, Mimes> for Watch {
    fn event(
        _: &mut Self,
        _: &ZwlrDataControlOfferV1,
        event: zwlr_data_control_offer_v1::Event,
        data: &Mimes,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_data_control_offer_v1::Event::Offer { mime_type } = event {
            data.add(mime_type);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use shell_model::clipboard::MAX_TEXT;

    use super::*;

    #[test]
    fn a_copy_is_read_to_its_end() {
        let (read, mut write) = pipe().unwrap();
        write.write_all(b"hello").unwrap();
        drop(write);
        assert_eq!(
            read_copy(read.into(), Want::Text("text/plain")),
            Some(Clip::Text("hello".into()))
        );
    }

    #[test]
    fn a_copy_over_the_size_cap_is_dropped() {
        let (read, mut write) = pipe().unwrap();
        // written by another thread: a pipe holds less than the copy, so this would wait for the reader
        let writer = std::thread::spawn(move || {
            let _ = write.write_all(&vec![b'a'; MAX_TEXT + 1]);
        });
        assert_eq!(read_copy(read.into(), Want::Text("text/plain")), None);
        let _ = writer.join();
    }

    #[test]
    fn a_source_that_never_finishes_is_given_up() {
        let (read, write) = pipe().unwrap();
        let start = Instant::now();
        assert_eq!(read_copy(read.into(), Want::Text("text/plain")), None);
        assert!(start.elapsed() >= WAIT);
        drop(write);
    }
}
