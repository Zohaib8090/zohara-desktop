//! One recording, or one replay, from the trials to the finished file.

use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError, channel, sync_channel},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use rustix::process::{Pid, Signal, kill_process, setpriority_process};

use crate::{
    args::Args,
    disk,
    feed::{self, Latest, Order},
    ffmpeg::{self, Codec, Output, Plan},
    replay, say,
};

/// How long ffmpeg may take to close its file before it is told to stop, and then before it is ended.
const CLOSING: Duration = Duration::from_secs(30);
const STOPPING: Duration = Duration::from_secs(5);
/// How often the free space is looked at.
const LOOK: Duration = Duration::from_secs(1);
/// Room kept free beyond the file's own size when it is rewritten.
const SPARE: u64 = 64 * disk::MIB;
/// How nice the encoder is: the desktop comes first.
const NICE_SOFTWARE: i32 = 10;
const NICE_CARD: i32 = 5;
/// How far what ffmpeg has written is behind the screen, at most as a rule: a replay is put together this long after it
/// was asked for, so that the moment it was asked is in it.
const BEHIND: Duration = Duration::from_secs(2);
/// The end of what ffmpeg says that is kept for the reason of a failure.
const HEARD: usize = 2000;

/// What the trials found: how to encode, and which sounds can be opened.
struct Ready {
    plan: Plan,
    sound: Vec<(&'static str, &'static str)>,
}

fn prepare(args: &Args) -> Ready {
    let mut sound = Vec::new();
    for (wanted, source, what, missing) in [
        (args.sound, ffmpeg::COMPUTER, "Computer sound", "The computer's sound could not be recorded."),
        (args.mic, ffmpeg::MICROPHONE, "Microphone", "No microphone could be opened: recording without it."),
    ] {
        if !wanted {
            continue;
        }
        if (source != ffmpeg::MICROPHONE || ffmpeg::has_microphone()) && ffmpeg::sound_there(source) {
            sound.push((source, what));
        } else {
            say(&["note", missing]);
        }
    }
    let plan = ffmpeg::choose(args.width, args.height, args.fps, args.hardware);
    let sounds = sound.iter().map(|s| s.1).collect::<Vec<_>>().join(",");
    eprintln!("zohara-record: {} at {}x{}, {} a second, sounds: {sounds:?}", plan.codec.name(), plan.width, plan.height, plan.fps);
    say(&["ready", plan.codec.name(), &sounds]);
    Ready { plan, sound }
}

/// The empty file the compositor made goes again when nothing was recorded into it.
fn remove_if_empty(path: Option<&Path>) {
    if let Some(path) = path.filter(|p| fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() == 0)) {
        let _ = fs::remove_file(path);
    }
}

pub fn run(args: Args, input: impl Read + Send + 'static) -> bool {
    let latest = Latest::default();
    let (send, orders) = channel();
    {
        let (latest, frame_bytes) = (latest.clone(), args.frame_bytes());
        thread::spawn(move || feed::read(input, frame_bytes, latest, send));
    }
    let ready = prepare(&args);
    // nothing is recorded before the count on the screen is over
    loop {
        match orders.recv() {
            Ok(Order::Go) => break,
            Ok(Order::Save(_)) => say(&["replay-failed", "Nothing has been recorded yet."]),
            Ok(Order::Quit | Order::Cancel) | Err(_) => {
                remove_if_empty(args.out.as_deref());
                return true;
            }
        }
    }
    if let Some(out) = &args.out
        && disk::low(disk::free(out), args.min_free)
    {
        remove_if_empty(Some(out));
        say(&["failed", "There is not enough free space to record."]);
        return false;
    }
    if let Some((_, folder)) = &args.replay {
        let made = fs::DirBuilder::new().recursive(true).mode(0o700).create(folder);
        if let Err(e) = made {
            say(&["failed", &format!("No folder for the replay: {e}")]);
            return false;
        }
        replay::clear(folder);
    }
    let ok = record(&args, &ready, &latest, &orders);
    if let Some((_, folder)) = &args.replay {
        replay::clear(folder);
        let _ = fs::remove_dir(folder);
    }
    ok
}

/// The running ffmpeg, the thread that writes pictures into it, and what it says.
struct Encoder {
    child: Child,
    pictures: Option<SyncSender<Arc<Vec<u8>>>>,
    writer: JoinHandle<()>,
    said: Arc<Mutex<Vec<u8>>>,
}

impl Encoder {
    fn start(args: &Args, ready: &Ready) -> Result<Self, String> {
        let plan = &ready.plan;
        let output = match (&args.out, &args.replay) {
            (_, Some((seconds, folder))) => Output::Pieces { folder, keep: replay::kept(*seconds) },
            (Some(out), None) => Output::File(out),
            (None, None) => return Err("nowhere to record to".into()),
        };
        let threads = ffmpeg::encoder_threads(ffmpeg::threads());
        let line = ffmpeg::record_args(plan, (args.width, args.height), plan.fps, &ready.sound, output, threads);
        let mut child = Command::new(ffmpeg::FFMPEG)
            .args(line)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("ffmpeg could not be started: {e}"))?;
        let nice = if plan.codec == Codec::Software { NICE_SOFTWARE } else { NICE_CARD };
        if let Err(e) = setpriority_process(Some(Pid::from_child(&child)), nice) {
            eprintln!("zohara-record: the encoder keeps the usual priority: {e}");
        }
        let said = Arc::new(Mutex::new(Vec::new()));
        if let Some(mut errors) = child.stderr.take() {
            let said = said.clone();
            thread::spawn(move || {
                let mut buffer = [0u8; 512];
                while let Ok(n) = errors.read(&mut buffer) {
                    if n == 0 {
                        break;
                    }
                    let _ = std::io::stderr().write_all(&buffer[..n]);
                    if let Ok(mut said) = said.lock() {
                        said.extend_from_slice(&buffer[..n]);
                        let over = said.len().saturating_sub(HEARD);
                        said.drain(..over);
                    }
                }
            });
        }
        let mut pipe = child.stdin.take().ok_or("no way to give ffmpeg the pictures")?;
        // one picture waits while one is written: what does not fit is dropped, and nothing piles up
        let (pictures, waiting) = sync_channel::<Arc<Vec<u8>>>(1);
        let writer = thread::spawn(move || {
            for picture in waiting {
                if pipe.write_all(&picture).is_err() {
                    break;
                }
            }
        });
        Ok(Self { child, pictures: Some(pictures), writer, said })
    }

    /// False when ffmpeg takes no more.
    fn give(&self, picture: Arc<Vec<u8>>) -> bool {
        matches!(self.pictures.as_ref().map(|p| p.try_send(picture)), Some(Ok(()) | Err(TrySendError::Full(_))))
    }

    fn ended(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    fn wait(&mut self, limit: Duration) -> Option<bool> {
        let until = Instant::now() + limit;
        while Instant::now() < until {
            if let Ok(Some(status)) = self.child.try_wait() {
                return Some(status.success());
            }
            thread::sleep(Duration::from_millis(20));
        }
        None
    }

    /// Closes the input, so that ffmpeg closes its file. True when it ended well.
    fn finish(mut self) -> (bool, String) {
        self.pictures = None;
        let ok = self.wait(CLOSING).unwrap_or_else(|| {
            eprintln!("zohara-record: ffmpeg does not end; it is told to stop");
            let _ = kill_process(Pid::from_child(&self.child), Signal::INT);
            self.wait(STOPPING).unwrap_or_else(|| {
                let _ = self.child.kill().and_then(|()| self.child.wait().map(drop));
                false
            })
        });
        let _ = self.writer.join();
        let said = self.said.lock().map(|s| String::from_utf8_lossy(&s).into_owned()).unwrap_or_default();
        (ok, last_line(&said))
    }
}

/// The last thing said that is something.
fn last_line(said: &str) -> String {
    said.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or("ffmpeg stopped").to_owned()
}

fn record(args: &Args, ready: &Ready, latest: &Latest, orders: &Receiver<Order>) -> bool {
    let mut encoder = match Encoder::start(args, ready) {
        Ok(encoder) => encoder,
        Err(why) => {
            remove_if_empty(args.out.as_deref());
            say(&["failed", &why]);
            return false;
        }
    };
    say(&["started", ready.plan.codec.name()]);
    let step = Duration::from_secs(1) / ready.plan.fps;
    let began = Instant::now();
    let (mut next, mut looked) = (began, began);
    let mut saver = Saver::default();
    let mut full = false;
    loop {
        match orders.recv_timeout(next.saturating_duration_since(Instant::now())) {
            Ok(Order::Save(out)) => saver.save(args, out),
            Ok(Order::Go) => {}
            Ok(Order::Quit | Order::Cancel) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        let now = Instant::now();
        if now < next {
            continue;
        }
        next += step;
        // behind by more than a picture: the ones missed are not sent late
        if next + step < now {
            next = now + step;
        }
        let picture = latest.lock().ok().and_then(|l| l.clone());
        if picture.is_some_and(|p| !encoder.give(p)) || encoder.ended() {
            break;
        }
        if now.duration_since(looked) >= LOOK {
            looked = now;
            let place = args.out.as_deref().or(args.replay.as_ref().map(|r| r.1.as_path()));
            // the replay's folder is memory: only as much as its pieces need
            let least = if args.replay.is_some() { 64 } else { args.min_free };
            if place.is_some_and(|p| disk::low(disk::free(p), least)) {
                full = true;
                break;
            }
        }
    }
    let seconds = began.elapsed().as_secs();
    // a replay that is saved now takes the pieces before ffmpeg is closed
    saver.finish();
    let (ok, why) = encoder.finish();
    if full {
        say(&["low-disk"]);
    }
    match &args.out {
        Some(out) => {
            let why = (!ok && !full).then_some(why);
            finish_file(args, out, seconds, why)
        }
        None => {
            if !ok && !full {
                say(&["failed", &why]);
            }
            ok
        }
    }
}

/// Saves the replay on a thread of its own: the pictures go on meanwhile. One save at a time, in the order asked, so
/// that the answers come in that order too.
#[derive(Default)]
struct Saver(Option<Saving>);

/// Where the saves are asked, each with the moment it was asked, and the thread that makes them.
type Saving = (Sender<(PathBuf, Instant)>, JoinHandle<()>);

impl Saver {
    fn save(&mut self, args: &Args, out: PathBuf) {
        let (asked, _) = self.0.get_or_insert_with(|| {
            let (asked, waiting) = channel::<(PathBuf, Instant)>();
            let (replay, thumb, min_free) = (args.replay.clone(), args.thumb.clone(), args.min_free);
            let thread = thread::spawn(move || {
                for (out, at) in waiting {
                    thread::sleep((at + BEHIND).saturating_duration_since(Instant::now()));
                    if let Some((seconds, folder)) = &replay {
                        save_one(*seconds, folder, &out, thumb.as_deref(), min_free);
                    }
                }
            });
            (asked, thread)
        });
        let _ = asked.send((out, Instant::now()));
    }

    /// Waits for what is being saved.
    fn finish(self) {
        if let Some((asked, thread)) = self.0 {
            drop(asked);
            let _ = thread.join();
        }
    }
}

fn save_one(seconds: u32, folder: &Path, out: &Path, thumb: Option<&Path>, min_free: u64) {
    let saved = if disk::low(disk::free(out), min_free) {
        Err("There is not enough free space to save the replay.".to_owned())
    } else {
        replay::save(folder, seconds, out)
    };
    match saved {
        Ok(()) => {
            if let Some(thumb) = thumb {
                ffmpeg::run(&ffmpeg::thumb_args(out, thumb), Duration::from_secs(20));
            }
            say(&["replay-saved", &seconds.to_string()]);
        }
        Err(why) => {
            remove_if_empty(Some(out));
            say(&["replay-failed", &why]);
        }
    }
}

/// Where the ordinary MP4 is written before it takes the fragmented one's place: hidden, in the same folder.
fn part_of(out: &Path) -> PathBuf {
    let mut name = std::ffi::OsString::from(".");
    name.push(out.file_name().unwrap_or_default());
    name.push(".part");
    out.with_file_name(name)
}

/// The file as it was recorded is looked at (its first picture), rewritten if there is room, and told about.
fn finish_file(args: &Args, out: &Path, seconds: u64, why: Option<String>) -> bool {
    let size = fs::metadata(out).map_or(0, |m| m.len());
    let thumb = args.thumb.clone().unwrap_or_else(|| part_of(out).with_extension("png"));
    let shows = size > 0 && ffmpeg::run(&ffmpeg::thumb_args(out, &thumb), Duration::from_secs(20)) && fs::metadata(&thumb).is_ok_and(|m| m.len() > 0);
    if args.thumb.is_none() {
        let _ = fs::remove_file(&thumb);
    }
    if !shows {
        // no picture can be read from it: it is no recording
        let _ = fs::remove_file(out);
        say(&["failed", &why.unwrap_or_else(|| "Nothing was recorded.".into())]);
        return false;
    }
    if !disk::low(disk::free(out), (size + SPARE) / disk::MIB) {
        let part = part_of(out);
        let rewritten = ffmpeg::run(&ffmpeg::remux_args(out, &part), Duration::from_secs(600));
        if !(rewritten && fs::rename(&part, out).is_ok()) {
            eprintln!("zohara-record: the recording stays as it was written");
            let _ = fs::remove_file(&part);
        }
    }
    if let Some(why) = why {
        say(&["note", &format!("The recording stopped early: {why}")]);
    }
    say(&["saved", &seconds.to_string()]);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reason_is_the_last_thing_said() {
        assert_eq!(last_line("a\nNo space left on device\n\n"), "No space left on device");
        assert_eq!(last_line(""), "ffmpeg stopped");
    }

    #[test]
    fn the_rewritten_file_is_hidden_beside_the_recording() {
        assert_eq!(part_of(Path::new("/v/a b.mp4")), PathBuf::from("/v/.a b.mp4.part"));
    }

    #[test]
    fn only_an_empty_file_is_taken_away() {
        let dir = std::env::temp_dir().join(format!("zohara-empty-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (empty, full) = (dir.join("a"), dir.join("b"));
        fs::write(&empty, "").unwrap();
        fs::write(&full, "x").unwrap();
        remove_if_empty(Some(&empty));
        remove_if_empty(Some(&full));
        assert!(!empty.exists() && full.exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
