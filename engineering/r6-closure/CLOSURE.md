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

## 0b. GPU ledger of one recorded gameplay frame (f111, replay, 2026-12-08)

Non-overlapping per-command GPU time (`data/gpu_ledger_f111.txt`, `data/copy_census_f111.txt`; replay `--awake
--no-restore --timing detailed`, baseline shaders byte-identical to the game's cache for 993/996):

| Work | ms/frame | Notes |
|---|---:|---|
| compute dispatches (direct + indirect) | 17.1 | includes 4.6 ms replay-only runaway (9c15…, game ~0.3) → ~12.6 real |
| draws (direct, indirect, mesh) | 2.8 | |
| copies | 4.8 | 1,527 commands; census below |
| barriers | 2.4 | mostly drain of preceding work; c100 "dropping every barrier: no gain" did not engage (narrow path only, off by default; corrected 2026-12-09) |
| our own passes (argument clamps 0.46, card compare 0.29) | 0.75 | |
| clears | 0.6 | |
| gaps between commands | 1.2 | |
| **busy** | **29.4–29.6** (**~25.3** without the runaway) | game: title lists `card_lists_ms` ~25 ms; 3D engine busy 30.7 ms |

Open reconciliation: game engine-busy 30.7 ms vs title-list GPU time ~25 ms (= replay). Candidate: GPU work of our
runtime outside the title's lists (uploads, refreshes, presentation). Decides whether shader work must become ~1.5×
or ~3.5× faster for 60 FPS; measure next.

Copy census by origin (every copy attributed to a resource; replay change in `leila-r6m` play.rs):
- **format alias R32_UINT → rows buffer → R9G9B9E5: 2.54 ms, 462 commands, 52 textures (53 % of copy time)** — the
  title writes memory as R32_UINT and reads the same bytes as R9G9B9E5_SHAREDEXP; we kept a texture per format and
  copied through a rows buffer (texture.rs `Through`). Fixed by one castable host texture (O4).
- title's own buffer copies 0.64; buffer uploads PC→card 0.65 (console: unified memory, no copy → GPU-upload heap
  candidate); committed-texture copies 0.54 (incl. one 3840×2160 0.17); twins 0.12; ours (indirect budgets) 0.08;
  unattributed 0.63.

### O4 — one physical texture per guest memory, views of other formats over it (format-alias copies)
- Mechanism existed behind `LEILA_ALIAS_SHARE` (off; held back on Windows < 26100 for #226 device removal). Gate kept:
  relaxed format casting (OPTIONS12) + build ≥ 26100; fallback = copy path. Now default on where capable (`=0` off).
- Correctness: `cast_probe` on RX 7900 XT: R32_UINT↔R9G9B9E5 castable in all 6 variants (typeless/typed, legacy and
  enhanced barriers): Load bit-exact 256/256, filtered within 1 % 240/240. Console semantics are the shared bytes;
  sharing reads live memory where copies read a snapshot taken at first use/state change.
- Driver reports R9G9B9E5 RENDER_TARGET + TYPED_UAV load/store (support1 0x2e8d3f0, support2 0x102c0): the blanket
  `castable_to(.., R9G9B9E5, unordered)` refusal is obsolete on this card; no gameplay case reaches it (0 copy aliases
  left with sharing on).
- Screening (single pair, 100 s): every copy alias gone (59 sites → 0), no device removal; 29.3 → 30.75 FPS by present
  count; title-list GPU time −1.3 ms. 200 s A/B/A/B qualification: see below.

## 0c. Hardware counters per command (AMD GPA, replay of f111, 2026-12-08)

Tool: AMD GPU Performance API 4.4.1.3 inside our replay (`LEILA_REPLAY_COUNTERS`, r6m 19fe1f9 + slice runner
`scripts/r6-closure/counters_only.ps1`, merge `counters_merge.py`, table `replay_counters.py`). Works on the RX 7900 XT
with the retail driver, no developer mode (probe: a 64 MiB copy reads FetchSize = WriteSize = 67,108,864 B,
724 GB/s). Limit: GPA keeps every pass's lists alive → full-frame multi-pass sessions remove the device; collected per
list slice (0–200, 200–300, 300+) × one counter per process. Per-command times are serialised by sampling.
Data: `data/gpu_counters_f111.txt`.

Findings (shader work excluding the replay-only runaway 9c15):
- **Not DRAM-bound.** Whole-frame shader traffic 1.84 GB (≈2.3 ms of the card's 800 GB/s). By time: compute/latency
  (<25 % of peak, low stall) 55 %, commands under 20 µs 31 %, DRAM 25–60 % 6 %, memory-latency stalled 6 %, DRAM ≥60 % 1.7 %.
  Memory-traffic amplification is not the limiter on this frame.
- **Under-filled dispatches: 41 % of compute time** runs with fewer waves than one GPU fill (23 % below one wave per
  CU). Extreme: 8bb272e7 (1024-thread LDS/barrier kernel, 628 instr, 19 VGPRs) = **1 workgroup per dispatch**, 4/frame,
  ~1.3 ms on one WGP of 42. Well-filled passes run CS-busy ~90 % with **texture-unit busy 77–91 %** (GenerateMaterialMasks,
  ApplyCombinedDeferred, Disocclusion, BloomDownsample) → texture/vector-memory-instruction bound, not DRAM.
- **Barrier serialisation bound:** replay without any barrier 23.3 ms vs 25.0 ms (runaway skipped) → ≤1.7 ms, picture identical.
- **Runtime-added GPU work 1.62 ms** (timestamps, not serialised): ambient estimate (`LEILA_AMBIENT=0.80`, hardware RT
  off in the bench config) 0.71; argument clamps 0.46; card compare 0.29; plus uploads/copies listed below. With the
  format-alias copies (2.54, now removed) our runtime originated ~4.2 of 25 ms.
  *Correction (2026-12-08):* the FSR 4 ML upscaler (fp8 model, 12 passes, 2.64 ms) was first counted here as
  runtime-added. It is the title's own shipping upscaler (the title creates the FSR 4 context; the HLE maps it to the PC
  provider), so it is title work. Its shipping build takes 1280×720 or 1920×1080 in → 1920×1080 out; the bench's
  `--res 4k` makes it 2560×1440 → 3840×2160 (see 0d).

Opportunity budget (replay f111, 25.0 ms, non-overlapping):
| Item | ms | Status |
|---|---:|---|
| format-alias copies | 2.54 | removed (O4), in-game +1.35 FPS |
| FSR 4 at the bench's 1440p→4K vs the shipping 1080p→1080p | (title work) | owner decision: output resolution defines "equivalent work"; bench keeps 4K |
| under-filled dispatches overlapped with independent work | ≤1.7 (barrier-free bound) | needs dependency-precise scheduling / second queue |
| texture-unit-bound passes: fewer/wider vector-memory instructions (typed→raw, uniform→scalar, merged loads) | unknown | next: VMEM instruction census translated vs console |
| our clamps + compares | 0.75 | architectural (GPU-resident ownership) |
| buffer uploads PC→card | 0.65 | GPU-upload heap / direct placement |

## 0d. In-game critical path (2026-12-08, r6m 19fe1f9 = m5, 4K out / 1440p FSR 4, NOFG)

Runs p120 (LEILA_PROFILE=90,150,5 sampled profile of the 28 busiest threads) and p121 (LEILA_QUEUE_GAPS=1), same route.
Tools: `scripts/r6-closure/profile_split.py`, `profile_incl.py`, `profile_callees.py`, `profile_callers.py` (llvm-symbolizer + leila.pdb),
`chain_stats.py` (per-frame `frame chain` lines), `disasm_at.py` / `sysaddr.py` (title image and system return addresses).

- **Title main thread** (CPU 75 % of a core): 98.5 % title code; 76 % of its samples are one spin/sleep loop
  (title +0x4fb0bd0: MONITORX/MWAITX on a 64-bit counter `[rdi]` vs target `rsi`, then SleepEx). The counter is our
  `fence::Fence.value` (`gpu_address()` hands the title its CPU address). The title waits for the card, not for its own work.
- **Pacing:** the title starts frame N+1 a median 1.3 ms after the card completes frame N's first flight. Our landing adds
  ≤1–3 ms (fences told 0.9 ms median after completion), so landing is not the delay.
- **Our submit thread is the slowest CPU stage:** prep 13.5–21 ms per frame (write-watch asking 3.8, list steps 6–7 with ~9,000 refresh checks of
  which ~8,300 copy nothing, card-copy lists 2–4, sending 1.2–2.5, submission lock 1.0–1.4, heap records ≤2.6) + 6–12 ms
  blocked at a head (Recording/Value across queues). Card-empty time by cause (gaps): our submit thread working ~60 %,
  heads not ready ("mixed") ~30 %, title not submitting 0 %.
- **Card busy is the wall:** title lists 25–31 ms per frame in-game (card meter), our separate lists ~0.5 ms; card idle
  5.4 ms/frame (14 %). Zero idle would give ~+16 %; 60 FPS needs the title lists ≤16.7 ms.
- `LEILA_CARD_METER` (on by default) holds one global mutex across every ExecuteCommandLists/Reset/Signal on all threads
  (~3.4 % of submit-thread samples contended) and timestamps ~220 lists a frame.
- **Not causes:** hardware-RT emulation (13 BVH shaders, 0.17 ms total with RT off), DRAM bandwidth (§0c), landing latency.
- **FSR 4 is the title's own work:** the title ships FSR 4 (fp8 model) and creates it itself; the HLE maps it to the PC
  provider. Its shipping build accepts only 1280×720 or 1920×1080 in → 1920×1080 out (fidelityfx.rs). The bench (`--res 4k`)
  makes the title ask for 2560×1440 → 3840×2160. Equivalent work at the console's shipping sizes is an owner decision; the
  bench keeps 4K.
- Translation inflation per wave, real instructions (excluding RDNA3 `s_delay_alu`/`s_code_end`): ~1.5× (8bb272e7: 313 → 489),
  memory instructions identical. The classes are the ones already recorded in R6-STATE shader_translation_findings.

**GPU clock in gameplay (p122, ADL sampler `scripts/r6-closure/gpuclock.py` + `clock_join.py`, 20 ms samples):** the card is
not clock-starved. In steady play it holds 2.59–2.69 GHz at 87–92 % gfx activity. Clock follows idle: 1.9 GHz at 68 %
activity in the 20 s after gameplay starts, when card idle is 20–23 ms per frame and submit-thread prep 26–31 ms per frame
(streaming-heavy start). Replay-vs-game card-time differences are not clocks.
Note: `-ExitAfterWorldS 150` runs end ~40 s after the last cutscene skip (cutscenes until ~106 s after world); use ≥240 s
for gameplay windows.

GPU work in the f111 frame that is not the title's own shading (replay ms): our ambient estimate 0.71, argument clamps 0.47
(295 dispatches), card compare 0.29 (771 dispatches) plus their barriers, PC→card uploads 0.65, committed/twin copies 0.66,
unattributed copies 0.6 → ~3.4 ms. Title work ≈ 19 ms at 1440p → ~52 FPS ceiling on this card without faster translation.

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
| Translated barriers / cache flushes | c100 "dropping all" did not engage (corrected 2026-12-09); precise access scopes: neutral | c100, m105 vs m107 |
| Streaming decode on CPU | resident decoded stream exact (199,562 verified hits, 0 mismatch), removes 15.4 GB read+decode / 200 s: FPS neutral | m105 vs m106 |

## 2. Execution order
1. Record gameplay frame(s) with the r6-m2 diagnostics build; replay baseline: per-command GPU time (exact GPU
   cost table, replaces meter-inflated data), `--one-submit` / `--no-barriers` bounds (O2).
2. O1-F offline: RGA register/scratch deltas for (a)/(b) across all metered compute + pixel/mesh shaders.
3. Implement the winning transformation in `leila-shader` lowering; replay `--shaders-b` per-dispatch timing and
   `--compare`; then one 200 s qualification pair.
4. O3 falsification on the 2-frame recording.
