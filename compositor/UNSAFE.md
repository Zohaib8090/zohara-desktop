# Unsafe Code List (Compositor Workspace)

No `unsafe` is allowed in `compositor/` outside modules explicitly listed here with a reason.

| Crate / Module | Reason |
|---|---|
| `lock-sys` (`zohara-lock-sys`) | The lock screen's two calls into C: asking PAM whether a password is right (with the answering function PAM calls back) and the local time. Written here so that no new library had to be downloaded. **Waits for the owner's review.** |
| `shm-write` (`zohara-shm-write`) | Writes a captured screen picture into the asking program's shared memory. Smithay only offers a raw pointer for this. One block, every size checked against the pool length first. **Waits for the owner's review.** |
