//! zohara-record: the small program between the compositor and ffmpeg for screen recording and instant replay.
//!
//! The compositor starts it (`session/record.rs`) and is the only one that gives it pictures: they come on standard
//! input, and this program has no other way of seeing the screen. It hands them to ffmpeg at a steady rate (the last one
//! again while nothing changes), so that a picture that is late is dropped and the desktop never waits for the encoder.
//! ffmpeg is a program of its own, started with its arguments one by one; no shell is involved.
//!
//! On standard input, one after another (`feed.rs`): `F` and a picture (width x height x 4 bytes, BGRA), `G` begin, `S`
//! and a file name (save the replay there), `Q` finish, `X` give up. The end of the input means `Q`: the file is closed
//! properly also when the compositor is gone. On standard output a line for each thing that happened, words with a tab
//! between them (`say`).
//!
//! The recording is written as a fragmented MP4, which plays also when it is cut off (a crash, a full disk, the power),
//! and at a proper end is rewritten as an ordinary MP4 with its index at the front.

mod args;
mod disk;
mod feed;
mod ffmpeg;
mod replay;
mod run;

fn main() {
    let args = match args::Args::parse(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(e) => {
            eprintln!("zohara-record: {e}");
            std::process::exit(2);
        }
    };
    let ok = run::run(args, std::io::stdin());
    std::process::exit(if ok { 0 } else { 1 });
}

/// Tells the compositor something: one line, words with a tab between them.
fn say(words: &[&str]) {
    use std::io::Write;
    let line = line_of(words);
    let mut out = std::io::stdout().lock();
    // nobody listens any more (the compositor is gone): the recording is finished all the same
    let _ = out.write_all(line.as_bytes()).and_then(|()| out.flush());
}

fn line_of(words: &[&str]) -> String {
    let clean = |w: &&str| w.chars().map(|c| if c.is_control() { ' ' } else { c }).take(300).collect::<String>();
    format!("{}\n", words.iter().map(clean).collect::<Vec<_>>().join("\t"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_line_has_one_end_and_tabs_only_between_words() {
        assert_eq!(super::line_of(&["failed", "a\nb\tc"]), "failed\ta b c\n");
        assert_eq!(super::line_of(&["low-disk"]), "low-disk\n");
    }
}
