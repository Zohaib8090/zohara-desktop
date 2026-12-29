//! What comes on standard input. The newest picture is kept; the rest are orders.

use std::{
    ffi::OsString,
    io::{ErrorKind, Read},
    os::unix::ffi::OsStringExt,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc::Sender},
};

/// The longest file name of an order, in bytes.
const LONGEST_PATH: usize = 4096;

/// The newest picture. A picture not yet used is replaced by a newer one.
pub type Latest = Arc<Mutex<Option<Arc<Vec<u8>>>>>;

#[derive(Debug, PartialEq, Eq)]
pub enum Order {
    /// Begin to record.
    Go,
    /// Save the last seconds of the replay as this file.
    Save(PathBuf),
    /// Finish the file.
    Quit,
    /// Give up: nothing is kept.
    Cancel,
}

/// Reads until the input ends, which is told as `Quit`. Anything that is not understood ends it in the same way.
pub fn read(mut input: impl Read, frame_bytes: usize, latest: Latest, orders: Sender<Order>) {
    let mut tag = [0u8; 1];
    loop {
        match input.read(&mut tag) {
            Ok(1) => {}
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            _ => break,
        }
        let order = match tag[0] {
            b'F' => {
                let mut picture = vec![0u8; frame_bytes];
                if input.read_exact(&mut picture).is_err() {
                    break;
                }
                if let Ok(mut latest) = latest.lock() {
                    *latest = Some(Arc::new(picture));
                }
                continue;
            }
            b'G' => Order::Go,
            b'S' => {
                let Some(path) = read_path(&mut input) else { break };
                Order::Save(path)
            }
            b'X' => Order::Cancel,
            _ => break,
        };
        if orders.send(order).is_err() {
            return;
        }
    }
    let _ = orders.send(Order::Quit);
}

fn read_path(input: &mut impl Read) -> Option<PathBuf> {
    let mut length = [0u8; 4];
    input.read_exact(&mut length).ok()?;
    let length = u32::from_le_bytes(length) as usize;
    if length == 0 || length > LONGEST_PATH {
        return None;
    }
    let mut bytes = vec![0; length];
    input.read_exact(&mut bytes).ok()?;
    let path = PathBuf::from(OsString::from_vec(bytes));
    path.is_absolute().then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    fn run(input: &[u8]) -> (Vec<Order>, Option<Vec<u8>>) {
        let latest = Latest::default();
        let (send, got) = channel();
        read(input, 4, latest.clone(), send);
        let picture = latest.lock().unwrap().as_ref().map(|p| p.to_vec());
        (got.iter().collect(), picture)
    }

    #[test]
    fn pictures_and_orders_are_read_and_the_end_is_a_quit() {
        let (orders, picture) = run(b"Fabcd\x46efghGS\x06\0\0\0/a.mp4");
        assert_eq!(orders, [Order::Go, Order::Save("/a.mp4".into()), Order::Quit]);
        assert_eq!(picture.as_deref(), Some(&b"efgh"[..]), "the newest picture");
        assert_eq!(run(b"X").0, [Order::Cancel, Order::Quit]);
        assert_eq!(run(b"").0, [Order::Quit]);
    }

    #[test]
    fn what_is_not_understood_ends_the_input() {
        assert_eq!(run(b"?G").0, [Order::Quit]);
        assert_eq!(run(b"Fab").0, [Order::Quit], "half a picture");
        assert_eq!(run(b"S\xff\xff\xff\xffG").0, [Order::Quit], "a name of four billion bytes");
        assert_eq!(run(b"S\x01\0\0\0aG").0, [Order::Quit], "not a whole path");
    }
}
