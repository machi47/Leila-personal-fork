# Windows performance implementation handoff

## Goal and working agreement

Continue implementing and validating improvements in the user's
`machi47/Leila-personal-fork`, branch `performance/7900xt-4k`. Target hardware is a
Ryzen 7 7800X3D, RX 7900 XT **20 GB**, 64 GB RAM and
Windows 11. Preserve the requested Series X profile, **3840x2160 output with FSR
Quality**, and work toward **60 rendered frames/s with one generated frame between
each rendered frame**. Quality normally requests about 2560x1440 rendering at this
output size; verify actual render/output dimensions and active provider in the
runtime logs. An option named `fsr4` is not proof that a particular ML provider is
active on this GPU.

The user has authorized source inspection, reversible implementation, tests and
preparation of a combined candidate. Continue that work. Measurements determine
which changes matter most; they are not a reason to stop all source work. Keep
individual changes independently selectable so a combined build can be diagnosed.
Do not replace this task with a settings guide, a hardware upgrade proposal or a
promise of a fixed FPS gain. Game-file modification is an additional route, not a
prerequisite for improving the translator.

The reported cutscene skip crash is a separate acceptance problem alongside
throughput. Preserve the failing scene, exact build, logs and exit status. A
successful launch or a faster menu does not establish a repaired transition.

## Repository and build identity

Original upstream is `tshadofr/Leila` at
`82424d15e4933df258169c953ff1a9598ddd549a`. The restored workpack contained the 20
upstream engine patches plus `0021-cache-xor-copy-plans.patch` and
`0022-exact-integer-shader-lowering.patch`. The restored resolved-engine checkpoint
is `89e5b4b037f255ac3e7ea5215cec8ef66eef7627`. This checkpoint precedes the additional
texture, shader, FSR, fence and launcher work described below.

**Use `performance-provenance.json` as the authoritative ordered patch list,
hash inventory and resolved tree.** Baseline retains the 20 upstream patches;
candidate includes every subsequent manifest entry. Do not freeze the current
candidate count in a local build command or build a selected early patch alone.
Final source and executable identities come from build manifests. Root launcher
changes live in `launcher/src-tauri`; engine changes are reconstructed by the
manifest-driven build script.

Source anchors in this document are relative to the **resolved candidate engine**
unless prefixed with `launcher/`, `performance-kit/` or `scripts/`. The vendored
`engine/base-d` is an input to patch application, not the complete tested engine.
Do not accidentally implement against an unpatched copy and lose upstream fixes.

Use the [complete 109-item crosswalk](engineering/SPACE-CHECKLIST-CROSSWALK.md)
to account for every historical request, including duplicates and open native
gates. The [formal implementation matrix](engineering/IMPLEMENTATION-ROUND-2.md)
and [32 tracked optimization proposals](engineering/NEXT-OPTIMIZATIONS.md)
complement that record; they do not replace it. Read
[implementation round 3](engineering/IMPLEMENTATION-ROUND-3.md) for the newly
implemented shader/source/compiler work, sparse shadow ranges and controlled
texture-row/readback paths, including actual sparse/dense evidence and remaining
acceptance. N01 coordinate live-range shortening remains open; shared bounds
loads are a distinct, narrower change.

Detailed reports are copied to root `engineering/` and retained in the resolved
engine's `docs/`:

- [Texture/memory](engineering/phase2-texture.md),
  [placed-view coverage](engineering/phase2-alias-coverage.md), and
  [DirectStorage](engineering/phase3-dstorage.md).
- [Shader/compilation](engineering/phase2-shader.md),
  [shader audit](shader-performance-audit.md), and
  [next shader tasks](engineering/shader-performance-next.md).
- [FSR ownership/async fixture](engineering/phase2-fg.md),
  [settings/SR outcomes](engineering/phase3-settings-and-upscale.md),
  [late descriptor writes](engineering/late-table-write-handshake.md), and
  [fence waits](engineering/gpu-fence-wait-fixes.md).
- [Round 3](engineering/IMPLEMENTATION-ROUND-3.md) indexes the resolved engine's
  `docs/phase4-*.md` reports and their exact portable/native test selectors.

`PERFORMANCE-AUDIT.md` and `ASYNC-FG-DESIGN.md` preserve earlier source findings.
Their unimplemented/unsafe-baseline statements are historical. Async creation
and frame permission, retained frame owners, API serialization and an FSR
fixture now exist; actual native correctness and benefit remain unproven.
`VALIDATION.md` supplies versioned results and current release status.

## Implemented work and evidence boundary

| Work | Current behavior | Validation or remaining scope |
| --- | --- | --- |
| Immutable XOR plans and exact shader arithmetic | Bounded address preparation, exact integer/BVH address lowering, shared node-bound loads, exact word MAD and normalized-format bit-scan selection. | Current shader suite: 361 pass, 6 ignored, 1 explicit legacy filter. Native GPU output, driver ISA/register costs and game timing remain open; N01 live-range shortening/native-half/new wave32/full hardware RT remain unfinished. |
| Selective texture preparation | Default-off bundle projects 4 KiB journal parts, reuses immutable geometry and carries eligible row bands through source copy, CPU detile, frozen snapshots and reduced-height GPU uploads. | Formats: 110 pass, 7 existing ignores. Dense/distant updates can cost more. Initialization, uncertain geometry/ownership, remap and unsupported copies retain full work; native write-watch, alias and R32/BC7 readback acceptance is open. GPU detile and direct frozen detile remain separate work. |
| Mapping, readback and prelude | Local mapping history, exact placed-view overlap queries, sparse shadow read/dependency intervals, CPU-only parallel prelude and optional reusable same-owner adjacent-readback plans. | Ten sparse and 27 combined texture/journal/upload/readback helper tests pass. Sparse ranges avoid work and dependencies only in unread gaps; required fences/writes remain. General GPU-version forwarding, first-CPU-consumer readback deferral and readback-byte reduction remain open. |
| Shader/PSO admission | Retained full source digests, shared immutable bytes/classification, per-key initialization outside membership locks, bounded 32-entry saturated-cache sweeps, full-key single-flight sharing and existing speculative scheduling. | Pipeline: 25 pass, 1 benchmark ignored. Real Shader/Pending identity, native cold/warm behavior and target gain need execution. Immutable graphics-state digest reuse, route-trained demand prediction and general worker starvation guarantees remain open. |
| FSR input, API and async ownership | Bounded actual owners, matched input/HUD/color slots, serialized API operations, checked failure retirement and default-off async support/configuration; native fixture with separate correctness/overlap modes. | Foreign calls can still hang. Real provider transitions, pixel parity and overlap are native gates; no cutscene-crash cure or FPS gain is claimed. |
| Native SR outcomes and settings | Queued/recorded/fallback/failed/discarded state follows every list context; stale FG is rejected, concurrent resets survive, pre-provider fallback retains descriptors; F1 preserves owned exclusions/settings. | Thirty-four portable FSR/settings/SR checks pass. Arbitrary failure after provider mutation has no proven rollback; native provider and F1 tests remain open. |
| Late direct-SRV descriptors | Same-frame synchronous late writes retain the actual shadow owner and add refresh before dependency preparation. | Five portable checks pass; D3D12 fixture compiles. Background raw writes, UAV/CBV and arbitrary cross-frame reuse remain outside scope. |
| DirectStorage | Initialized scratch reuse, RAII capacity accounting, exact successful write notices and conservative errors; independent default-off full staging reservation/decode-once remap replay. | Eleven portable checks pass. Completion-driven I/O, dynamic per-phase admission and codec/native-workspace accounting remain open; one oversized request may proceed. |
| HLE/modifications | Immutable export lookup; exact-build non-executable data patches, declared DLL/shader contracts and equal-length read-only outer-file overlays. | No optimized title kernel, general instruction detours, RPF9 internal-resource layer or host-ready asset cache. |
| Diagnostics and launcher | Normal Play owns a bounded 119-column frame/log/process/phase session and final ZIP; producer-fence query retirement, release Close/empty-list counters, accurate preload/process/exit state. | Portable capture/archive tests and full Windows test compilation pass. Actual Windows GUI/recovery, overhead and game transitions remain open. |
| Capture kit | Isolated source/save/cache identity, independent texture/readback/async controls including the row-band bundle, complete host intervals and rejection of equivalent-work gains after erased recordings. | 864 synthetic checks pass. Display cadence and native live collection remain separate from host timing. |

Historical isolated integer-kernel measurements: scalar BFE unsigned **41→38** and signed
**48→38**; vector BFE unsigned **38→34** and signed **44→34** IR instructions. Packed
i16 MAD shrinks **55→46**, add/sub **47→41**. Signed min/max/shift controls remain
unchanged. An intrinsic declaration can increase DXIL bytes in a small shader;
driver ISA and GPU duration determine the actual benefit.

The earlier dirty-mip benchmark, **before selective source copying and immutable
uploads**, includes the **same full source copy in both paths**. On a
shared Linux AMD EPYC 9V74 host, a 2048x1024 RGBA8 texture with ten mips and one
changed tail page measured **2.139248→0.580288 ms** for copy plus detile, selecting
five mips (3.69x). First-mip-only measured **2.046083→1.468330 ms** (1.39x);
all-dirty measured **2.126102→2.219039 ms**, approximately 4.4% slower in this noisy
shared-host run. Checksums matched. These final measurements follow the layout
guard changes and supersede the earlier 1.722→0.401 ms tail sample. They exclude
Windows tracking, D3D12 upload and gameplay; they do not predict 7900 XT FPS.
Do not add isolated speedup factors together.

The current [round 3 evidence](engineering/IMPLEMENTATION-ROUND-3.md) separately
measures row refinement, retained shader identity, bounded cache admission and
reused readback plans. For a 4 KiB change in a 2048×2048 RGBA 64 KiB tiled first
mip, CPU source-copy/detile coverage falls from 16 MiB to 1 MiB and the isolated
median falls from 3.917378 to 0.136090 ms. The corresponding all-dirty case is
6.000127 → 6.008618 ms with no coverage saving; dense linear and 4 KiB tiled
cases regress more. These Linux CPU samples exclude native uploads and frames.

## Build, identify and run the existing candidate

Windows prerequisites are Git, Rust/rustup, Visual Studio C++ Build Tools and a
Windows SDK. Node is needed for the GUI launcher build, not the paired CLI engine
build. From the fork root:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-performance.ps1 -Variant Both
```

The script uses Rust 1.98.1, verifies patch hashes, builds matching release
variants and writes `performance-build/<build-id>/{baseline,candidate}/engine/`.
It retains resolved source, logs, exact patches and executable SHA-256 manifests.
`-SkipSdk` uses an already installed SDK selected in the capture UI. Default SDK
downloads use upstream's pinned, hash-checked FidelityFX 2.4.0 DLLs.

Check that the candidate manifest lists every integrated performance patch before
testing it. Record the engine SHA-256 and provider DLL hashes. A successful Windows
cross-target `cargo check` is a compilation gate; it does not prove linking, game
startup, DXIL validation or Radeon execution. The final evidence report must say
which of these actually completed.

The preceding **50-patch** checkpoint
[`f52be2923a4c191474ccfda69c392f976e6d4c00`](https://github.com/machi47/Leila-personal-fork/commit/f52be2923a4c191474ccfda69c392f976e6d4c00)
completed the native Windows release workflow successfully:
[run 47702772386](https://github.com/machi47/Leila-personal-fork/actions/runs/47702772386),
[artifact 16011706001](https://github.com/machi47/Leila-personal-fork/actions/runs/47702772386/artifacts/16011706001).
Its scheduling-fixture and measured provider-row corrections retain the original
acceptance assertions. The old pending-50-patch description is superseded.

The current round prepares the **63-patch recipe**, including the phase-four
mechanisms and strengthened CPU-oracle native-upload acceptance. Use the current
manifest for final source/tree identity. Exact 63-patch reconstruction and
integrated Windows MSVC-target engine/GPU/HLE test compilation passed. Native
release linking and execution remain pending at this checkpoint;
[VALIDATION.md](VALIDATION.md) records later results.
The successful older artifact does not include these changes. Compilation,
release linking, DXIL validation, actual GPU execution and gameplay are separate
gates; a WARP shader preflight must establish a real supported device before its
replay can count as executed.

Run `performance-kit/Run-Leila-Performance.cmd`; choose the **CLI runtime** from
the desired build, game folder, source data snapshot and SDK directory. The GUI
launcher and CLI can both be named `leila.exe`; the kit checks executable type and
CLI help. It launches a separate process and does not attach to a running game.
Keep its window alive until normal game exit so asynchronous log readers finish.

| Capture mode | Title FPS request | FG request | Purpose |
|---|---:|---:|---|
| DiagnosticUncapped | 1000, engine's unlocked convention | Off | Expose rendered-frame headroom and the limiting work. |
| DiagnosticUncappedFG | 1000 | 2x | Measure the cost of FG at the same rendering profile. |
| Baseline60 | 60 | Off | Verify the intended rendered-frame pacing. |
| Target120 | 60 | 2x | Verify real-frame headroom and displayed pacing together. |

All modes request the same Series X/4K/Quality profile. Keep **Software RT** for
the primary baseline/candidate comparison, explicitly `-RayTracing Software` in
scripted launches. It requests `LEILA_BVH_BUILDER=1`, `LEILA_HW_RT=0` and
`LEILA_RT_HARDWARE=0`; the kit records the complete switch/menu identity. `Off` is
an explicitly labeled diagnostic with different scene work. Earlier kit runs
that set all three switches to zero selected the miss shortcut and must be labeled
**RT Off**, even if an old description did not say so. Their timings cannot be
used as a Software RT speedup. Hardware RT remains a separate fidelity project.

The kit's independent `-TextureDirtyMips`, `-ReadbackJoin` and `-FsrAsync`
controls default off. Texture selects `LEILA_TEXTURE_DIRTY_MIPS`,
`LEILA_TEXTURE_DIRTY_PARTS`, `LEILA_TEXTURE_SOURCE_SPANS`,
`LEILA_TEXTURE_LOCAL_MAPPING`, `LEILA_TEXTURE_SELECTIVE_UPLOADS` and
`LEILA_TEXTURE_ROW_BANDS`, plus
`LEILA_RANGE_LOCK=1` and `LEILA_PRELUDE_UPLOADS=1`. Readback joining and async FG
remain separate choices. The main launcher additionally exposes
`LEILA_DSTORAGE_LIVE_STAGING` and `LEILA_DSTORAGE_REPLAY`; those also default off.
Record the complete switch identity and compare individual paths before
combining them. These options do not lower the requested Series X/4K quality.
The new shader lowering, sparse-shadow preparation and compiler/source reuse
run on the ordinary paths by default. The shader changes each retain their
documented restoration switch; texture row refinement and readback joining
remain controlled experiments, with full conservative fallbacks.

An explicit non-GUI invocation is documented in `performance-kit/README.md`; its
primary mode arguments are `-Mode DiagnosticUncapped -RayTracing Software`.
Use the exact runtime/game/data/SDK paths chosen on this computer. A timed capture
cannot know that loading has finished, so review its markers and scene before
accepting the interval.

For a hang/crash, use `performance-kit/Collect-Leila-Stall.cmd` while stalled or
after exit. It gathers process/build metadata and bounded head/tail copies of
known logs, including the newest title crash logs at
`data/<eight-hex-digit-title-id>/crashes.log`. It does not modify saves or collect
game assets. Logs can carry local paths; retain the complete private evidence.

## Fixed benchmark and transition protocol

Create one immutable source save/settings snapshot. Record executable and title
build identity, exact save, route, camera start, traffic/weather/time, driver,
monitor refresh, output/internal dimensions, provider, caps and effective switches.
Use a busy-street/driving route plus a repeatable stream-in transition. Add a
separate startup/cutscene/skip/resize sequence for crash regression. The precise
first save point is not established by the source or supplied screenshots; do not
invent a mission/save location.

Warm each executable/switch cache independently. Capture 120 seconds after warmup
with Ctrl+Alt+F8. Compare A-B-B-A in the same mode and repeat important routes.
Preserve cold-start measurements separately. Manual route repetition is useful
but is not deterministic simulation; record that limitation. Do not trim slow
frames or low-draw intervals to improve a report.

The kit reports **host/application-present intervals** from `frame_ms`, including
stalls and failed/status presents. It calculates rate as intervals divided by
their elapsed time and reports p50/p95/p99/p99.9 plus the fraction within 16.667 ms.
It checks lost rows/events, compilation, dropped work, capture coverage, exit
status and memory pressure. Release `close_failures`/`empty_recoveries` also
invalidate an equivalent-work speedup while preserving all measured intervals. Missing telemetry stays unknown. It does not establish
unique simulation frames, generated frames actually displayed, input latency or
image quality. `displayedFps` intentionally remains null.

Use an independent PresentMon/display trace only after verifying its version and
available columns. Distinguish application presents, generated frames, repeated
frames, dropped events and frames actually displayed. A counter called
`PresentedFrames`, a requested 2x multiplier or `fsr::shown_per_frame()` must not
be relabeled as measured display rate without its documented event semantics.
Sixty host presents per second alone does not establish sixty unique simulation
updates. Keep the raw trace alongside the host report and visual recordings.

## Automatic evidence and screenshot priority

The full launcher now owns ordinary capture: Play starts a bounded frame/log/process
recording, exit/crash/Stop finalizes a ZIP no larger than 448 MiB, and Show diagnostics
selects it. Launcher restart recovers eligible interrupted sessions. No credentials
or upload are part of this feature. Build through `scripts/build-auto-capture.ps1`;
read `engineering/AUTOMATIC-DIAGNOSTICS.md` and current validation before native use.

The 119-column frame schema is accompanied by `phase-state.json` (at most 64 KiB)
and optional `modifications.toml` (at most 16 KiB). The archive now also includes actual original/translated shader bytes, selected
raw GPU resources and exact command operands, with a 4,480-entry safety cap.
The bundled analysis helper exports readable evidence and attempts guarded
unchanged replay after game exit. See `engineering/AUTOMATIC-WORKLOAD-EVIDENCE.md`
for the capture selection, detailed budgets and coverage contract. The initial
GPU snapshot changes scheduling; its live FPS is ineligible for acceptance. Independent phases
remain observable without completed frames. Normal diagnostics sample roughly
one in 256 eligible pipeline bindings, at most 32 per host present, and retire
queries against actual producer fences. This supplies bounded hot-hash evidence,
not a calibrated exclusive GPU timeline or a measurement of displayed FG frames.

`engineering/SCREENSHOT-PRIORITIES.md` records the exact supplied readings and their
source definitions. Promote dependency/readback handling, faithful RT/shader work
and memory duplication for this Software-RT workload. The queue estimate and CPU
waits overlap; the allocation RT bar is render targets. The screenshots identify
credible targets, not a measured recoverable FPS amount.

## Work queue

Work within each ownership area can proceed in parallel. Land small reviewed
changes with discriminating tests; retain one combined candidate and independent
fallback switches. Each task below has a concrete entry point and acceptance
condition. Each ticket now has an explicit current status; its retained Work and
Acceptance paragraphs describe the full contract, including already implemented
parts. Do not treat every imperative below as a missing implementation. The
109-item crosswalk records the broader historical scope. A missing capture blocks
a performance claim or a specific irreversible design choice, not sound source
implementation.

### CAP-01 — Validate automatic capture on the target Windows machine

**Current status:** Implemented; native lifecycle/overhead acceptance open. The schema now has 119 columns plus independent phase state and bounded producer-fence GPU sampling.

**Implementation:** bounded asynchronous engine CSV ring, whole-run aggregates,
first/worst frame samples, independent process samples, rotating output logs,
full run metadata, checked recovery and a hard-capped ZIP with one launcher button.
See `engineering/AUTOMATIC-DIAGNOSTICS.md` for the source map and semantics.

**Acceptance:** build the full launcher; normal exit, game crash, Stop during a
hang and launcher kill/restart each retain one readable report or an explicit
preserved/uncertain session. A long run rotates files without increasing the
finished report above 448 MiB. Verify source/binary/settings identity, retained
recent evidence, missing/truncated markers, and unchanged gameplay settings.
Native overhead and Windows process/GUI behavior remain to be measured. Preserve
bounded storage, a nonblocking frame producer and no credential/upload dependency.

### P0-01 — Finish native validation of the implemented fixes

**Current status:** Current Windows compilation and portable gates pass; current native release, actual GPU execution and the reported game transition remain open. See the versioned validation record.

**Entry points:** the reports listed above; `launcher/src-tauri/src/runtime_control.rs`,
`launch.rs::steps` and `play`; `host/fence_wait.rs`; `streamline/fsr/lifecycle.rs`.

**Work:** run the normal and diagnostics/bench-remote Windows checks, release link,
new GPU parity tests and launch. Fault-inject returned wait/FFX failures at native
adapters; verify that failed completion never permits readback merge, allocator
reuse, callback release or resize. Test incomplete preload retries and abnormal
child exit. Correlate cutscene skip failures with movie-plane detection, input
frame identity, provider return codes and device-removal/DRED evidence.

**Accept/fallback:** all relevant tests pass and the exact failing transition is
reproduced/retested. Preserve the previous executable and logs. Do not disable
waits or release a retained provider merely to make shutdown finish. A foreign
call that never returns needs separate diagnosis; a retry backoff is not a timeout.

### P0-02 — Attribute stalls to actual stages and errors

**Current status:** Partial. Independent bounded phase scopes, thread/frame/detail IDs, process samples and explicit provider/Close errors are integrated, including SR dispatch and separate retirement phases. Native stacks/ETW, full dependency attribution and queue-clock calibration remain open.

**Entry points:** `host.rs::settle_now`, `relay_wait`, `card_back`, `before_send`,
`wait_asked`; `pipeline/make.rs::Pending::make_with`; `cardmeter.rs::begin_named`;
`streamline/fsr.rs::before_present` and retirement paths.

**Work:** add bounded phase/frame/submission IDs and durations around remaining
opaque waits; keep error codes, child exit code and driver-removal status distinct.
Use the existing telemetry/recording infrastructure rather than synchronous
per-draw file writes. Include counters for dropped diagnostics and unresolved
work. Collect a thread stack/ETW or GPU timeline when a call stops returning.

**Accept/fallback:** one stalled transition can be localized to a phase and owning
thread/queue without materially changing the steady-state frame. Diagnostic mode
can be disabled. A large process CPU percentage or GPU utilization percentage
alone does not identify serialization, deadlock or shader cost.

### TEX-01 — Validate dirty mip selection, then consume the existing 4 KiB journal

**Current status:** Implemented opt-in. Atomic 4 KiB parts projection and independent observer epochs exist; production-helper/formats checks pass. Real write-watch, alias/remap and concurrent-write parity remain native gates.

**Entry points:** `texture.rs::Staging::refresh_timed`, `watched_spans`,
`Staging::detile_selected`; `watch.rs::Journal::parts_since`, `parts_written`,
`part_runs`; `leila-formats::texture::Layout::affected_subresources`.

**Work/acceptance contract:** expose one atomic journal projection of changed 4 KiB parts plus its new epoch; preserve separate
last-seen epochs for each texture. Unknown precision means all parts of the
64 KiB page. Reuse clipped spans and conservative packed-tail coverage.

**Counters:** `DIRTY_MIPS`, selected/retained subresources, read/upload bytes,
mapping-change/full-fallback reasons and `tex_refresh_ms`.

**Accept/fallback:** complete texture parity with full detile under interleaved
observers, aliases, tails, remaps and concurrent writes. No independent OS
write-watch reset that consumes another observer's notification. Keep full refresh
for first use, unknown layout, volume/on-demand/GPU-detile paths and uncertainty.

### TEX-02 — Copy only source spans needed by selected subresources

**Current status:** Implemented opt-in. Conservative merged source spans preserve original offsets, dense/fragmented fallback and full recopy on a mapping race. No whole-source-copy-only limitation applies to the eligible path; native parity/timing remain open.

**Entry points:** `Staging::refresh_timed`, `Layout::subresource_source_span`,
`Staging::detile_selected`, the existing `copy_mapped` handling.

**Work:** merge conservative spans of selected subresources; copy those intervals
to the same offsets in scratch. Only selected detilers may read that snapshot.
Check the mapping generation before and after copying. If it changes, re-copy
the entire source before full fallback. Do not add a second whole texture cache.

**Counters:** source bytes requested/copied, merged-run count, coverage and fallback
reason. **Tests:** poison all untouched scratch bytes, compare complete destination
contents with a full reference, cover overlapping aliases/tails/unmapped ranges.
**Accept/fallback:** actual read bytes and critical-path CPU time decrease without
content changes; whole copy remains preferable for dense/fragmented coverage.

### TEX-03 — Carry an immutable refresh result to selective GPU uploads

**Current status:** Partial. Immutable per-claim refresh/resource/submission plans and initialization tracking drive eligible CPU-prelude uploads. Ordinary early uploads, GPU detile, on-demand or ambiguous/address-created views remain full. Extending eligibility and native GPU parity remain open.

**Entry points:** `texture.rs::record_upload`, `PreludeUpload::record`, prelude
refresh/claim infrastructure and staging serials.

**Work:** return a plan tied to resource serial, mapping generation and submission
identity. Carry exact changed mip/slice outputs and host-initialization proof to
the command list that consumes them. Recording can precede deferred refresh;
reading a mutable latest dirty mask at recording time is incorrect. Preserve
barriers and D3D12 subresource numbering, including array/rebased-mip restrictions.

**Accept/fallback:** GPU readback of the complete destination matches a full-upload
reference after alternating partial writes, aliasing and replacement storage.
Report bytes and GPU copy duration, not just fewer copy calls. New/reused storage
or uncertain ownership requires a full upload even if CPU detile was skipped.

### TEX-04 — Extend incremental work to GPU detile with versioned input storage

**Current status:** Open engineering. GPU detile remains full. Avoiding a GPU detiler for an all-CPU prelude is implemented but does not constitute partial GPU dispatch.

**Entry points:** `gpudetile.rs::record`, `Staging::record_detile` and submission
deduplication. **Work:** filter jobs by proven subresource selection, associate raw
source contents with generation and fence, and prevent upload/storage reuse while
prior command lists still consume it. A submission number alone is not a lifetime
proof. **Tests:** repeated/discarded submissions, partial raw copies, remaps and
consumers of prior versions. **Fallback:** existing full GPU detile until all input
coverage and completion conditions are known.

### MEM-01 — Make mapping/alias validity local to backing ranges

**Current status:** Partial. Bounded local invalidation history and exact retained placed-view interval coverage are integrated. A complete backing-allocation/version registry and broader free/reuse concurrency precision remain open.

**Entry points:** existing mapping/alias registry; `modules/xmem.rs::remapping_and_views`,
`XMemAllocatePhysicalPages`, `XMemFreePhysicalPages`; texture generation checks.

**Work:** replace conservative global invalidation with per-allocation/interval
generations where profitable. Update on free/remap/alias reassignment/materialized
pages. Keep backing identity and view identity distinct; recycled addresses cannot
revive validity. Reconcile `HOST_WRITTEN_AT`, `HOST_WRITTEN_PLACED`, `SEEDS`, host
serials and `gpu_owned` rather than inventing a competing registry.

**Accept/fallback:** unrelated streaming mappings stop invalidating a stable
texture, while overlapping format views and recycled addresses still invalidate.
Stress CPU writes, GPU writes and free/reuse during queued work. Retain the global
generation as conservative fallback for unclassified operations.

### MEM-02 — Preserve GPU-produced versions through GPU consumers

**Current status:** Partial prerequisite only. Optional same-owner contiguous copy-command joining preserves bytes, waits and merge pieces. First-CPU-consumer detection, GPU version forwarding and deferred readback remain open.

**Entry points:** `host.rs::card_back`, `Host::settle`, `relay_card_back`,
`relay_land`, `stale_under_flights`, `blocked_by`, `card_steps`, `beside` and
`relay_exact` paths. The existing reason codes include `WHY_READ` and `WHY_STALE`.

**Work:** identify the first actual CPU consumer. Forward compatible GPU versions
to later GPU consumers; defer necessary readbacks until their dependency point.
Represent byte/subresource coverage, producer queue/completion, interpretation
and CPU/GPU version. Coalesce compatible readback ranges. Investigate combining
difference detection and gathering only when the consuming contract permits it.

**Counters:** reason-specific waits, `card_sync_ms`, `copyback_ms`, `waited_card_ms`,
bytes and GPU idle gaps. **Accept/fallback:** fewer critical-path GPU→CPU→GPU round
trips with identical CPU-visible results, atomics and read-modify-write ordering.
CPU consumers retain a checked wait when required. Deleting a wait without a
replacement dependency is not this optimization.

### PSO-01 — Share remaining identical in-flight compilation work

**Current status:** Implemented. Bounded full-key pending-PSO interning and shader single-flight sharing propagate errors and panic wakeup without holding the index lock across expensive work. Native cache/driver behavior and measured savings remain open.

**Entry points:** `pipeline/make.rs::adopt`, `Pending::new_with`, `make_with`,
`made_or_start`, `ready`; `shader_cache.rs::shader_variant_as`, `variant_key`,
`cached`; `pipeline/library.rs::pipeline`, `same_name`, `name`, `save_preload`.

**Preserved baseline behavior:** prefetch-known PSOs already share `Arc<Pending>` in `adopt`;
library loading has same-name locking and shader cache variants already include
translation/link/mask identity. Do not claim all compilation is uncached or serial.

**Work:** count duplicate requests outside that shared path and concurrent cold
misses. If demonstrated, add bounded per-complete-key single-flight work sharing
and let waiters receive the same success/error. Do not hold a global map mutex
during translation/driver creation. Key graphics state, root layout, linked shader
variants, device/driver identity and source switches. Bound retention and define
retry after transient failure, cancellation or device recreation.

**Accept/fallback:** injected concurrent identical requests perform one compile;
different variants remain distinct; errors do not deadlock waiters; no missed draw
is relabeled ready. Record queue depth/age, duplicate count, driver/translation
duration and draw drops. Preserve compile-memory permits and cache persistence.
Launcher completion markers must still require complete preload/save success.

### PSO-02 — Schedule observed first-use work without starving gameplay

**Current status:** Partial. Sibling admission is bounded and requested work can age into priority. Learned/observed route preload, general-worker starvation protection and target cold/warm latency evidence remain open.

**Entry points:** `make.rs::early_start`, `prefetch`, `warm_siblings`, `first_use`,
`compute_room`; `compilemem.rs`; launcher `runtime_control::preload_with_retries`.

**Work:** use observed upcoming PSO demand and bounded worker/memory permits, not
unbounded compilation of every speculative sibling. Preserve critical screen and
compute dependencies. Preload known route demand off the frame path and save
completed entries even when preparation defers. **Accept:** lower first-use tail
latency without increased missing work, RAM pressure or background contention;
warm-cache results and cold results stay separate. Existing scheduling is fallback.

### SHADER-01 — Validate native integer changes and rank hot shader expansions

**Current status:** Partial. Exact native integer and u32 BVH address changes, panic-safe mode scopes and bounded hot-pipeline samples are integrated. Actual Radeon parity/ISA/spills and a complete hot expansion census remain open.

**Entry points:** `emit/lower.rs::bfe`, `bfe_expanded`, `packed16`, `mul_hi`,
`emit/bitcode/opt.rs`; `cardmeter.rs::begin_named`, `end_pipeline`, `pixels`;
`pipeline.rs::Shader::translated`; `emit/bitcode/census.rs::note`.

**Work:** execute new Windows gates, then use `LEILA_SHADER_SAVE`,
`LEILA_SHADER_CENSUS`, `LEILA_CARD_METER_PIPELINES=1` and optional
`LEILA_CARD_METER_PIXELS=1` in a controlled diagnostic launch. Preserve original
`.cdxil`, translated `.dxil`, pipeline layout, dispatch dimensions and constants
for expensive hashes. Compare Radeon driver ISA, registers/spills/LDS and GPU
time. Avoid summing overlapping queue spans as recoverable frame time.

**Fallbacks:** `LEILA_NATIVE_BITFIELD_EXTRACT=0` and `LEILA_PACKED_INTEGER_WRAP=0`.
Warm variants independently. Require identical outputs and repeatable timing
beyond run variation; a smaller IR census alone is not acceptance of an FPS claim.

### SHADER-02 — Add native-half types, then preserve eligible half chains

**Current status:** Open engineering. Native Half representation, casts, feature metadata and eligible chain preservation are not implemented. Keep exact rounding/lane/cache tests and existing expanded fallback.

**Entry points:** `emit/bitcode.rs::TypeDef`/serialization, `emit/shader.rs` type
and feature metadata, `Lower::packed16`, `round_half`, `f16_nearest`,
`f16_toward_zero`, `lower/round16.rs::block_entries`.

**Work:** first validate minimal native-half DXIL with correct feature declarations
and host capability. Define per-operation rounding, denormal, NaN, signed-zero,
selection, negation, clamp and FMA contracts against AMD ISA and DXIL. Unknown
rounding-state joins retain fallback. `packed16` currently directly invokes legacy
conversion; do not assume `round_half` already controls it. Retain half values
through proven chains to avoid recreating conversion overhead at each operation.

**Accept:** exhaustive unary half encodings, binary boundary/stratified inputs,
mode joins and GPU readback match the required contract. Native FMA must not
change required intermediate rounding. Actual hot shaders show useful ISA/register
or timing improvement with matching temporal images. Keep f32-expanded fallback.
See `docs/shader-performance-next.md` for primary precision specifications.

### RT-01 — Complete faithful hardware traversal coverage

**Current status:** Open faithful-coverage engineering. Software-BVH address simplification retains the workload; it does not establish complete hardware traversal, refit/callback coverage or valid mixed fallback.

**Entry points:** `rayquery.rs::analyze`, `analyze_bvh32_structure`,
`analyze_bvh64_structure`, `finalize_candidate`, `classify_live_outs`,
`Lower::emit_ray_query`; `hwrt.rs::lift_class`, `requested`; `intersect.rs::bvh_miss`.

**Work:** capture hot unlifted shapes and `LEILA_HW_RT_WHY=2` refusal reasons;
extend proven traversal recognition one shape at a time. Current hardware mode
suppresses the console BVH builder; unlifted operations can synthesize misses or
an occluder. Removing that shortcut alone does not supply valid fallback data.
Either prove complete coverage for the workload or maintain synchronized native
and software acceleration structures until valid fallback is unnecessary.

**Accept:** hit/miss, distance, primitive/instance IDs, barycentrics, transforms,
masks, culling, non-opaque/alpha callbacks, dynamic updates and refits match; BLAS,
TLAS and geometry lifetimes remain ordered. Retain full/partial/unlifted dispatch
and missing-TLAS counts beside timings. Missing shadows/geometry or fewer rays
cannot be presented as equal-quality speedup. Software traversal is fallback only
when its structures actually exist and are current.

### FG-01 — Close remaining synchronization and input-content lifetime gaps

**Current status:** Implemented candidate; native open. Actual input owners, lock order, failure quarantine, erased-list rejection and SR outcome/history propagation are integrated. Provider errors after partial mutation and calls that never return still need separate recovery proof.

**Entry points:** `streamline/fsr.rs::before_present`, `retire`, `generate`,
`drop_swap_chain`; `streamline.rs` input association, `hudless_texture`,
`hudless_for`, snapshot pool; `Presenter::show`, `show_published`, `present_aside`.

**Work:** audit all direct/published/worker paths under one documented context
serialization rule. The stale-context path still deserves lock-order review.
Never wait for a worker while holding a mutex the worker needs. Associate color,
depth, motion, jitter, reset, dimensions and time with one input/presentation frame.
Object/COM retention does not prevent aliased contents being overwritten.

**Accept:** failure injection, movie entry/exit, rendered camera cuts, missing
inputs, repeated/skipped presents, resize, toggle and teardown preserve both
object lifetime and pixel contents. Missing/mismatched input presents normally
with history reset. No false claim that every cutscene is a detected movie plane.

### FG-02 — Enable provider async work with a completed reuse protocol

**Current status:** Implemented startup opt-in. LEILA_FSR_ASYNC=1 sets both context support and active-frame permission, includes mode in context identity and uses bounded retained inputs. Default remains synchronous; actual overlap and net benefit are unmeasured.

**Prerequisite:** FG-01. **Entry points:** `fsr.rs::create_flags`, `create_context`,
`before_present`, `generate` and provider proxy presentation. Add both matching
creation support and configuration permission, include mode in context identity,
and preserve the implemented startup opt-in. Keep the existing provider-owned queues.

Replace bare modulo-two HUD-less reuse with frame-associated slots and verified
completion conditions. Protect the direct two-plane scene source too. Keep depth
and motion unchanged until Prepare's GPU reads finish. A direct queue fence is
not automatically proof that the interpolation queue finished. Slot exhaustion
must wait or fall back safely; never overwrite a busy slot.

**Accept:** correct bounded lifetimes through all transitions, observed queue
overlap and improved rendered/display pacing after subtracting added snapshots,
waits and contention. Measure synchronous versus asynchronous FG with equal
provider and scene work. Synchronous FG remains default if overlap loses. The
default synchronous setting is specific to FG scheduling, not proof that all
engine asynchronous work is disabled.

### FG-03 — Build an FSR-specific execution and display-accounting fixture

**Current status:** Fixture implemented; native execution/display evidence open. The current FSR fixture has controlled content, explicit provider selection, correctness and overlap modes. API success alone is not generated-image or physical-display validation.

**Entry points:** `streamline/probe/fg.rs`, provider selection, existing host
dispatch/presentation fixtures. The earlier DLSS-only probe disabled FSR and
settled each frame. The integrated FSR fixture separates correctness from overlap
mode; neither mode has yet established target-machine acceptance.

**Work:** deterministic moving geometry plus valid depth/motion, sharp HUD,
disocclusion and controlled cuts; provider/version/hash logging; transitions,
slot exhaustion and error injection. Keep correctness/readback mode separate from
overlap mode, which removes unconditional steady-state drains. Reconcile real
frames, interpolation dispatches and actual presentation observations.

**Accept:** unsupported providers report unavailable; successful API dispatch
is not substituted for correct generated images or displayed cadence. Capture
both ordinary and generated-frame evidence where the API/tool permits it.

### HLE-01 — Replace measured hot API/shim work through existing imports

**Current status:** Partial. Immutable export indexing and DirectStorage scratch/accounting/replay/write-notice improvements are integrated. A measured hot runtime export replacement, shared CPU admission and completion-driven I/O remain open.

**Entry points:** `leila-hle/src/registry.rs::HleModule::serves`, `lookup`,
`modules::all`; `modules/files.rs::translate`, `CreateFileW`, file read paths;
`modules/dstorage.rs`, `modules/xmem.rs`; FidelityFX's existing `Interpose::resolve`
and `wrap` as a concrete example of an import-bound replacement.

**Work:** use sampled call counts and self/wait time to select one genuinely hot
export or API sequence. Implement an optimized native shim at the existing
resolution boundary or a versioned DLL with the exact ABI. Batch only operations
whose ordering/visibility permits it; use existing asynchronous I/O/decompression
facilities where compatible. Cache immutable lookups, not stateful results.

**Contract/tests:** calling convention, struct sizes/alignment, pointer lifetime,
thread safety, TLS/last-error, handles/refcounts, cancellation/completion ordering,
exception behavior and error codes. Differential replay with malformed/boundary
inputs and concurrent calls must match the required semantics. Keep the existing
implementation as fallback for unknown variants. A large replacement DLL is not
inherently faster; measure the removed work and new critical path.

### MOD-01 — Establish a build-keyed patch and replacement manifest

**Current status:** Partial infrastructure implemented. Exact-build manifests enforce hashes, dependencies, conflicts, non-executable data edits/rollback, declared DLL/shader payloads and bounded provenance. Arbitrary instruction hooks remain explicitly unsupported; native title acceptance is open.

The guarded manifest infrastructure is implemented. Its non-executable edits
and declared payload contracts do not provide arbitrary instruction hooks or
prove a title replacement is correct. The same x86-64 CPU ISA does not erase
console ABI, graphics, memory, synchronization or OS differences.

**Work:** record title executable/module hashes, section identities and exact
expected bytes or shader/container digests. A patch declares purpose, preconditions,
replacement, dependencies, reversible original and verification. Refuse mismatched
builds and ambiguous sites. RAGE prior art generates hypotheses; it does not prove
this build's object layouts, job graph or ownership rules.

For a binary hook, verify disassembly boundaries, relocation/trampoline reach,
register/stack ABI, unwind/exception behavior, concurrency and instruction-cache
visibility. For a parameter/data edit, prove type, bounds, lifetime and actual
consumer. Do not scan and patch every superficially matching byte pattern.

**Accept:** unknown builds fail closed, rollback restores exact bytes and targeted
tests demonstrate equivalent behavior or explicitly declared intentional changes.
Keep canonical game files intact and stage overrides separately. Continue generic
translator improvements while title-specific payloads and broader contracts are
being validated.

### MOD-02 — Replace captured expensive shaders under complete contracts

**Current status:** Partial. Full-key shader replacement registry, structural/binding/container contracts and Windows DXIL validation exist. No captured hot title-resource fixture, optimized kernel or demonstrated behavior/performance parity is supplied.

**Entry points:** `pipeline.rs::Shader::translated`, `emit::translate`,
`emit_program_plain` and translated pipeline resource metadata.

**Work:** a registry keyed by full shader digest, stage, specialization and
replacement version. Preserve root bindings, resource formats, thread dimensions,
outputs, atomics/barriers, wave assumptions and precision. Begin with a pure
compute kernel whose input/output buffers can be captured. Compare full buffers
and guard regions before replacing temporal/derivative/blend-heavy passes.

**Accept:** matched output and side effects plus faster driver execution on hot
captured cases. Cache replacement identity. Unknown hashes/contracts use the
general translator. This can replace an inefficient algorithm without rebuilding
the whole engine, but its interface cannot be inferred from the game title alone.

### MOD-03 — Add read-only asset overlays and host-ready immutable caches

**Current status:** Partial. Exact-hash/equal-length read-only outer-file overlays retain replacement handles and ordinary fallback. Internal RPF9 resources, conversion support and a persistent host-ready immutable cache remain open.

**Entry points:** existing file mounts/translation in `modules/files.rs` and
actual captured archive/resource consumers; texture conversion identities.

**Work:** establish versioned overlay precedence and original fallback without
rewriting canonical archives. Key cached host-ready assets by content, layout,
conversion version and relevant host capabilities. Exclude dynamic/aliased data
until ownership is proven. Distinguish format-preserving conversion from intentional
LOD, texture, crowd or lighting quality changes in the manifest and benchmark.

**Accept:** identical resource content for equivalent conversion, bounded cache,
correct invalidation on asset/build change and no repeated full-content hashing
on the frame path. Asset and RAGE-specific layout support is a task to implement,
not supplied by the implemented outer-file overlay alone.

### SHADER-03 — Prove wave32 eligibility and choose measured crossovers

**Current status:** Open new promotion/crossover engineering. Existing wave rules remain; no new wave32 claim follows from RDNA3 capability alone. Native-half lane/cached-value hazards and driver resource/timing evidence are still required.

**Entry points:** `emit/mod.rs::emit_strict`, `shares_lanes`,
`safe_single_wave_widen`, `loops_wave`; `lower.rs::wave_wide`, `exchange_storage`.
The translator already leaves wave size unspecified where allowed. Do not force
the wave32-only-host emulation path on RDNA3 and assume it is cheaper.

**Work:** prove no necessary cross-half ballot/mask/shuffle/reduction/LDS dependency;
test negative cases with divergence and lane masks used as ordinary data. Compare
ISA, VGPR/LDS, spills and timings. Extend measured whole/partial/GPU-detile crossover
policies only after their dataflow contracts hold. **Fallback:** original wave and
full conversion paths for unproven or slower cases.

## Commands for focused correctness gates

Run engine commands from the resolved candidate source, with Rust 1.98.1. They do
not require a game dump; the GPU tests require Windows and a supported device.

```powershell
cargo test --locked -p leila-formats --lib
cargo test --locked -p leila-shader --lib -- --skip oracle64::legacy_mul_forms_are_exact
cargo test --locked -p leila-shader --lib emit::lower::tests -- --nocapture --test-threads=1
cargo test --locked -p leila-shader --lib native_bitfield_intrinsics_match_boundary_cases -- --nocapture --test-threads=1
cargo test --locked -p leila-shader --lib packed_integer_wrapping_matches_signed_reference -- --nocapture --test-threads=1
cargo test --locked -p leila-shader --lib mul_hi_intrinsics_match_integer_products -- --nocapture --test-threads=1
rustc --edition=2024 --test tests/fixtures/fsr-lifecycle.rs -o fsr-lifecycle-tests.exe
.\fsr-lifecycle-tests.exe
rustc --edition=2024 --test tests/fixtures/fence-wait.rs -o fence-wait-tests.exe
.\fence-wait-tests.exe
```

A WARP-only pass is not Radeon validation. Require hardware completion in the
test output; Linux compiles those GPU modules out. The intentionally filtered
legacy floating-point oracle is unchanged by the integer patch and is not counted
as passed. Existing ignored tests remain explicitly reported.

From the repository root, check the supplied tools without the game:

```powershell
pwsh -NoProfile -File .\performance-kit\Test-Analysis.ps1
pwsh -NoProfile -File .\performance-kit\Collect-Leila-Stall.ps1 -SelfTest
cargo test --manifest-path .\launcher\src-tauri\Cargo.toml runtime_control::tests -- --nocapture
```

The launcher Cargo command requires the launcher's normal Tauri/build dependencies;
use the repository's launcher build prerequisites. Its portable helper was tested
standalone on Linux, where the Windows process-enumeration adapter is compiled
out. Do not run that same dependency-free rustc invocation on Windows and assume
it supplies the external Windows crate. Windows library/API integration must
compile through the normal project build. State-machine tests do not establish
every production call site or all Windows API behavior.

## Completion report for each implementation batch

Deliver the actual code and a runnable candidate, the ordered patch manifest,
source/binary/provider identities, meaningful test results and raw evidence.
Record each task as implemented, locally validated, Windows validated, measured
on target, or blocked with the exact missing input. Do not combine those states.

Report rendered-frame intervals, long-frame tails, compilation/dropped-work
counts, memory and GPU/CPU critical-path changes with the same scene and effects.
Report physical display/FG results separately. Verify texture/lighting/geometry,
HUD, animation, input responsiveness and the reported crash transition. A result
that meets a timing target by dropping necessary work is not accepted as equivalent.

The defensible estimate for a new change is measured limiting milliseconds
removed, including its added costs. No source-only audit establishes an extra
30 FPS, and no amount of unrelated optimization removes a remaining critical
dependency. Continue implementing the concrete tasks above while progressively
replacing hypotheses with target-machine evidence.
