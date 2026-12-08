# External work vs our runtime (R6): exact deltas, applicability, results

Status 2026-12-08. "Our runtime" = this fork's R6 line (local `leila-r6m`, branch `r6-m1`); "Leila" = upstream only.
Rule: port exact deltas with their follow-up fixes and rejection reasons; never blanket-merge; validate offline
(RGA gfx1100 registers/scratch over every metered compute pipeline) → replay A/B on a recorded gameplay frame
(per-command GPU time + `--compare`) → one gameplay qualification.

## larpcity/larp #247 — `LARP_JOIN_EDGES` + `LARP_LOOP_EXIT` (ported from cool_fox 1e316adbe / 6becc5fc2)

| larp mechanism | our tree before | delta applied | correctness constraints carried over |
|---|---|---|---|
| `Module::skip_empty_edges` (drop phi-less, body-less edge blocks before `single_latches`) | absent; 22–33 % of all DXIL blocks in the top-3 shaders were empty edge blocks (460 / 2,069 in ActivateRays) | ported verbatim as `LEILA_JOIN_EDGES` (default on, in `KEYED`), with larp's unit test `empty_edge_blocks_are_left_out` | not when the predecessor already reaches the target (two-valued phi); never the entry; skipped blocks unreachable → not written (our `write` walks from entry: verified) |
| `folded_latch` + `count_ahead`: latch's iteration limit folded into the dominating loop-exit branch, no `return` inside loops | **already present as `find_exit_caps` (more general: walks the idom chain for a branch dominating all jump latches) but enabled only for mesh programs**; compute/pixel loops kept the in-loop `abort_block` return (5 such returns in ActivateRays) | `LEILA_LOOP_EXIT` (default on, keyed): `find_exit_caps` for every stage | larp hardening "no fold when the other side is a back edge" applied to **all** stages incl. mesh: our Branch lowering tests `back()` before `exit_caps`, so an exit side that is an outer loop's back edge would have skipped the inner limit entirely (latent hang). larp's `live_edges` hardening has no counterpart: our tree has no path-condition inference (analysis.rs computes divergence regions only). Behaviour change accepted as in larp: a lane stopped by the limit continues after the loop instead of returning/discarding. |

Offline result (30 metered compute pipelines = 9.04 ms/frame of t102, RGA gfx1100, translations by `emit_one` with the
bench environment; `data/census_external_*.csv`):

| | time-weighted VGPRs | time-weighted waves/SIMD | translated/console instructions |
|---|---:|---:|---:|
| console original | 75 | — | 1.00 |
| before | 130 | 11.8 | 2.24 |
| + JOIN_EDGES | 121 | — | 2.22 |
| + JOIN_EDGES + LOOP_EXIT | **108** | **12.9** | **2.15** |

Per pipeline (before → after): Gather_Classified_2/18 235→144 VGPRs (6→10 waves); Gather_Classified_19/3 256+640 B
scratch → 163, no scratch (6→9); RadianceSpatialFilter 144→72 (10→16); GenerateShadowMasks 237→192 (6→8);
ShadowTileBalanceRTCost 133→120; ApplyCombinedDeferred 96→45; ActivateRays scratch 2,496→1,216 B, scratch loads
9,206→4,784, but still 256 VGPRs. Small regressions under JOIN_EDGES alone (UpdateParticles 71→84, MainBlur 57→72),
both still 16 waves.

## larpcity/larp #1001 — `LARP_UNIFORM_LOADS` (closed unmerged; cool_fox measured 198→192 VGPRs on one shader)
Our tree already carries an equivalent opt-in (`LEILA_UNIFORM_LOADS`, analysis.rs `lane_uniform`). Offline on the 30
metered pipelines on top of #247's port: **zero register change**. Closed.

## lobomfz/VIctory-xmem #537 — SGPR spills from descriptor loads, bounds checks, record address construction
Different translator lineage (VIctory `Lower::at` per-dword bound select to `0xFFFFFFF0`); our tree has no such
per-dword select. The shared root cause applies: descriptors kept live from their creation to distant uses spill into
VGPR lanes. Measured in ActivateRays after #247 port (DXIL liveness, `scripts/r6-closure/dxil_gvn.py`): median 221
live dwords, 15 resource handles = 120 dwords at the peak; 14 of 130 handles span 4,800–11,900 instructions with 2–28
uses. Falsified on the way: driver-style GVN merges 0 pure values (our emitter already value-numbers), and disabling
our module REUSE/LICM passes makes ActivateRays worse (scratch 1,216→3,008/2,432 B). Open: rematerialising handles at
use only helps where uses do not dominate one another (the driver's GVN re-merges invariant descriptor loads).

## ReTerryDavis/ReVIctory (claims 60+ FPS 1080p, RX 9070 XT)
Different lineage. Gains in Dec 6–8 commits mix equivalent-work changes (enhanced barriers, 64 KiB dirty tracking,
synced ExecuteIndirect, DXIL `waveReadLaneFirst` elimination / `nonUniformIndex` clearing) with non-equivalent ones
(hand-written replacement shaders per hash, NVIDIA strand-hair draws skipped by default, TAA bypass during boot,
"Performance mode"). Our hot shaders carry 0 `nonUniformIndex` heap handles, so the uniformity half of 0a66c9578 has
nothing to act on. A controlled comparison must pin replacement shaders/strand-hair/performance mode to console-
equivalent settings, FG off, same scene/resolution/RT, separate install; not yet run.

## Replay qualification of the #247 port (2026-12-08, recorded gameplay frame f111, r6-m3-diag)
Method: frame recorded with r6-m2 baseline build (`LEILA_RECORD_*` budgets raised; capture bounds 16 MiB→1 GiB frame,
128 MiB→8 GiB decoder raised in replay code). All 996 title shaders retranslated twice by the same exe
(A: `LEILA_JOIN_EDGES=0 LEILA_LOOP_EXIT=0`, B: defaults; `--view-limit 2097151 --raw-views 2097152`); **993/996 A
shaders byte-identical to the r6-m2 cache the game ran**. Replay `--shaders A|B --awake --timing detailed`, A/B/A/B/A/B.
- Control: texture copies 1.49 vs 1.49 ms; A GPU busy 29.6 ms/frame (game hardware counters: ~30.7 ms) → faithful scale.
- Presented picture bit-identical A vs B in every loop (blake3 f632418c).
- **302 shader pipelines excluding two runaway ones: A 10.96 ms, B 11.09 ms (+1.1 %) → GPU-time neutral.** Compute
  only +0.06 ms. ActivateRays 0.214→0.176 ms, Gather_Classified_2/18 and ShadowTileBalance unchanged within noise;
  8bb272e7 consistently +0.09 ms slower.
- Runaway: CS_GatherRaymarchedLocalLightsClassified0/16 (9c15f00b…, 6697dff1…) run 4.6 / 57.6 ms in A (loop to the
  4096 limit on capture-missing data; 0.2–0.7 ms in the game) and ~0.01–0.05 ms in B. Not a gain claim: the behaviour at
  the limit differs by design (return vs continue) and these passes run on incomplete inputs. Needs an in-game check.
- Replay infrastructure limits found: restore mode needs 24.8 GB VRAM (aliased placed resources recreated separately;
  budget 18.5 GB) → copy times inflate 10–30×, totals invalid; `--compare` with `--shaders-b` exhausts memory (device
  removed); `--no-restore` lets indirect/append state drift between loops.
Conclusion: register/occupancy reduction (VGPR 130→108, waves 11.8→12.9) does **not** convert into GPU time on this
frame. Consistent with c98 (−15 % ALU: no gain): the hot passes are not occupancy-limited. Next evidence needed:
hardware counters per dispatch (RGP on the replay process) — memory/cache-bound vs latency-bound.
