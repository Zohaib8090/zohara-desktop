//! Test-only Unix socket control interface, compiled out unless `feature = "test-ctl"` is enabled.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::Path;

use smithay::reexports::calloop::{
    Interest, LoopHandle, LoopSignal, Mode, PostAction, generic::Generic,
};

/// Start listening on `ctl_path` (must be inside `XDG_RUNTIME_DIR`) for test commands.
pub fn attach<D: 'static>(
    ctl_path: &Path,
    loop_handle: &LoopHandle<'_, D>,
    loop_signal: LoopSignal,
) -> Result<(), String> {
    let _ = std::fs::remove_file(ctl_path);
    let listener = UnixListener::bind(ctl_path)
        .map_err(|e| format!("bind test-ctl {}: {e}", ctl_path.display()))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("set_nonblocking: {e}"))?;

    loop_handle
        .insert_source(
            Generic::new(listener, Interest::READ, Mode::Level),
            move |_, listener, _| {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut reader = BufReader::new(
                        stream
                            .try_clone()
                            .unwrap_or_else(|_| panic!("clone stream")),
                    );
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_ok() {
                        match line.trim() {
                            "quit" => {
                                let _ = stream.write_all(b"ok\n");
                                let _ = stream.flush();
                                loop_signal.stop();
                            }
                            other => {
                                let _ = writeln!(stream, "err: unknown command {other}");
                                let _ = stream.flush();
                            }
                        }
                    }
                }
                Ok(PostAction::Continue)
            },
        )
        .map_err(|e| format!("insert test-ctl source: {e}"))?;

    Ok(())
}
