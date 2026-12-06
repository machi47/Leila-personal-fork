# Leila V2: performance audit for 4K output on RX 7900 XT

## Decision

Leila is a useful starting point for this work. The strongest opportunities found
are reducing whole-resource texture refreshes, removing avoidable CPU/GPU round
trips, and improving the representation of hot translated shaders. These are
specific mechanisms visible in the source. Their contribution to a live frame
has not yet been measured on the target machine.

The supplied changes already eliminate redundant texture-address preparation and
improve exact integer shader lowering. They are experimental source changes with
portable correctness tests and isolated measurements. They are not a demonstrated
10–20 FPS improvement or a verified 60-rendered/120-displayed build.

Source baseline: [tshadofr/Leila, commit
82424d15e4933df258169c953ff1a9598ddd549a](https://github.com/tshadofr/Leila/tree/82424d15e4933df258169c953ff1a9598ddd549a),
including all 20 upstream engine patches. The local resolved-engine baseline is
tagged `leila-v2-baseline`. Exact patch hashes are in
`performance-provenance.json`.

Target: Ryzen 7 7800X3D, RX 7900 XT 20 GB, 64 GB RAM, Windows 11. Desired display
mode: 3840×2160 output, FSR Quality, 60 real rendered frames per second and one
generated frame between each real frame. AMD's documented Quality ratio is 1.5×
per axis, giving 2560×1440 internal rendering at this output resolution. Runtime
logs must confirm the provider and actual dimensions selected by this build.
[AMD FSR integration guide, Quality modes](https://gpuopen.com/download/FidelityFX_Super_Resolution_3-1_Release-Overview_and_Integration.pdf)

## Ranked architectural candidates

The ranking below prioritizes a useful first capture of the current RT-disabled
configuration. Ray-tracing correctness moves up the list if faithful RT becomes
a required image-quality target. Source anchors refer to functions in the resolved
engine; links point to the corresponding vendored source.

| Priority | Concrete source finding | Proposed change | Evidence that would justify the work |
|---|---|---|---|
| 1 | A changed watched page can trigger a full texture copy and detile | Propagate dirty ranges into mip/slice or tile-region refreshes, preserving aliasing and ownership | Large refresh/upload bytes relative to genuinely changed bytes; critical-path refresh time |
| 2 | Some readback paths detect changes, submit a second copy, then wait again | Retain GPU ownership; forward to GPU consumers; defer and combine reads until a CPU consumer needs the bytes | Reason-specific synchronous waits and GPU idle gaps on the limiting frame path |
| 3 | Packed half arithmetic is expanded into unpacked f32 operations and conversions | Add a semantically correct native-half IR/lowering path across whole arithmetic chains | Hot shader ISA dominated by conversions, excess arithmetic, VGPR pressure or spills |
| 4 | Native ray tracing only lifts recognized traversals and substitutes outcomes elsewhere | Complete traversal coverage or maintain valid dual acceleration structures with a real fallback | Measured software traversal/build cost under a defined RT-on fidelity target |
| Supporting | Repeated XOR-address preparation and redundant integer shader operations | Implemented bounded immutable cache and exact integer simplifications | Isolated tests and microbenchmarks supplied; live frame impact still unknown |

### 1. Whole-texture work after a small write

In [watch.rs](https://github.com/tshadofr/Leila/blob/82424d15e4933df258169c953ff1a9598ddd549a/engine/base-d/crates/leila-gpu/src/watch.rs),
the tracking unit `PAGE` is 64 KiB. `writes_since` reduces changes in a resource
range to one boolean. The actual write-watch branch of
[`texture.rs::refresh_timed`](https://github.com/tshadofr/Leila/blob/82424d15e4933df258169c953ff1a9598ddd549a/engine/base-d/crates/leila-gpu/src/texture.rs)
copies the whole `self.read` range and invokes `detile` when a refresh is required.
That branch has no content-digest comparison. `detile` either supplies the full
tiled allocation to the GPU detiler or walks the retained CPU mip/slice footprints.

The resulting amplification is the offender: a small relevant write, or an
unrelated write sharing a tracking page, can cause much more work. This does not
mean every texture is copied each frame. Immutable-resource handling, unchanged
write epochs, guarded-memory checks, staggered validation and accelerated hashing
already avoid a great deal of work.

The next design should retain a conservative dirty-range set together with the
backing allocation identity and mapping generation. Map dirty ranges to affected
subresources; use a finer tiled-region update only when it is safe and worthwhile.
Small mip tails and aliased views need special care. When coarse tracking creates
false positives, compare content from a consistent snapshot before regeneration.
Hashing every entire resource on every write would introduce another full scan;
the comparison must be justified by the saved work.

A useful metric is amplification: bytes copied/detiled/uploaded divided by bytes
whose values actually changed. A high ratio alone does not prove high frame cost,
so correlate it with `tex_refresh_ms`, `tex_refresh_read_mb`, upload volume and the
CPU/GPU timeline. Additional fine-grained changed-byte counters would be needed;
the existing CSV cannot supply all of them. Some diagnostic counters also require
the engine's diagnostics feature.

Correctness tests should compare incremental and existing full refresh against
the same input snapshot. Cover shared 64 KiB pages, remapping, overlapping views,
packed mip tails, BC formats, array/volume slices and interleaved CPU/GPU writes.
Compare the complete resulting resource, including regions that should stay intact.

### 2. Detect → fetch → wait readbacks

[`host.rs::card_back`](https://github.com/tshadofr/Leila/blob/82424d15e4933df258169c953ff1a9598ddd549a/engine/base-d/crates/leila-gpu/src/host.rs)
already uses a GPU difference bitmap and gathers changed pieces. It then records
copies for those pieces, executes another command list, signals its fence and
waits before merging into CPU-visible memory. The non-relay `Host::settle` can
first wait for earlier GPU work and then enter this path, creating a second wait.

The opportunity is to remove an unnecessary round trip or move it outside the
critical dependency chain. A subsequent GPU consumer can often use a resident
GPU version if resource identity, aliasing and visibility are known. A genuine
CPU consumer still needs correct synchronization. Completion should be scheduled
at the latest safe dependency point, and compatible readbacks can be combined.

This needs an ownership/dependency model: which version exists on CPU or GPU,
which byte range is valid, what event completes a write, and which consumer first
needs it. Existing `relay_exact`, `beside` and `card_steps` already solve parts of
this problem. The next change should address residual cases revealed by
`WHY_READ`/`WHY_STALE`, `card_sync_ms`, `copyback_ms`, `waited_card_ms` and timeline
gaps. Deleting waits without a proven replacement dependency is a corruption bug.

This is a credible multi-millisecond candidate if captures reveal serialized
round trips. The code alone supplies no measured duration for them on this PC.

### 3. Native packed FP16

[`lower.rs::packed16`](https://github.com/tshadofr/Leila/blob/82424d15e4933df258169c953ff1a9598ddd549a/engine/base-d/crates/leila-shader/src/emit/lower.rs)
extracts packed half values, converts them to f32, performs separate f32 operations,
converts back and repacks. The shader IR's
[`TypeDef`](https://github.com/tshadofr/Leila/blob/82424d15e4933df258169c953ff1a9598ddd549a/engine/base-d/crates/leila-shader/src/emit/bitcode.rs)
has no half floating type. An explicit round-to-nearest helper can further expand
conversion work.

The promising implementation is to retain half or packed-half values through
compatible chains and unpack only where consumers require it. Add correct DXIL
types and capability metadata, then preserve console operand selection, rounding,
denormals, NaNs, signed zero and fused-operation behavior. Native half rounding
can differ from f32 intermediates rounded at different points.

First identify hot translated shaders and inspect driver ISA. If the driver
already recovers native operations, source-level simplification may save little
execution time. If conversion chains create expensive live ranges or spills,
the benefit can exceed the raw instruction-count change. RGP and RGA are the
appropriate tools for that distinction. AMD's guidance also explains why more
occupancy or a smaller wave size alone does not establish greater throughput.
[RDNA guide](https://gpuopen.com/learn/rdna-performance-guide/)

### 4. Complete native RT with equivalent results

The software intersection path expands BVH box and triangle tests into shader
arithmetic. Recognized compute traversal loops can be lifted to native ray queries,
which offers substantial algorithmic headroom if full software traversal is hot.

However, the current native path is incomplete. `hwrt.rs::requested` disables
the title's console BVH builder in hardware mode; unlifted operations can return
misses, and one shadow path can synthesize an occluder. Removing that shortcut
would not restore software traversal because its structures may never have been
built. Existing reports already distinguish fully lifted, partly lifted and
unlifted shaders and dispatches.

A complete implementation needs either full supported traversal coverage or
both valid structure representations with an actual fallback. BLAS/TLAS geometry,
instance transforms, masks, update lifetimes and custom shader behavior need
validation. Default RT-disabled performance cannot be used to predict the cost
of restoring faithful RT. These changes are not implemented in the supplied patch.

Sources: [hwrt.rs](https://github.com/tshadofr/Leila/blob/82424d15e4933df258169c953ff1a9598ddd549a/engine/base-d/crates/leila-gpu/src/hwrt.rs),
[rayquery.rs](https://github.com/tshadofr/Leila/blob/82424d15e4933df258169c953ff1a9598ddd549a/engine/base-d/crates/leila-shader/src/emit/rayquery.rs),
[intersect.rs](https://github.com/tshadofr/Leila/blob/82424d15e4933df258169c953ff1a9598ddd549a/engine/base-d/crates/leila-shader/src/emit/intersect.rs).

### Supporting the 60-real/120-displayed target

The active FidelityFX configuration in
[`streamline/fsr.rs`](https://github.com/tshadofr/Leila/blob/82424d15e4933df258169c953ff1a9598ddd549a/engine/base-d/crates/leila-gpu/src/streamline/fsr.rs)
sets `allow_async_workloads` to false, and the creation flags omit async workload
support. This is specifically the provider's optical-flow/interpolation scheduling
mode; it does not mean all CPU submission or GPU work is synchronous. The provider
already owns the interpolation/presentation scheduler, which should be retained.

The implementation must enable both SDK flags, protect HUD-less color across the
provider's interpolation queue, keep depth/motion valid through their actual
Prepare consumption, and serialize API ownership across prepare, present, resize
and destruction. A fence on the direct queue alone cannot establish completion
of reads on the provider's compute queue. The existing `id % 2` color pool and
direct scene reference need a proven reuse contract. The current FG probe disables
FSR and waits on every measured frame, so it cannot validate this feature unchanged.

`ASYNC-FG-DESIGN.md` records the exact source anchors, lifetime contract, failed-drain
handling, new FSR fixture, and separate correctness/overlap measurement modes.
The expected benefit is critical-path interpolation work actually overlapped,
less contention, copies and synchronization added by that overlap; it is not a
source-proven FPS increase. This remains an unimplemented design.
[AMD frame generation API](https://gpuopen.com/manuals/fsr_sdk/techniques/frame-interpolation-api/)
and [provider swapchain](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/blob/main/Kits/FidelityFX/docs/techniques/frame-interpolation-swap-chain.md).

### Existing work that should not be proposed as a new fix

The source already has command-list workers (`list/thin.rs`), asynchronous
submission preparation (`queue/behind.rs`), parallel refresh, indexed resource
membership, cached preparation data and a substantial shader optimizer. A claim
that the whole runtime just walks every draw on one thread is too broad for this
baseline. Serial sections can still limit performance, but must be identified.
Likewise, the shader backend already lets the driver choose wave size where
console lane and shared-memory semantics permit it. Forcing every shader to
Wave32 can violate semantics or add split-wave overhead.

## Implemented changes and evidence

### Immutable XOR copy-plan cache

The affected copy loop rebuilt address lookup tables and contiguous-copy run
information for each mip/slice operation. The patch initializes an immutable
`XorCopyPlan` once per complete key, using Rust `OnceLock`. There are 120 possible
keys across console configuration, layout family and element width, consuming
less than 1 MiB total. It does not allocate a separate cache for each texture or
thread. Public mutable layout fields are checked before use; a stale preparation
falls back to the original calculation.

The complete formats library suite passed: **91 passed, 0 failed, 7 existing
ignored**. New byte-exact tests cover all keys, scalar address equations, padding,
tails, arrays, volumes, irregular pitches, stale preparation and concurrent reuse.
No new unsafe code or dependency was introduced.

Paired release benchmarks used the same source and compiler flags on a Linux
Xeon Platinum 8573C, pinned to one logical CPU, in baseline–candidate–candidate–
baseline order. There were 14 samples per revision and case; all checksums matched.

| Isolated copy workload | Median speedup range | Absolute saved time per measured chain |
|---|---:|---:|
| Four tiny RGBA8 tail mips | 37.8–47.8× | 8.2–8.5 microseconds |
| Complete 256² RGBA8 mip chain | 1.54–1.76× | 34–48 microseconds |
| Complete 512² BC7 mip chain | 1.48–1.56× | 32–36 microseconds |
| 32×24×12 RGBA8 volume chain | 1.71–1.84× | 14–17 microseconds |
| Unchanged non-XOR control | 0.93–1.04× | Environmental variation; no intended change |

The large tiny-mip ratio reflects removal of fixed setup work. Initialization,
allocation and checksums were outside the timed region. These are warm-cache CPU
copy results, not gameplay or a 7800X3D benchmark. Standard swizzle copies already
had prepared tables; this patch applies to configured XOR layouts used by title
texture/readback/resource paths. It does not accelerate every streamed texture.
Raw samples and metadata are in `evidence/swizzle/`.

### Exact integer shader lowering

One patch propagates known zero/one bits through integer operations and removes
provably redundant masks, packed fields, shifts and comparisons. A shared
32-node budget bounds each query. Unknown operations and cyclic phi nodes provide
no proof; floating-point arithmetic remains unchanged.

With existing optimization passes active in both versions, a deliberately targeted
i32 fixture falls from **79 to 43 IR instructions** and 1,388 to 1,200 bitcode
bytes. The reduction is specific to that fixture. The 30 optimizer tests pass,
including exhaustive comparison of all 65,536 pairs of 8-bit inputs and seeded
boundary/random tests for wider values.

The second change lowers high-word integer multiplication to DXIL's exact
`IMul`/`UMul` intrinsic. It replaces five IR operations with two and removes an
unnecessary Int64Ops feature requirement. The real decoder/lowering tests cover
six signed, unsigned and 24-bit console operations. Small single-operation DXIL
containers can grow because of the fixed intrinsic/type declaration, even while
their instruction count falls.

The lowering suite passed **31 tests, with 1 pre-existing ignored**. Windows test
code also passed cross-target type checking with the existing `blake3/pure`
feature to avoid the host's missing Microsoft assembler. This does not substitute
for Windows DXIL validation or GPU execution. A Windows hardware/WARP parity gate
is included; it has not run in this environment. Shader fingerprints derive from
the source, so relevant translation cache identity changes automatically.

See `engine` patch 0022 and the included `shader-performance-audit.md` for exact
three-way instruction measurements, test commands and remaining validation.
[Microsoft DXIL specification](https://github.com/microsoft/DirectXShaderCompiler/blob/main/docs/DXIL.rst)

## What prior art usefully contributes

- **FiveM/RAGE streaming work:** typed resources, dependency requests, reference
  lifetimes and priority handling provide concrete hypotheses for locating waste.
  [Public streaming code](https://github.com/citizenfx/fivem/blob/master/code/components/gta-streaming-five/src/PatchStreamingPreparation.cpp)
  is evidence about those implementations, not a guarantee of identical GTA VI
  structures or layouts.
- **vkd3d-proton:** its public history includes descriptor fast paths, heap
  allocation and upload-placement improvements. The transferable idea is to
  optimize resource lifetimes and repeated translation decisions using measured
  workloads. Its implementation cannot be transplanted without matching API and
  memory semantics. [Changelog](https://github.com/HansKristian-Work/vkd3d-proton/blob/master/CHANGELOG.md)
- **Vesper:** its author reports CPU preparation falling from 31.28 to 26.37 ms,
  while a four-scene average moves from 19.11 to 20.53 FPS on different hardware.
  This supports investigating preparation and synchronization, and also shows
  that subsystem milliseconds do not translate directly into headline FPS. The
  inspected repository provides reports/binaries rather than an inspectable
  implementation for those changes; these are unverified author measurements.
  [Project report](https://github.com/monte-alt/vesper)

The best use of RAGE knowledge is to choose testable contracts: what a resource
means, when it changes, which consumer needs it and which precision is required.
A compatible DLL can be valuable when it implements those contracts more
efficiently. Its filename or static relinking alone does not remove GPU
translation, memory coherency or synchronization costs.

CPU instruction-set compatibility is only one boundary. An x86-64 console binary
can already execute ordinary CPU instructions natively while still needing
platform APIs, shaders, graphics commands and memory behavior adapted. Recompiling
that CPU code does not automatically make those other boundaries native. Selective
replacement of proven hot routines can be done within a compatibility runtime.

## What 10–20 more real frames requires

For a 30 FPS baseline, the limiting frame interval is 33.33 ms:

| Desired real FPS | Required interval | Critical-path time to remove |
|---:|---:|---:|
| 35 | 28.57 ms | 4.76 ms |
| 40 | 25.00 ms | 8.33 ms |
| 45 | 22.22 ms | 11.11 ms |
| 50 | 20.00 ms | 13.33 ms |
| 60 | 16.67 ms | 16.67 ms |

These are arithmetic requirements, not estimates of the patches. A hypothetical
9 ms reduction on a 33.33 ms critical path gives about 41.1 FPS only if another
stage does not become limiting. CPU and GPU work overlap; worker totals, copy
timers and waits can overlap one another too. They must not simply be added.

One generated frame per real frame produces approximately 120 displayed frames
only if real cadence remains about 60 with generation enabled, the output path
actually presents the generated frames, and pacing is consistent. FSR/FG work and
resource lifetimes share the frame budget. A 60 FPS run with FG disabled does not
establish 120 displayed FPS after enabling it.

## Capture and implementation sequence

1. Use `performance-kit/Run-Leila-Performance.cmd` with the installed CLI runtime,
   or build separate baseline/candidate runtimes with `scripts/build-performance.ps1`.
   The downloaded portable GUI launcher is not the CLI engine. The kit checks this.
2. Start with the same Series X/4K/FSR Quality profile for both variants. The kit
   defaults to DiagnosticUncapped: PC FSR requested, FG off, and the engine's
   1000 FPS unlocked convention. DiagnosticUncappedFG requests 2× FG at that same
   limit. Baseline60 and Target120 retain the 60 FPS title cap for later pacing
   checks. The engine's `fsr4` selector names its provider path; it does not prove
   which upscaler runs on RDNA3.
3. Warm each engine's separate cache, load the same copied save, and reproduce the
   same route, weather and time of day. Mark a 120-second interval with Ctrl+Alt+F8.
   Compare baseline and candidate in alternating order. Keep cold-cache startup
   results separate from warm gameplay. The kit isolates original data and never
   deletes shader caches.
4. Examine raw host-frame CSV, logs and metadata first. Reject missing rows,
   uncompiled/dropped rendering, incomplete scenes and image regressions as evidence
   of a valid speedup. The analyzer reports means, tails, stalls and telemetry loss.
5. If CPU/GPU boundaries dominate, instrument changed-byte amplification and
   consumer reasons before modifying ownership or region tracking. If GPU work
   dominates, capture hot shaders and barrier/queue behavior using
   [Radeon GPU Profiler](https://gpuopen.com/rgp/).
6. Validate the chosen subsystem against deterministic snapshots, then run whole
   scenes. Input replay alone does not make a streaming multithreaded game
   deterministic. Timing variance requires repeated runs and out-of-sample scenes.
7. Repeat with FG enabled and use an independent presentation trace such as
   [PresentMon](https://github.com/GameTechDev/PresentMon) to assess displayed cadence.
   The kit deliberately does not multiply host FPS by two or certify 60/120 from
   an engine CSV.

The next substantial patch should be selected from the first target-machine
capture. Whole-texture amplification is the most concrete first implementation
candidate if the corresponding refresh work is expensive; avoidable readback
waits take priority if they dominate instead. Native FP16 follows actual shader
hotness. A calendar forecast for a complete 60/120 result is not supported by this
source audit; the small exact changes are already implemented, while the larger
work has explicit measurement and correctness gates.
