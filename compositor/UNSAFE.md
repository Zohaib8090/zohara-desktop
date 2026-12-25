# Unsafe Code List (Compositor Workspace)

No `unsafe` is allowed in `compositor/` outside modules explicitly listed here with a reason.

| Crate / Module | Reason |
|---|---|
| `lock-sys` (`zohara-lock-sys`) | The lock screen's two calls into C: asking PAM whether a password is right (with the answering function PAM calls back) and the local time. Written here so that no new library had to be downloaded. **Waits for the owner's review.** |
| `shm-write` (`zohara-shm-write`) | Writes a captured screen picture into the asking program's shared memory. Smithay only offers a raw pointer for this. One block, every size checked against the pool length first. **Waits for the owner's review.** |
| `gl-probe` (`zohara-gl-probe`) | **Test only** (a dev-dependency, not in the shipped program): one `glCopyImageSubData` call, to try whether NVIDIA can copy a picture into a Linear buffer Intel made without going through the processor (`docs/GPU-COPY.md`, step 3). Smithay gives the OpenGL function but marks it unsafe. Also the two calls that make a renderer drawing in software (`EGLDisplay::new`, `GlesRenderer::new`), for tests of what a shader draws. **Waits for the owner's review; to be shipped only after a decision.** |
