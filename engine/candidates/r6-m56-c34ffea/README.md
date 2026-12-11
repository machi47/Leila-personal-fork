# r6-m56 (r6m c34ffea): cumulative candidate

These are the patches `070c33b..c34ffea` (105) from `D:/Dev/leila-r6m`, applied as commits on the same base as r6-m53 (`engine/candidates/r6-m53-c3a8aeb`). The first 100 patches are r6-m53's series.

Build: `r6-m56`, tree `3f009f6cfe8054e4e9b5c8df2c21525610e07b0b`, `leila.exe` sha256 `FAED242D58202440B69ADEFDB20150704F7218DD5D29988BACCD3EA9591D9934`. It is a production build (no diagnostics feature).

All measurements are at native 3840×2160 with DLAA, NOFG, `LEILA_RDNA_FLOAT=15` unless stated, and RT off: the 561 RT indirect dispatches are left out (`LEILA_LEAVE_OUT=731a39171b568298`), which is a quality limitation.

## Changes since r6-m53

| commit | change | evidence |
|---|---|---|
| 1f41b9b | replay: `LEILA_REPLAY_PREFILL=<word>` fills omitted CPU-visible buffers before an A/B walk | diagnostics only. Filling all of them (4808 buffers, 7.5 GB: constant buffers are omitted too) lost the card in the 7b2c3c1d differ, so it needs a resource or range filter |
| 20e5660 | movrel window mode 2 (default): the private array only at M0-relative moves inside a proven folded waterfall (each lane at its own index); select chains elsewhere. The prefill also applies to replay timing | **plan140 ABBA on r6-m55 (20e5660): mode 0 n187 22.18 / n190 22.02 FPS (card 39.43 / 39.50 ms); mode 2 n188 22.30 / n189 22.20 (card 39.07 / 39.21). Gain +0.15 FPS, card −0.33 ms; both B runs beat both A runs.** Meter in the warm runs: CS_ShadowTileBalanceRTCost 0.86–0.91 → 0.43–0.46 ms. The shadow-mask passes it feeds are unchanged and the screenshots are clean |
| 50cf3fa | test: the console's movrel waterfall words (7b2c3c1d), with per-lane write and read indices, are exact on the card under window modes 0, 1 and 2 | GPU tests, hardware and WARP |
| dfa690c | test: a movreld under a narrowed EXEC keeps the inactive lanes' registers | GPU tests |
| c34ffea | cube operations share the major axis's signed value and one sign test | bit-exact (1728 triples × 4 ops). RGA gfx1100: 5cf00dc3 VALU 8199 → 8013, 0a5ecfee 7300 → 7048. The expected gain (~0.05 ms) is below what an ABBA can resolve |

## Rejected along the way (not in the series)

- **All windows (mode 1):** −0.58 FPS (plan138). AMD's compiler spills the array copies to scratch where several uniform-index windows coexist: 4edee813 goes from 0 to 690 scratch ops, 542cf11d from 0 to 107.
- **Uniform-index movrel as a scalar branch tree:** guarded by `waveActiveAllEqual`, with a select-chain fallback. It is exact, but AMD's compiler if-converts the per-register phis: 4edee813 VALU 1454 → 4730.

## plan141 (same exe)

| run | setting | FPS | card lists ms |
|---|---|---:|---:|
| n191 | `LEILA_RDNA_FLOAT=15` (default) | 22.06 | 39.02 |
| n192 | `LEILA_RDNA_FLOAT=47` (uniform branches) | no world frames | — |
| n193 | `LEILA_RDNA_FLOAT=47` | no world frames | — |
| n194 | `LEILA_RDNA_FLOAT=15` | 22.14 | 39.30 |

Uniform branches (bit 32) crash AMD's shader compiler while the world loads ("the graphics driver stopped making pipelines after its compiler crashed"), so they are rejected as built. The default arm matches r6-m55 window mode 2 (22.30 / 22.20 FPS). Screenshots of the warm run (`runs/m56-u15-warm/shots`) are clean.
