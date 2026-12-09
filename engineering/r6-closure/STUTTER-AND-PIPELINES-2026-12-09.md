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
