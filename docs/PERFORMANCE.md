# Zohara Shell Performance Baseline — S6

Measured with 2 virtual KWin outputs (1024×768 each), debug build.
Parts: island + dock + clock on primary bar; clock on top bar across all screens (3 bars total).

## Memory

| Metric | Value |
|--------|-------|
| VmRSS  | 237200 kB (231 MB) |

**Proposed limit (production release build):** ≤ 50 MB VmRSS with ≥2 bars loaded.

## Animation Frame Times

| Widget | Samples (burst) | Average frame interval |
|--------|-----------------|------------------------|
| Island | 20 | 16 ms |
| Dock   | 20 | 16 ms |

**Proposed limit:** ≤ 16 ms average frame interval (≥60 fps equivalent) during active animations.

## Idle Wakeups

| Metric | Value |
|--------|-------|
| Idle heartbeats (3 s) | 6 (~2 wakeups/s) |

**Proposed limit:** ≤ 60 wakeups/s at idle (actual: 1 Hz heartbeat per idle widget, 60 Hz burst only during active animations).

## Notes

- These measurements are from a debug build; release build will be significantly leaner.
- Memory baseline includes GTK4 + glib overhead.
- Island and dock run at 1 Hz when idle and burst to 60 Hz only when popups/animations trigger.
- Recommend owner re-runs S6 on a release build after C0 compositor is merged.
