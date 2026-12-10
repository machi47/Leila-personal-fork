# Cross-project consolidation, 2026-12-08: other runtimes measured on this PC, every named mechanism placed

Machine: RX 7900 XT (20 GB, RDNA3), Ryzen 7 7800X3D, 61 GB RAM, Windows 11 26300, monitor 3440x1440 at 144 Hz.
Workload for every runtime: the bench save (`D:\Dev\leila-bench\data\7952987A`, copied into each runtime's own data
folder), menus passed with A/Enter, then **no input**: the opening cutscenes play out, a load, then the player stands in
the world. (Our keys file never skipped the cutscenes: `"Space"` is not a key name it knows, in our tree and in Darner's,
so every one of our runs has played them; the cross-runtime scripts reproduce that.) Matched settings: 3840x2160 output,
2560x1440 rendered, no frame generation, no frame cap, ray tracing off, light estimate 0.8, Series X, the title's own
quality. Window: steady gameplay after the cutscene-to-world load.

Tools (`scripts/r6-closure/`): `xbench.ps1` (ReVIctory through its own `VICTORY_BENCH` script: gamepad state injected
inside the runtime, no focus, no input to other windows), `dbench.ps1` (Leila-lineage runtimes that kept upstream's
harness: `<PREFIX>_BENCH_CSV`, `_EXIT_AFTER_WORLD_S`, `_KEYS_FILE`; same `drive.py` and `analyze.py` as ours),
`xdrive.py` (SendInput + ADL activity driver for runtimes with neither; not used yet). PresentMon 2.6.1 was tried for a
runtime-neutral frame source: it records nothing here because the `Performance Log Users` membership is not in this
logon's token (it is effective after the next sign-in); every number below is the runtime's own frame accounting.

## 1. Runtimes on this PC

| Runtime (exact identity) | Matched gameplay FPS | Notes |
|---|---:|---|
| ReVIctory v0.9.0 `victory.exe` sha256 c02fc50a… (release digest matches) | **37.4** (5 s samples over 87 s of steady gameplay; its own measure 36.74 incl. the load's 1.1 s frame) | its defaults for an AMD card (`play.ps1`: -Fast -Stream -SoftPages -GpuOpt), PC FSR 4.1.2 2560x1440→3840x2160 in place of the title's FidelityFX; frame ~27 ms of which present 16–21 ms (card-bound), prep ~6 ms. **Device lost in 2 of 3 starts** (0x887A0006 hung, both while pipelines were still compiling, 4 s into the measured window and at 225 s); stable after `warm --used` |
| Darner v2026.12.08.01 `darner.exe` sha256 8af09ac2… (release digest matches) | (running) | |
| upstream Leila v2.0.0 `leila.exe` sha256 c79f9579… (release digest matches) | (queued) | |
| CNF/LARP v1.2.4-amd (FULL package) | (queued: first start builds shaders 30–60 min) | `LARP_INPUT_SCRIPT` for input; no per-frame CSV switch in the binary |
| **our runtime** r6-m5-diag (m123, diagnostics build, DRED crumbs) | 26.3 | card lists 28.7 ms/frame, card idle 5.5, title waits 10.3 ms in Present |
| **our runtime** r6-m6-prod (production, r6m 9c229b9 tree 94542cf8, exe F762CD8A…), indirect clamped (p129) | **29.59** | card: title's lists 27.2 ms a frame, idle 2.8, the title waits 18.2 ms in Present (card-bound) |
| our runtime r6-m6-prod, indirect direct (p130) | 28.45 | title's lists +1.7 ms: see §3 |

## 2. Mechanisms named in the assignment

Status vocabulary: present-active / present-disabled / missing-applicable / implemented-awaiting-qualification /
inapplicable / rejected-measured.

| Mechanism | Our counterpart | Status | Evidence / constraint |
|---|---|---|---|
| ReVIctory 13bf0e9 (#289) synced direct ExecuteIndirect | `draw.rs` `execute_indirect_inner` direct path + `indirect::sync_arguments` (r6m 9c229b9, narrowed in dd4190c) | as built for every execution: **rejected-measured** (p130 28.45 vs p129 29.59 FPS; ~830 single-record executions a frame each got a barrier the clamp path shares across a batch or a window). Narrowed to executions with several records or a count (each had its own clamp pass): implemented-awaiting-qualification | host signature = title record layout, so the clamp only bounded records; the barrier gives AMD's PFP sync that ReVIctory's water artifact lacked; mesh stays clamped. Our clamp path already amortizes what ReVIctory's direct path saves them: windows of up to 16→doubling records clamped ahead, batches of single records, one clamp and one wait for many executions; all clamps together 0.45 ms a frame (f111) |
| LARP 81f6c0ec4 (#1477) clamp shader without per-thread global atomics | `indirect.rs` SOURCE: one CAS per 64-record group already (group-level budget) | present-active (equivalent or lighter); superseded for DRAW/INDEXED/DISPATCH by direct execution | the remaining clamped kind is MESH |
| Card compare batching vs 771 compare dispatches (f111) | `host.rs` card compare: batches only the runs of **one** shadow (`runs.len() > 1`), its jobs table bound to that buffer's address | present-active, does not cover single-run shadows | the 771 dispatches are mostly one per dirty single-run shadow; cross-shadow batching needs bindless raw views (SM 6.6 descriptor-heap indexing). Whole cost 0.29 ms/frame GPU |
| LARP 9a1190075 (#1526) regions seqlock | LARP-only module (`regions.rs` absent here) | inapplicable as code; technique applies where our lookups contend | production profile pending (diagnostics builds distort CPU attribution) |
| LARP e81f3a05c (#1537) bufobj seqlock | LARP-only (`bufobj.rs` absent) | inapplicable as code | as above |
| LARP 0db921c3d (#1566) finals per-class bounds | LARP-only (`finals.rs` absent) | inapplicable as code | as above |
| LARP 73c684b9d (#1602) heapfeed copy coalescing | `heap_twin.rs` (GPU_UPLOAD twin synced by the ahead thread) | inapplicable as code; the producer-fed design differs | LARP's feed is fed by detours into the title's engine functions (`heap_events.rs`: material sets, transient page kicks, flips, draw packets). Our twin costs 0.15 ms/frame on the submit thread (2.8 ms write-watch + 3.6 ms ahead off it) |
| LARP 040205745 (#1161) copy fence right after submission uploads | our submission uploads and fence order | present-active (equivalent) | |
| ReVIctory 81d8ab1 `Memory::bring_up` / DirDirtyChunks | `memory.rs` `bring_up` | measured negligible here | 0.03–0.10 ms/frame in game, ray tracing off |
| LARP 78e65bc03 (#1765) object private data / SetName | `object.rs`: O(log N) range removal already, no NAMED map (no leak) | present-active (equivalent); lock-free empty check absent and immaterial | one uncontended mutex per boxed-object release |
| LARP 6308c71d9 (#1450) tiered residency priorities | `LEILA_RESIDENCY_PRIORITY` (targets, depth, written UAVs → HIGH) | present-disabled; inapplicable at measured headroom | m123 card use 17.4–17.6 GB of a 19.4 GB budget: nothing is evicted for priorities to order |
| LARP 3bf768cff (#1065) root constants changed-span | `draw.rs` graphics root constants skipped when unchanged (`root_args`) | partly present; span narrowing missing | CPU recording on worker threads, not the critical path |
| Darner `hostmem.rs` / `cardmem.rs` / `residency.rs` memory ledger | `cardledger.rs` (card memory by kind), `procmem.rs` (title-owned memory), `copystat` memory line | present-active | m123: 54.9 GB private, 42.5 GB in memory, 4.7 GB free; 12 GB of it was the decoded-stream resident cache, off since 5a9f267 |
| Resident decoded stream cache | `dstorage/resident.rs` | default 0 (5a9f267) | FPS-neutral in gameplay, pushed the PC into memory pressure |
| D3D12 auto-breadcrumbs (`LEILA_D3D12_DRED=crumbs`, set by the installed launcher and our bench) | `host.rs` `dred_kept` | present-active in the bench; to be off in the candidate | a breadcrumb write after every recorded operation |

## 3. Where our production frame goes (p129/p131, matched workload)

Production build (no diagnostics), clamped indirect, frame generation off: 29.59 FPS, 33.8 ms a frame. The title waits
18.2 ms a frame inside Present: the frame is the card's. With `LEILA_CARD_TIMES=1` (p131, 29.54 FPS, same frame):

| Card time a frame | ms |
|---|---:|
| union of every timed list (title's lists 26.4–28.9, preludes 0.1, sends 0.3–0.4, compares 0.1) | 27.1–29.5 |
| first timed list to last, per read | 32.2–34.5 |
| of the difference: queue empty (`card_idle_ms`) | 2.5 |
| of the difference: queue not empty, no list running = **boundaries between ~240 lists** | **2.5–3.0** |

So against ReVIctory's ~27 ms frame the card-side gap is not shader work: it is the 2.5–3 ms between lists plus 2.5 ms
of idle. The title's 223 lists a frame are translated 1:1 into host lists (each `leila-list-N` worker translates one
recording into its own back list, `list/thin.rs`); every boundary costs the card ~11 µs.

Being sized on the recorded gameplay frame f111: `leila replay --one-list` (r6m dd4190c) records each submission's
title lists into one host list, same commands, same barriers.

## 4. Replay: one host list per submission (f111)

`leila replay --one-list` on the recorded 1440p gameplay frame f111 (r6-m7-diag, `--awake --no-restore`, A B A B):
583 lists, 31.05–31.23 ms a loop; one list per submission (80), 29.21–29.75 ms; busy 28.64/29.61 → 27.82/27.86 ms; the
same picture both ways (blake3 f632418c). About 3.4 µs of the card's time per list boundary removed.

## 5. Native 3840x2160 (the objective's resolution)

Native scene was blocked by our own patch, not by the title: the UI pool was sized for 2560x1440 targets (r6m 59d8345).
With the render-target heap 8000 MB and the scene pool 1600 MB (as upstream's DLSS DLAA 4K path sets), the title runs
its whole frame at 3840x2160: first upscale dispatch render [3840, 2160] output [3840, 2160], no change of render size
over a run (af7dbb9 logs each change).

n002 (r6-m7-prod): **22.86 FPS**, 43.8 ms a frame; title's lists 34.65 ms on the card (27.17 at 1440p: +7.5 ms for
2.25× the pixels), card idle 4.80 ms, pipeline waits 3.62 ms (first run of the configuration).

Not the Series X feature set yet: ray tracing is left out in every bench (`LEILA_RT_HARDWARE=0`, `LEILA_BVH_BUILDER=0`);
the maximum-quality baseline has to include it.

Per-program card time (`LEILA_CARD_METER_PIPELINES=1`, n005 native vs p132 1440p, same scripted scene; the meter's
per-binding timestamps slow the frame ~20 %, most for programs with many bindings): the title's G-buffer draws barely
grow with pixels (×1.0–1.15), the screen-probe GI, tiled material lighting and shadow masks grow ×2–6. One draw,
`VS_TileGridDefaultPass` + `PS_CompositeIndirectDrawBlend` (pixel 456f02b52910aabc), costs 3.08 ms at native and 2.72 at
1440p: the frame's most expensive draw does not follow the screen's size. The full ledger by subsystem (every program,
with pixel-shader invocations) is in §6.

## 6. Native ledger by subsystem, and what translation costs

n006 (native, r6-m9-prod, every program metered, 99 % of card time named) against p133 (1440p→4K):

| Subsystem | native ms | 1440p ms | × |
|---|---:|---:|---:|
| G-buffer geometry | 11.53 | 9.54 | 1.21 |
| GI: screen probes / final gather | 8.37 | 4.59 | 1.82 |
| other (364 programs < 0.2 ms each) | 5.64 | 4.67 | 1.21 |
| lighting: tiled material resolve | 4.45 | 2.20 | 2.02 |
| shadows | 4.32 | 3.25 | 1.33 |
| decals / blend | 3.17 | 2.80 | 1.13 |
| post / composite | 1.71 | 1.20 | 1.43 |
| visibility / culling | 1.30 | 1.05 | 1.25 |
| water, volumetrics, temporal, particles, hair, UI | 3.57 | 2.67 | |

(The meter's per-binding timestamps slow the frame: 61.4 ms vs 43.8 unmetered; shares, not absolute times.) Pixel
shading in draw pipelines: 114 M invocations a frame native (13.8 native screens), 80 M at 1440p.

Translation audit (`scripts/r6-closure/translation_audit.py`, `translation-audit-n006.txt`): for the compute programs
holding 80 % of the metered time, the title's RDNA2 code against what AMD's compiler makes of our DXIL for gfx1100
(RGA, live driver). Time-weighted over 12.96 ms: **vector memory ×1.03, vector ALU ×2.09** (dual-issue counted as two),
no spills; the largest single cause is the DX9 multiply (`v_mul_legacy_f32`, 0·x = 0) DXIL cannot express: 128–941 a
shader, mul + min + compare + select where range analysis cannot prove both operands finite. The hot passes are not
ALU-limited (c98: −15 % ALU no gain; occupancy cut neutral, EXTERNAL.md): translation adds ALU the card hides; the
native frame's card time is the title's own memory and texture work. The levers are what runs (substituted passes,
fused intermediates, concurrency for 84 CUs, work that cannot reach the picture) and our ~9 ms around it (card idle
4.8 ms, pipeline waits 3.6 ms, coherence copies), not faster conversion of the same programs.

## 7. The title's compute queue (sizing a host compute queue)

n007 (r6-m10-prod, native, `LEILA_ASYNC_QUEUE=plan`, 21.85 FPS): per frame the title submits 6 times to its direct
queue and 9 times (12 lists) to its compute queue; all 9 could move to a host compute queue (6.2 after a texture's
state is moved on the direct queue first), with ~11 waits between the queues. n008 (r6-m11-prod ef991f8,
`LEILA_CARD_TIMES=1`, card time by the title queue a list was sent to, 21.68 FPS): **compute queue 2.1 ms a frame in 12
lists, direct queue 35.7 ms in 211 lists**. A host compute queue for the title's own compute queue could hide at most
~2 ms: rejected as a first implementation (VIctory-xmem's estimate was "0 to 17 ms, weeks, high risk"; the deciding
number is now measured). Same run: the card is busy 38.5 ms (union of timed lists) of a 46.1 ms frame, so it idles
~7.6 ms a frame, all of it in our scheduling (submit thread late ~3.1 ms at n002, list boundaries ~3 ms at p131).

## 8. Native frame on the card (RGP n015), queue gaps, mesh shaders (2026-12-09)

**RGP n015** (r6-m11-prod, native, card meter on, `rgp/n015.rgp` local): GPU idle 20.0 %; per frame 3,555
ResourceBarrier, 3,105 Dispatch, 3,041 DispatchMesh, 1,258 DrawInstanced, 375 DrawIndexedInstanced, 268 + 268 timestamp
resolve stalls/copies (the meter's per-span ResolveQueryData). Context rolls: 1,067 from 4,700 draws (4.4 draws per
context, none redundant). Barrier table (`rgp_barriers.py`, all 4,363 rows): 3,551 ours, median 0.83 µs, 90 longer
than 50 µs carry 18.65 ms of RGP "duration" (they span the tail of the preceding work), drain 2.25 ms; 754 L2, 922
colour and 924 depth cache flushes a frame. (c100's "dropping every barrier: neutral" did not engage: its ceiling sat
in the narrow-group path, which is off by default; see §10.)
Large idle gaps sit at frame start where our submit thread is late; small gaps ~2.3 ms a frame at ~49 submissions.

**Queue gaps** (n016, `LEILA_QUEUE_GAPS=1`): graphics queue empty 2.83 ms a frame, 2.50 ms of it while our submit
thread prepares the next submission (submit_work); correlates with copies (+0.51). Card meter A/B (n011–n014): the
meter costs ~1.2 %. Resolution scaling (n006 vs p133): card time ≈ 24.6 ms resolution-independent + ~14 ms
pixel-dependent at native.

**Mesh shaders (b50d3bf).** G-buffer geometry (11.5 ms native, ×1.21 vs 1440p) is drawn by translated mesh shaders.
The translation declared 128/128 outputs and pre-filled every primitive slot as degenerate; the console sends
`MSG_GS_ALLOC_REQ` with its exact counts. RGA (gfx1100, controlled HLSL variants e1–e7): a second store to the index
array, even an exclusive one, makes the AMD compiler stage every output in LDS and export at the end; dynamic counts
plus one store export straight from registers; the driver allocates from wave 0's `SetMeshOutputCounts` arguments
(the console's semantics). Implemented: counts from the console's M0, recomputed at the nearest block every lane of
the group runs once; the packed primitive carried by phis to the program's one end and stored once. Results: 485/485
dumped mesh shaders translate and pass dxv (one emitIndices site, dynamic counts); MS_VS_TransformD b7a81f5b96f4ca93
LDS 11,776 → 1,024 bytes, LDS operations 29 → 3; f111 replay picture bit-identical (f632418c, 45 of 996 shaders
differ); native A/B on one build (n019/n021 `LEILA_MESH_STATIC_COUNTS=1` 21.80/21.88 FPS, n020/n022 default
21.85/21.80; card lists 39.0–39.1 ms in all four): **neutral**. Kept on: exact and smaller; the G-buffer's time is not
in the mesh shaders' output path.

Two translation costs in the same shader that DXIL cannot remove (RGA): the AMD compiler keeps DXIL FMad unfused in
the mesh stage (89 FMad → 0 fused ops; the pixel shader of the same pipeline fuses 128; a compute `mad()` fuses), and
no DXIL form of the DX9 multiply reaches gfx11's `v_mul_dx9_zero_f32` (three candidate patterns: compare + select).
Both are ALU the card hides (c98: removing the DX9 emulation entirely was neutral).

## 9. Where the native frame waits (2026-12-09, r6-m12 b50d3bf)

**The card is the wall.** Present-gate depth A/B on one build (n023/n025 default, n024/n026 `LEILA_SUBMIT_FRAMES=2`):
the title's time inside Present falls 31.3 → 0.01 ms, FPS 21.77/21.75 vs 22.19/21.78 (neutral); the title then waits
on its own fence instead. Frame chain (n027, diagnostics, `LEILA_FRAME_CHAIN=1`, 1,301 frames in the window, medians):
interval 44.5 ms; the title submits its 20 submissions in a 7.7 ms burst and begins the next frame 0.7 ms after the
card completes the frame's first flight; our submitting thread is busy 32.3 ms in 30 jobs and stands 13.7 ms at a head
not free to go; the card's flights complete over 43.8 ms. Card meter per frame: 41.2 ms in the title's 224 lists, 0.4
ms in our 9 copy lists, 0.1 ms in our compare lists. (`copies_ms` in the bench CSV is CPU preparation time on the
submitting thread, not card time.)

Ruled out as sources of the card's idle: fills beside submissions (`LEILA_TEAM_FAST` off), the upload queue
(`LEILA_UPLOAD_QUEUE` unset), put-off fills (`LEILA_LATE_FILLS` off); `wait_sent` waits on the CPU only. Ruled out
for pixel shading: early depth is honoured by default (`play.rs` sets `LEILA_EARLY_DEPTH=1`; the console's
`DB_SHADER_CONTROL` bit 12 decides), sampled marks are off by default (no UAV atomics in pixel shaders of ours).

**Replay of f111 (1440p, unmetered, per command):** dispatches 11.2 ms in 2,296; indirect mesh draws 1.23 ms in 1,950
(0.6 µs each: the title's per-object `ExecuteIndirect` with one record is not the cost); all geometry ~2.8 ms. The
in-game meter had given G-buffer geometry 9.5 ms at 1440p: its per-binding attribution charges waits to the bound
program, so §6's "resolution-independent" split is not a card-side fact. Leaving out the frame's 2,908 UAV barriers
(1,372 barrier calls; 1,259 global, the rest on 690 resources; usually dispatch → UAV barrier → dispatch): 26.4 →
24.7 ms a loop (−1.7 ms, picture identical) — the upper bound of dependency-driven barrier removal at 1440p. The
replay itself holds 22.1 GB against an 18.5 GB budget (it makes each of ~56,000 resources apart, without the console's
aliasing), so its times include system-memory traffic; the native recording n111 cannot be replayed (device removed
creating descriptor heaps; 1,031 of 1,129 pipelines refused the retranslated shaders).

**Card memory (n028–n034).** At native the card holds 17.0–17.3 GB of a 19.0 GB budget (the title's render-target
heap is patched 2.2 → 8.0 GB so 4K targets fit); the process also holds 12.6–13.1 GB of system-memory GPU
allocations. Ledger: textures 4.4 GB (~40,000), title-memory windows 2.9–3.9 GB (4 MB grid + 2 MB reach; 13 % of
sized and 48 % of unsized window bytes inside any span asked for), render targets 2.1–2.6 GB, UAV textures 1.4 GB,
buffer copies 1.2 GB, 2.9 GB not in our ledger. Once over the target, new textures are made in system memory and
stay there (`LEILA_TEX_PARK=1`): ~20,000 textures (2.7 GB) per 600 frames in the window, 4.2–5.9 GB parked. Dose
test: lowering the target to 11 GB doubles the parked textures (8.6–9.4 GB) and leaves the card's time unchanged
(39.18 vs 39.19 ms; `LEILA_TEX_PARK=2` moves likewise neutral). **Where textures live is not an FPS lever.** Card
sensors (ADL power-management log, read-only): 2.55–2.64 GHz, graphics activity ~90 %, memory activity ~21 %, ~320 W
at the board limit — full clocks, not bandwidth-bound.

## 10. Translation cost at native, and a replay that measures translations again (2026-12-09)

**DX9 multiply ceiling (plan73, r6m 4a1d692 diagnostics, `LEILA_CEILING=legacy`).** Every `v_mul_legacy_f32` as a plain
multiply, native bench, fresh caches, warm-ups discarded: card time 39.82 / 39.64 ms (control) against 37.23 / 36.41 ms,
−2.9 ms (−7.3 %), frame 46.1 → 44.5 ms. c98 found this neutral on 2026-12-08 because the 1440p frame was not card-bound
then; at native it is. About 13 % fewer instructions gave 7.3 % card time (sensitivity ~0.55), so all translation bloat
(×1.85 time-weighted) bounds at roughly 9–10 ms of native card time. That is the largest class of our own cost on the
card, but even its full removal leaves the frame near 36 ms.

What can be had exactly: the translation already emits a plain multiply when `bounded()` proves both operands finite and
tests one operand when one is proven. The proof's leaves are constants, int→float, saturate, abs, sin/cos/frac,
rounding and constant clamps; texture samples, buffer and constant loads, interpolants and phis are unknown at
translation time. Most DX9 multiplies in the hot shaders take at least one such operand, so exact proofs reach little
of the 2.9 ms. Forms that turn NaN into 0 save one operation of four but change results for NaN inputs: rejected.

**Wave width is not a lever.** The driver already compiles translated compute without a WaveSize attribute as wave64
(RGA gfx1100: `s_version UC_VERSION_W64_BIT`).

**Replay retranslation fixed (r6m 4eeaa64).** Since the m12 translator, replay with `--retranslate` silently fell back to
the recorded shaders for 818 of 905 f111 pipelines (E_INVALIDARG: an extra `t252, space1` strides table). The cause
was the environment, not the translator: the bench profile's translation switches (`LEILA_VIEW_START_REMAINDER=0`,
`LEILA_SIZE_FROM_TABLE=1`, `LEILA_HW_RT=0`, `LEILA_BVH_BUILDER=0`) and the launcher defaults (`play.rs DEFAULTS`)
were missing when replay translated. Replay now applies the launcher defaults itself and reports the first refusal.
The bench switches still come from `emit_env.sh`. With both, all 867 pipelines take the new shaders and the f111 frame
replays in 25.5 ms. The 84 ms of earlier replays today came from the fallback: replaying f111 with its recorded
shaders alone takes 85 ms (checked), and why those run slowly in replay is not explained. The replay still holds more
memory than the card's budget (§9), but at 25.5 ms against ~27 ms of card time in game at 1440p that costs little. Replays of 2026-12-08 that swapped 867 pipelines (barrier bound, geometry share) are not affected. Replay A/B of the DX9 multiply (1440p, ABAB×3, 5 loops): 25.6 → 25.1 ms, same
picture hash. The capture leaves out the 28 lists the title sends to other queues, and with them part of the ALU-heavy
compute, so in-game numbers stay the acceptance measure. The native capture n111 still fails in replay, before
descriptor heaps (device removed), with the recorded shaders too; unresolved.

**Barriers at native (plan74, plan76).** `LEILA_CEILING=barriers` and c100 sat in `replay_narrow_barrier_groups`, which the
title's groups never reach with narrow barriers off (the default): both dropped nothing (914 title group waits a frame
with and without). `LEILA_BARRIER_TEST=both|groups` does drop them, and every such run lost the device 100–130 s
after the world loaded, before the gameplay window. Over the same cutscene seconds: card time 32.9/33.1 ms (control)
against 33.1/34.1 (both) and 39.1 (groups) for 70–100 s, and 32.8/33.0 against 34.8/36.1 and 40.2 for 100–125 s.
Dropping the title's ~900 global UAV waits a frame does not reduce the card's time: barriers are not a lever in game.

## 11. The submit thread's Present, and the DX9 multiply (2026-12-09)

**Present and Radeon Anti-Lag (n055, n056, plan80).** A production-like profile (diagnostics build, `LEILA_D3D12_DRED=0`:
with DRED markers on, half the list workers' CPU is breadcrumb text) showed 29.5 % of the submit thread in a timed
`SleepEx`+QPC loop inside `amdxc64`, reached through a frame in private executable memory that ended every stack walk.
r6m 79fb9aa lets the sampler scan past such frames: the loop is under `Presenter::show → dxgi → hook → amdxc64`.
The adapter's settings have Radeon Anti-Lag on globally (`KMD_DeLagEnabled=1`; Chill and frame-rate target off), which
sleeps the presenting thread; ours is the submit thread. `LEILA_PRESENT_ASIDE=1` (Present on its own thread) against
control, production r6-m12-prod: 21.51/21.30 vs 21.25/21.59 FPS, card lists 38.9–39.3 ms in all four, title time in
Present 31 → 5 ms. Neutral: the sleep is back-pressure while the card is busy; at native the card is the wall.
Card clocks under load 2.5–2.7 GHz at the 315 W limit, memory busy ~21 % (plan73 ADL log).

**The DX9 multiply, closed.** For the costliest translated program (CS_ScreenProbes_TemporalResolve, 2.18 ms native)
the vector-instruction diff (`scripts/r6-closure/isa_diff.py`) puts 511 of the 558 added instructions on the DX9
multiply (`v_mul_legacy_f32` → `v_mul` + `v_min |a|,|b|` + `v_cmp` + `v_cndmask`). RDNA3 has the instruction
(`V_MUL_DX9_ZERO_F32`) but DXIL cannot express it, and none of six exact HLSL forms compiled by the live driver (RGA)
turns into it. 38 % of the 8,354 DX9 multiplies in the 28 hottest programs have a scalar operand; testing the scalar's
bits on the scalar unit would save one instruction of four on those, ~0.35 ms of the 2.9 ms ceiling.

## 12. List boundaries: tiny lists appended in game (2026-12-09, r6m 51635cb + ec9bfa0)

**Replay f111 (1440p, rtE shaders, 6 loops):** list and submission boundaries cost ~2.65 ms of a 26.1 ms frame
(`--one-list` -1.75, `--one-submit` -0.9). 359 of the 583 title lists only hold timing queries, resolves and barriers;
`--fold-tiny` (append them to the previous host list of their submission) recovers 0.87 ms, picture f632418c unchanged.

**In game (thin lists):** the title's Close now holds back the closing word until ExecuteCommandLists; a list of only a
Reset, queries, barriers, pipeline syncs and state is appended, ahead of that word, to the list before it in its
submission (same kind) and takes no host list. State set in a list that draws, dispatches and copies nothing is used by
nothing (a list starts from none of the state of the one before), so it is left out; the first version (51635cb) ignored
that the title's timing lists also set heaps and signatures, and appended none. `LEILA_THIN_FOLD=0` restores the old way.

**Native 3840x2160, ABBA n069-n072 (r6-m19-fold-prod):** 22.20/22.00 FPS vs control 21.50/21.53 (frame 45.0/45.5 vs
46.5/46.4 ms, queue idle 2.34/2.63 vs 2.87/2.89 ms); 107 lists a frame appended. An efficiency gain (same work, fewer
host list boundaries), no quality change. Submissions are already joined in game (`LEILA_JOIN_PARTS=8`, launcher
default: 23.4 of 38.4 submissions a frame joined to the one before), so replay's `--one-submit` is largely taken.

## 13. The submitting thread's "copies in the card's memory" is back-pressure (2026-12-09, r6m e3583e1, 889507c, 0288b81)

**Split.** Averaged over the gameplay window (170-240 s) of n079/n081/n084 (r6-m21), the submitting thread spends
~34 ms a frame in its submissions: write watch 3.6, list steps 5.2 (8,600 refreshes, 7,600 known to copy nothing),
**copies in the card's memory 13.6**, sending 4.1, waiting for flights 5.1, submission lock 1.2. Before thin-list
folding (m12-m19 controls) the same item was 2-4 ms and the thread's total 14-18 ms; with folding (n069/n072 onward)
11-12 ms.

**Where it goes (diagnostics profiles n086, n087; `LEILA_PROFILE_THREADS=leila` samples all 35 threads of ours,
`unnamed` the driver's and runtime's nameless threads, r6m e3583e1).** 87 % of `card_record` is inside the driver's
`ExecuteCommandLists` of the card-copies list, waiting (`amdxc64` → contended critical section / condition variable);
the submitting thread waits so 15.8-17.2 % of its samples. No thread of ours holds the driver long (list workers 2.7 %
in the driver, late-wait 1.9 %, relay 0.9 %, resident-ahead 8.5 % mostly buffer creation); the driver's one worker
thread is idle in `WaitForMultipleObjects`; the title's threads are never in the driver. The pacing thread
(`leila-pace`, held presents) is in Present 18.4 % of its samples, the submitting thread 15.6 % asleep in Anti-Lag's
timed loop.

**Anti-Lag taken over (r6m 889507c): neutral.** AMD's Anti-Lag 2 SDK initialisation
(`AmdExtD3DCreateInterface(device, IID 44085fbe-e839-40c5-bf38-0ebc5ab4d0a6)`, `UpdateAntiLagState(APIData_v1
eMode=2)`) is accepted by the driver. Native ABBA n088-n091 (r6-m22-antilag, tree ea015f19), off vs driver:
21.93/21.77 vs 21.85/21.89 FPS, frame 45.6/45.9 vs 45.8/45.7 ms, card lists 39.9 ms in all four. The card-copies wait
moved between runs (11.0, 11.1, 8.2, 5.9 ms) and the title's time in Present the other way (9.9 → 23.0 ms): the wait
is the card's back-pressure showing up wherever a thread meets it. Kept opt-in (`LEILA_ANTI_LAG=off|on`, r6m 0288b81).

**Consequence.** The submitting thread's 34 ms is not a critical path at native: it waits on a busy card. What the
card does not spend on the title's lists is ~2.3-2.6 ms a frame with nothing queued (`card_idle_ms`) plus gaps
between queued lists; the frame is the card's ~39.9 ms of title lists. Production profile request n085 wrote nothing:
the sampler is in diagnostics builds only (`run.rs` `diagnostics()`).

**Translation, added instructions summed over the 27 audited hot compute programs (audit2, unweighted).** Console
53,726 vector instructions against 148,849 on the PC (×2.77). `CS_ScreenProbes_ActivateRays` (39f0e9ae) alone holds
39,146 `v_mov`, 8,526 `v_swap`, 4,347/1,646 `v_readlane`/`v_writelane`, 4,658 `v_cmpx_ne` and 9,893 scratch
accesses: an indexed array the AMD compiler keeps in scratch with waterfall loops (0.57 ms metered). Elsewhere the
excess is the DX9 multiply's mul/min/cmp/cndmask. The 546 `v_mul_dx9_zero_f32` that `d9978c76` seemed to show are
the console's own code decoded as gfx11 (that program has no DXIL dump); the driver never emits it from our DXIL.
