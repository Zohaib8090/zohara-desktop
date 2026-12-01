# Unsafe Code List (Desktop Workspace)

No `unsafe` is allowed in the root workspace outside modules explicitly listed here with a reason.

| Crate / Module | Reason |
|---|---|
| `crates/shell-surface/src/blur_ffi.rs` (`apply_kwin_blur` in `lib.rs`) | Wraps live GDK `wl_display_raw()` and `wl_surface_raw()` pointers into `wayland-client` `Backend::from_foreign_display` / `ObjectId::from_ptr` to request `org_kde_kwin_blur`. |
| `crates/shell-surface/src/bin/zohara_surface_runner.rs` (`sigusr1_handler`, `main`) | Registers a C signal handler via `libc::signal`; the handler only sets an `AtomicBool`, which is async-signal-safe per POSIX. Called once at process start before any threads exist. |
