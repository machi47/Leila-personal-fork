# Free-roam stutter: pipelines made on the frame's path (2026-12-09)

Source: the user's own play session through the Play shortcut (bundle r6-m10, log 20261209-115222, 418 s logged).
Settings of that bundle: 2560x1440 internal, FSR upscale to 3840x2160, FSR frame generation on, RT off. Our runtime's
own log lines only; no game data.

## What the hitches are

| measure | value |
|---|---:|
| seconds with a frame >= 300 ms | 51 |
| ... of them with a new pipeline first bound in that second | **46** |
| seconds with a frame >= 100 ms | 95 |
| ... of them with a new pipeline first bound in that second | **83** |
| pipelines first bound during the session | 4,306 |
| host pipelines made (graphics variants included) | 5,627 |
| compute pipelines made in game | 26 |
| compute: first bind to pipeline made, median / max | 511 ms / 3,077 ms |
| compute: our translation of the shader | 13-24 ms |

So the hitches are pipelines compiled by the driver while the frame waits: our translation takes ~20 ms, the
driver's compile of the DXIL the rest (200-500 ms for a 12-15 KB compute shader). Compute pipelines always block
(a dispatch cannot be skipped safely); graphics pipelines mostly do not (draws are dropped until made: "draws dropped
for pipelines not made yet"), but some variants block too (one mesh/pixel variant: 394 ms). The five big hitches with no
new pipeline are at 18:52:27, 18:53:50, 18:57:42-43, 18:58:39 (1.2-3.1 s), not yet explained.

Medians between hitches: 30-44 ms frames (the 1440p+FSR bundle), p95 60-80 ms.

## Why the shortcut never warmed up

`PLAY.ps1` sets `LEILA_FIRST_START_PRELOAD=0` and a named cache (`LEILA_CACHE_DIR_PICKED=1`); `play.rs`
`preload_needed` / warm-up mark are then off, and the bundle's cache already lists pipelines, so no start ever runs
the preload. `leila preload` (translate + build known pipelines so the driver's own cache holds them) exists and would
have built most of these ahead. The bench caches list a similar 50-53 MB of pipelines.

## Card memory in the same session

The card's own memory 16.25 GB in use of an 18.7 GB budget; the texture queue's room 16.15 GB against its line of
14.97 GB (80 %), 3,764 "admitted just over the room line" notes: textures are being admitted over the line all session.

## Native code through the driver's pipeline cache: closed

`scripts/r6-closure/psoprobe` builds a compute PSO and reads `GetCachedBlob` on the RX 7900 XT (Adrenalin, Windows
26300): the blob is 954 bytes, entropy 1.3 bits/byte, no ELF and none of the shader's literals; it is a reference into
the driver's own shader cache, not the code. Flipping its last byte is refused (E_INVALIDARG, a checksum); a middle
byte is ignored. Getting gfx11 code (e.g. `V_MUL_DX9_ZERO_F32`) to the card this way would mean editing the driver's
machine-wide cache: not done.

## Next

1. Run `leila preload` for the bundle's cache (existing feature), so the driver's cache holds the pipelines already
   seen; merge the bench caches' pipeline lists first.
2. Make pipelines off the frame's path in production: build every known pipeline in background threads from boot
   (loading screens are idle time), and for compute pipelines not yet made, keep them out of the critical path where
   the dispatch's results are provably unused this frame; otherwise block (correctness first).
3. Count stalls by cause per second in the frame-times line (pipeline, texture room, readback), so a session log
   names its hitches directly.

## Correction: the 3-second hitch was pipelines too

18:53:46-50 (3.1 s): screen passes (full-screen mesh/pixel pipelines, R8G8B8A8_SRGB targets) are waited for rather
than dropped ("a pass over the screen was waited for", 859 ms and 782 ms in consecutive frames, built one after
another). They began compiling at first bind, so the title creates them just before use. Practically every hitch is
a pipeline build; `leila preload --all` for the bundle (88,631 known pipelines, ~73,700 to build) covers the known ones.

r6m 776c86c: compute pipelines start building at the title's creation (`LEILA_COMPUTE_EARLY=0` restores first use);
the first-bind line says `ready` (was it made already). Build r6-m20-early-prod.

## The cost of ours that remains at native 4K (measured, not estimated)

n072 (r6-m19 fold, native 3840x2160, uninstrumented): the card has nothing of ours queued 3.3 ms a frame, 3.2 ms of it
while the submitting thread works ("idle behind us"). The submitting thread's preparation is 14.5 ms a frame (write
watch 3.3, list steps 6.3 with 10,188 refreshes of which 9,362 copy nothing, card copies 1.8, submission lock 1.3,
after sending 1.9). The relay thread lands 6.7 ms a frame: 277 pieces, 2,053 pages of 4 KiB fetched (8 MB), 1,025
with a changed byte (4 MB).

n048 timeline (instrumented, so inflated) charges card idle to the submitting thread's state: landing 6.2 (+1.2 waiting
on the landing pool), GetWriteWatch 3.0, card copies 2.5, refreshes ahead of writes 0.9, submitting thread idle 4.6 ms
a frame. Landing (copying what the card wrote back into the title's CPU memory, at every submission, whether the title
reads it or not) is the largest piece.

Size, honestly: removing all of the idle behind us is ~3.3 ms a frame (45 -> ~42 ms, ~22 -> ~24 FPS). No measured cost
of ours at native is larger; the rest of the frame is the title's own passes on the card (94 % busy).

Next action (plan84, ready): native ABBA of r6-m20 control against `LEILA_LAND_LEAVE` covering every title address
(nothing lands; `D:/Dev/leila-bench/land-leave-all.txt`): the ceiling of landing on demand (M10 Part B) and whether
the title reads what was not landed. Run after the bundle preload finishes (no CPU contention).
