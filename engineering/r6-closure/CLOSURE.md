# R6 frame-time closure: where the missing 20.6 ms can come from

Status 2026-12-08 11:00 MST. Owner methodology (binding): establish recoverable time per opportunity with short
captures, component tests and isolated GPU workloads; 200 s gameplay only for candidate qualification.
Datasets: [`data/`](data/). Tools: [`scripts/r6-closure/`](../../scripts/r6-closure/). Candidate source: local
`leila-r6m` branch `r6-m1` at `e5b62d0` (r6-m2), exported under `engine/candidates/` at qualification.

## 0. Frame budget (measured, r6-m2/m1d, NOFG, 4K output / 1440p internal, equivalent work)

| Quantity | Value | Source |
|---|---:|---|
| Title frame interval, mean | 36.6 ms (27.3 FPS) | `data/runs_2026_12_08.json` (c101, m105–m108, u109) |
| Target | 16.67 ms | spec |
| Gap | **~20 ms** | |
| GPU 3D engine busy (hardware engine counters, 1 s samples, 186 s) | mean 83.9 %, p50 85.5 %, p90 90.9 % | `data/gpu_engine_util_u109.txt` |
| → GPU executing | ~30.7 ms/frame | 36.6 × 0.84 |
| → GPU engine idle | ~5.9 ms/frame | |
| Copy engine busy | 4.0 % | same |
| Title command-list GPU time (Leila card meter, unserialized) | 29.8 ms/frame (`card_lists_ms`) | c101 |
| Title lists/frame; draws+dispatches/frame | ~222; ~5,400 | per_title_frame |

Interpretation: GPU-bound. Even a perfect feed (0 idle) bounds at ~30.7 ms (32.6 FPS). **≥14 ms must come out of
GPU execution itself**, through cheaper equivalent shader code, less memory traffic, or less (redundant) work.

## 1. Opportunities

### O1 — Shader register inflation in the DXIL→gfx1100 backend (primary)
- **Measured cost:** GPU execution 30.7 ms/frame. Top-29 compute census (13.1 ms metered): translated VGPRs 2–5×
  console (e.g. ScreenProbes_ActivateRays 49→256 + 2.5 KB/lane scratch, 10,267 scratch instructions;
  GenerateShadowMasks 87→239; Gather_Classified_2 141→233). 45 % of metered compute time runs with fewer waves in
  flight than the console despite RDNA3's 1.5× register file (`data/occupancy_census_guardlive.txt`).
- **Critical path:** GPU is the frame limiter (84 % engine busy); compute units saturated while busy (dropping every
  barrier: no gain). Removing 15 % of executed ALU (legacy-mul ceiling): no gain → **latency/memory bound**;
  occupancy and spill traffic are first-order there.
- **Root-cause evidence:** DXIL-level liveness model (`scripts/r6-closure/dxil_liveness.py`,
  `data/dxil_liveness_top3.json`): VGPR-resident peak in Leila's DXIL is only 1.15–1.3× the console's VGPR count
  (57 vs 49; 113 vs 87; 183 vs 141). **The 2–5× arises in the AMD backend**, not in Leila's IR liveness. In the
  compiled ActivateRays: SGPRs exhausted (104/106) from the first instructions, uniform values immediately spilled
  into VGPR lanes (`v_writelane`), ~150 VGPRs live from entry to exit, uniform raw-buffer loads issued as vector
  loads then `v_readfirstlane`'d, thread id spilled to scratch at instruction 55. Translation shape that feeds this:
  126 `createHandleFromHeap` (descriptor = 4–8 SGPRs each), 463 `waveReadLaneFirst`, 364 typed `bufferLoad` in one
  shader; console original is 74,594 instructions with 1,989 `v_readfirstlane` (unrolled).
- **Theoretical recoverable:** unknown until O1-F; if hot compute/pixel shaders returned to console-equivalent
  occupancy and lost their spill traffic, literature and the 7900 XT/Series X ratio (≥2× ALU, 1.4× bandwidth)
  suggest the 30.7 ms could approach the console's own GPU time scaled by hardware (~33 ms console frame at 30 FPS
  target → ~15–18 ms here). **Bound to be measured, not assumed.**
- **Proposed implementation:** translator emits DXIL that keeps the backend inside the console's register budget:
  (a) descriptor rematerialization — create heap handles adjacent to use instead of hoisted (descriptors are cheap
  to reload from the heap, expensive to keep live); (b) uniform loads as `s_buffer_load`-eligible raw loads
  (constant-offset, root/raw views) instead of typed loads + readfirstlane; (c) scheduling barriers / live-range
  splitting for long-lived uniform values in unrolled bodies; (d) wave64 vs wave32 selection per console shader.
- **Fastest falsification:** O1-F, offline + replay, no game boot: retranslate the top shaders with (a)/(b),
  compile with RGA → VGPR/SGPR/scratch deltas (seconds); then `leila replay <recorded frame> --shaders-b <new>
  --timing detailed --compare` → per-dispatch GPU ms and output equality on a real frame.
- **Correctness:** identical results to current translation (replay `--compare` image + written-resource diff);
  NaN/zero/rounding semantics unchanged; descriptor rematerialization must use the same heap index (uniform).
- **Interactions:** reduces spill traffic → also helps memory-bound pixel shaders; independent of O2/O3.

### O2 — GPU feed gaps (owner lanes Cuts A/B/C/E)
- **Measured cost:** 3D engine idle ~5.9 ms/frame (hardware counters); Leila queue-gap attribution (previous runs):
  empty-queue time dominated by `submit_work`.
- **Critical path:** yes while GPU-bound; **bound ≤ 5.9 ms** (≈ 30.7 ms floor alone).
- **Root cause hypotheses:** per-part `ExecuteCommandLists` cuts, global residency watermark waits, landing-gated
  admission (see `engineering/r6-causal-closure/IMPLEMENTATION.md` on `research/r6-boundary-causality`).
- **Fastest falsification:** replay the recorded frame with `--one-submit` and `--wait-lists` vs default: GPU-only
  frame time with ideal feed vs as-submitted, seconds per variant.
- **Correctness:** owner lanes' oracles; no reorder across real dependencies.
- **Interactions:** gains only materialize once O1 shortens GPU work below CPU feed time; do after O1 quantifies.

### O3 — Redundant work (same output, less work)
- **Measured cost:** unknown.
- **Fastest falsification (before any census build):** record 2 consecutive frames (`LEILA_RECORD_FRAMES=2`),
  replay each with written-resource capture, diff per pass; time-weight identical outputs with replay per-command
  timing. Only if ≥2 ms/frame is identical-output work does a production memoization design proceed.
- **Correctness:** exact output equivalence per pass; jittered/temporal passes excluded by construction.

### Closed by measurement (do not retry)
| Item | Result | Evidence |
|---|---|---|
| Legacy-multiply emulation (0.27 instr/console instr) | removing entirely: 27.38 vs 27.31 FPS | c98 vs c101 |
| Translated barriers / cache flushes | dropping all: 25.99 FPS; precise access scopes: neutral | c100, m105 vs m107 |
| Streaming decode on CPU | resident decoded stream exact (199,562 verified hits, 0 mismatch), removes 15.4 GB read+decode / 200 s: FPS neutral | m105 vs m106 |

## 2. Execution order
1. Record gameplay frame(s) with the r6-m2 diagnostics build; replay baseline: per-command GPU time (exact GPU
   cost table, replaces meter-inflated data), `--one-submit` / `--no-barriers` bounds (O2).
2. O1-F offline: RGA register/scratch deltas for (a)/(b) across all metered compute + pixel/mesh shaders.
3. Implement the winning transformation in `leila-shader` lowering; replay `--shaders-b` per-dispatch timing and
   `--compare`; then one 200 s qualification pair.
4. O3 falsification on the 2-frame recording.
