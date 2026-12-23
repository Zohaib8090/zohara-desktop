# Frames between the two graphics cards: measurements

Goal: frames from NVIDIA on the Intel-driven panel within one 165 Hz frame (6.06 ms).
How: `compositor/gpu-tests.sh`, off-screen, 1920x1200, 1000 frames per path after 30 warm-up frames, five rounds,
mains power, Plasma running as usual. Every frame redraws the whole picture (a very simple one) and is waited for.
Each cell is the range over the five rounds, in milliseconds.

## Step 0 (3 December)

| Path | median | p95 | p99 | over 6.06 ms |
|---|---|---|---|---|
| Intel alone | 0.47-1.08 | 0.96-2.27 | 0.99-8.09 | 0-1.8% |
| NVIDIA alone | 0.21-0.29 | 0.21-0.64 | 0.23-0.92 | 0% |
| Smithay: NVIDIA draws, Intel shows | 8.73-9.61 | 9.05-20.25 | 9.34-27.29 | 100% |
| Smithay: Intel draws, NVIDIA shows | 13.15-19.73 | 13.45-41.20 | 15.36-41.55 | 100% |
| By hand: NVIDIA to Intel through memory | 4.10-4.43 | 4.39-6.72 | 4.87-10.05 | 0.1-6.3% |
| By hand: Intel to NVIDIA through a Linear buffer | 8.10-8.51 | 8.43-10.60 | 15.28-16.62 | 100% |
| NVIDIA hands over one finished frame again and again (not drawing) | 10.17-16.51 | 45.39-82.97 | 90.78-158.46 | 100% |

The last row replaces the 5.5-6.2 ms median reported earlier from 300 frames: over 1000 frames the numbers are far
worse, and the card was in a low power state (P8 or P5) right after that test in all five rounds. The state was read
after the test, not during it.

### Copy path Smithay really takes (calls counted on a steady frame, all five rounds)
- NVIDIA to Intel: dmabuf import fails ("Falling back to cpu-copy"), then **every frame**: read back, wait, upload as a
  new texture, draw.
- Intel to NVIDIA: a shared **Linear** dmabuf; no read back or upload.

### Stages (median)
| NVIDIA to Intel, by hand | ms | Intel to NVIDIA, by hand | ms |
|---|---|---|---|
| draw on NVIDIA | 0.44-0.55 | draw on Intel into the Linear buffer | 5.60-5.75 |
| ask for the pixels | 0.04-0.05 | import on NVIDIA | 0.02-0.08 |
| wait for the pixels | 1.53-1.56 | copy to the screen buffer on NVIDIA | 2.49-2.68 |
| upload to Intel | 0.72-0.96 | | |
| put on the screen buffer | 1.29-1.36 | | |

Inside Smithay: NVIDIA to Intel spends 4.99-5.86 in `finish` (the copy) and 3.35-3.50 waiting for Intel. Intel to
NVIDIA spends 0.51-1.33 in `finish` and 13.02-19.33 waiting.

Smithay takes about twice the time of the same steps by hand. Why is not proven. A guess to test in step 2: our test
frame reports overlapping changed areas, and Smithay draws each of them on the second card.

### Not measured
Overlapping frames, partly changed frames, real programs or games, heavier drawing, battery, a real screen, power use.

## Step 1: overlapping the copy with the next frame (6 December)

By hand, NVIDIA to Intel through memory. "One at a time" finishes each frame before the next starts; "overlapped"
draws frame k on NVIDIA while frame k-1 is read back, uploaded and drawn on Intel (a second thread notes when each
frame ends). 1000 frames, three rounds, ranges of the medians. "Load" is synthetic NVIDIA drawing (see-through
full-screen passes) that stands in for a game; the picture itself stays exact.

| NVIDIA load per frame | Mode | Frames a second | Time between frames | Frames over 6.06 ms | Delay (start to finished) |
|---|---|---|---|---|---|
| none | one at a time | 260-264 | 3.8 ms | 0% | 3.8 ms |
| none | overlapped | 340-344 | 2.9 ms | 0% | 6.8 ms |
| about 3 ms | one at a time | 152-155 | 6.4-6.6 ms | 100% | 6.5-6.6 ms |
| about 3 ms | overlapped | 174-181 | 5.5-5.7 ms | 0.1-1.6% | 12.2-12.6 ms |
| about 5 ms | one at a time | 113-116 | 8.6-8.8 ms | 100% | 8.7-8.9 ms |
| about 5 ms | overlapped | 127-130 | 7.7-7.8 ms | 99.9% | 16.5-16.8 ms |

Overlap raises the frame rate but roughly doubles the delay. It does not reach the ideal of the slowest single stage:
the time between frames is close to the NVIDIA load plus the read back (about 1.5 ms) plus a little, which suggests the
read back waits behind the drawing on the same card (an inference from the stage times, not measured separately).
Dropping a needless `clear` of the screen buffer on Intel took about 0.4 ms off a frame (4.2 to 3.8 ms).

## Step 2: copying only the changed area (6 December)

A centred rectangle of the given share of the screen changes after the first frame; no load. Medians, milliseconds.

| Changed share | By hand, one at a time | By hand, overlapped | Smithay NVIDIA to Intel | Smithay Intel to NVIDIA |
|---|---|---|---|---|
| 100% | 3.8 | 2.9 | 4.2 | not run |
| 25% | 1.4 | 1.0-1.2 | 1.3 | 2.9 |
| 5% | 0.55 | 0.45 | 0.46-0.50 | 0.73 |
| 1% | 0.4 | 0.3 | 0.29 | not run |

No run went over 6.06 ms. Smithay does copy only what the frame reports as changed, so a desktop where little changes
is easy on this path. A full-screen game changes everything and gains nothing.

The same Smithay path took 8.7-9.6 ms in step 0 for a whole-screen picture. There the frame reported six overlapping
changed rectangles (one clear and five solids); here it reports one. Both numbers are on the same cards, so the shape
of the reported damage seems to cost a second drawing pass on Intel (not proven). The compositor should hand Smithay
merged, non-overlapping damage; whether its damage tracker does is not checked.

## Where this leaves the 165 Hz goal (NVIDIA to the Intel panel)
- Desktop-like use (a small share changes): fine, with or without overlap.
- Full-screen game with up to about 3 ms of NVIDIA time per frame: only with overlap, at the cost of about one extra
  frame of delay; with 5 ms it does not fit.
- What is left is the 1.5 ms read back. Next (step 3): share without going through memory, or use the NVIDIA copy
  engine.

Not measured: frame pacing, real games, battery, a real screen, the Intel to NVIDIA direction with overlap.

## Step 3: sharing without going through memory (6 December)

Tried with OpenGL (what Smithay uses), one card at a time, pictures checked pixel by pixel:

| Try | Result |
|---|---|
| NVIDIA draws into a buffer Intel made (all 6 layouts Intel offers) | **0 of 6**: Linear imports but cannot be drawn into (framebuffer error); the tiled layouts cannot be imported at all |
| Intel imports a buffer NVIDIA made (13 layouts, step 0) | 0 of 13 |
| NVIDIA reads the pixels back, the processor writes them into a Linear buffer Intel made (`gbm` mapping, no `unsafe`) | works, exact picture; 4.5 ms (draw 0.44, ask 0.04, wait 1.6, write 2.4), slower than the 3.8 ms of uploading and drawing on Intel, but Intel does no work and could show the buffer as it is |

So with OpenGL there is no way for NVIDIA's pictures to reach Intel without the processor's memory. Two ways forward
that need the owner's decision:
1. **Vulkan** (NVIDIA's copy engine, a transfer queue copying into the imported Linear Intel buffer): needs a Vulkan
   crate such as `ash` (a new dependency, a download) and is unverified that NVIDIA allows it.
2. **A raw OpenGL copy** into the imported Linear texture (`glCopyImageSubData`): needs a few lines of `unsafe`
   (the compositor forbids it; a new reviewed `unsafe` crate like `shm-write`), also unverified on NVIDIA.
The mapped write could also run on its own thread so that it overlaps the other stages; not tried.

### Step 3, OpenGL copy tried (7 December, owner approved a test-only `unsafe` probe)
`glCopyImageSubData` (crate `compositor/gl-probe`, one unsafe call, a dev-dependency only): NVIDIA draws a picture,
then copies it into a buffer Intel made, both imported on NVIDIA as textures. **Refused every time:** with the 2D
targets error `0x502` (invalid operation), with the external targets `0x500` (invalid enum); the tiled Intel layouts
could not even be imported. The Linear Intel buffer is imported by NVIDIA as a sampler-only "external" texture, which
this call cannot write to. (Not proven that no 2D binding of that image is possible, but there is no sign of one.)
So **OpenGL cannot avoid the processor's memory for NVIDIA to Intel.** Left: Vulkan. No Vulkan crate is in the offline
cache (only `libloading`), so it means either downloading `ash` (the owner's yes) or hand-writing the Vulkan bindings;
it is also unverified that NVIDIA lets Vulkan write into an imported Linear buffer. Not started.

## Step 9: does this laptop have a MUX switch? (nothing changed)
**Answer from the owner (6 December): no MUX.** So the internal panel is always scanned out by Intel, and an NVIDIA
"only" session can only mean "NVIDIA draws, Intel shows": every frame is copied. Offer Intel only and hybrid as the
normal modes; NVIDIA draws the apps chosen for it. The text below was written before the answer.
The laptop is an Acer Nitro Lite NL16-71G (BIOS V1.19). Whether it has a MUX is not known from here. To find out:
- Look in the BIOS (F2 at start) for an entry such as "Graphics mode", "MUX", "Discrete GPU only" or "Advanced
  Optimus". Acer's own app for this exists only on Windows. If the BIOS has none, the panel is almost certainly wired
  to Intel only.
- Or plug a monitor into the laptop's HDMI port and run the command below. It only reads. The connector that shows
  "connected" says which card the port belongs to (`card1` is Intel, `card0` is NVIDIA).
```
grep . /sys/class/drm/card*-HDMI*/status
```
Today `card0-HDMI-A-2` (NVIDIA) and `card1-HDMI-A-1` (Intel) both exist; only one can be the real port.

## Step 7: frame pacing (6 December)

Frames start every 6.06 ms (165 Hz) instead of back to back; "in flight" is how many frames are being worked on at
once (1 = one at a time, 2 = overlapped, 3 = a spare buffer). Delay counts from the moment a frame was due to start,
so a pipeline that cannot keep up shows a delay that keeps growing (the huge numbers below). Three rounds, 1000 frames.

| NVIDIA load | In flight | Keeps up with 165 Hz? | Delay median |
|---|---|---|---|
| none | 1 | yes, 0-5% of frames later than a period | **3.8-3.9 ms** |
| none | 2 | yes | 9.8 ms |
| none | 3 | yes | 15.9 ms |
| about 3 ms | 1 | **no** (154-162 frames a second, delay grows to 70-230 ms) | n/a |
| about 3 ms | 2 | **yes** (165) | 12.5 ms |
| about 3 ms | 3 | yes (165) | 18.5-18.8 ms |
| about 5 ms | 1 / 2 / 3 | **no** (115-119 / 130-136 / 133-138 frames a second) | grows without bound |

- Use the simplest mode that keeps up: one frame at a time when NVIDIA's drawing plus the copy fits in a frame
  (3.8 ms delay), two in flight only when it does not (12.5 ms). A spare third buffer only adds a frame of delay
  (18.5 ms) and gains no frame rate (138 against 135 at 5 ms).
- In this single-threaded pipeline the second half of frame k waits for the start of frame k+1, which is why two in
  flight cost a whole frame of delay even with no load (9.8 against 3.8 ms). A separate thread for the copy could
  finish frames earlier; not tried.
- Variable refresh would let a late frame be shown late instead of being missed, but KDE reports this panel as
  **VRR incapable**, so a late frame costs a whole 6.06 ms on this laptop.
- One of three rounds had stalls of up to about 60 ms in more than 1% of the one-at-a-time frames with no load.
  The cause was not looked into; a card that idles between paced frames and slows down is one guess.

Not measured: real games, vsync (nothing here waits for a real vblank), battery.
