# r6-m9-46c89c2 (R6 development source, 2026-12-08 evening)

Complete patch series on top of 070c33b (worktree D:/Dev/leila-r6m), 33 patches; engine tree
7b41e812de0fed21fb99ad763f56396782280434. Supersedes r6-m5-5a9f267 (its 28 patches are the first 28 here).
Apply: `git am engine/candidates/r6-m9-46c89c2/*.patch` on the 070c33b base (see r6-m1-39a6612/README.md).

Added since r6-m5-5a9f267:
- 9c229b9 direct ExecuteIndirect behind one enhanced argument barrier (ReVIctory #289 counterpart). As built for every
  execution it lost: p130 28.45 vs p129 29.59 FPS (one barrier before each of ~830 single-record executions a frame
  that the clamp path serves from batches and windows clamped ahead).
- dd4190c direct execution only for executions of several records or with a count (each had its own clamp pass):
  awaiting qualification, `LEILA_INDIRECT_DIRECT=0` keeps every execution clamped (the measured configuration).
  `leila replay --one-list`: each submission's title lists recorded into one host list.
- 59d8345 native 3840x2160 scene: the title's UI pool sized for the native output (it stopped at its bump allocator's
  int3, +0x56a2afd, asking 0x1fe0000 with 0x1e40000 left).
- af7dbb9 every change of the render size the title hands its upscaler is logged (dynamic resolution check).
- 46c89c2 `LEILA_CARD_METER_PROGRAMS=<n>`: the pipeline meter lists n programs a report (40 by default).

Builds (leila-out): r6-m6-prod (9c229b9), r6-m7-prod (59d8345, D3E5171E…), r6-m8-diag (af7dbb9, 2C13B8F4…),
r6-m9-prod (46c89c2, 16CD64FA…). Production builds: build-engine.ps1; diagnostics: build-diag.ps1.

## Executable configurations

Historical bench (1440p scene, title's FidelityFX path in Quality, PC FSR 4.1.2 to 3840x2160):
`leila play <game exe> --res 4k --dlss off --fg-type fsr4 --fps 1000` + the launcher switches in each run's args.txt
(bench.ps1) + `LEILA_INDIRECT_DIRECT=0`; NOFG = no frame generation.

**Native 3840x2160 bench** (the objective's configuration): the above plus
`LEILA_DLSS_MODE=dlaa LEILA_NATIVE_1440P=1 LEILA_NATIVE_SIZE=3840x2160 LEILA_RT_HEAP_MB=8000 LEILA_SCENE_POOL_MB=1600`.
stdout: `display 3840x2160 SDR, scene 3840x2160 through the title's FidelityFX path (dlaa)`; the title's first upscale
dispatch: render [3840, 2160] output [3840, 2160]; no render-size change logged over a whole run (n003).
Not yet at the Series X feature set: the title's ray-tracing passes are left out (`LEILA_RT_HARDWARE=0`,
`LEILA_BVH_BUILDER=0`, ~586 indirect executions a frame), as in every bench so far.

## Measurements (production builds, NOFG, 240 s after world, 95 s gameplay window, frame generation off)

| Run | Configuration | Rendered FPS | Frame ms | Title's lists on the card ms | Card idle ms |
|---|---|---:|---:|---:|---:|
| p129 | r6-m6-prod, 1440p→4K, clamped indirect | 29.59 | 33.8 | 27.17 | 2.77 |
| p130 | r6-m6-prod, 1440p→4K, direct indirect (all) | 28.45 | 35.2 | 28.85 | 2.36 |
| p131 | as p129 + LEILA_CARD_TIMES: busy union 27.1–29.5, first-to-last 32.2–34.5 | 29.54 | 33.9 | 27.38 | 2.54 |
| **n002** | **r6-m7-prod, native 3840x2160** | **22.86** | **43.8** | **34.65** | **4.80** |

Replay of recorded frame f111 (1440p), r6-m7-diag: 583 lists 31.1 ms a loop; `--one-list` (80 lists) 29.4 ms; the same
picture (blake3 f632418c both).
