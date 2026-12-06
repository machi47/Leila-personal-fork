# Implementation round 2: what is present, what still needs proof

This round adds working changes to compilation sharing, texture preparation,
software-BVH address lowering, frame-generation ownership, and automatic evidence.
It also establishes an exact-build modification path for data, title DLLs,
translated shaders, and read-only asset overlays. These are source implementations
with portable correctness and compilation evidence. They are **not measured
gameplay speedups**, and the reported cutscene-skip crash has not been reproduced
or shown repaired on the user's computer.

The target remains the Ryzen 7 7800X3D, RX 7900 XT **20 GB**, 64 GB RAM, Series X
profile, and 3840x2160 output. The intended performance result is 60 rendered
frames per second, with optional 2x frame generation. Host presents, title-present
deltas, interpolation dispatches, and physically displayed frames remain separate
measurements. The candidate does not establish any of those target rates.

## Source and evidence convention

The 22 ticket IDs below come from
[WINDOWS-PERFORMANCE-HANDOFF.md](../WINDOWS-PERFORMANCE-HANDOFF.md). This report
updates their implementation state; older statements there that the modification
layer does not exist, that selective source/upload work is entirely absent, or
that all FSR async prerequisites remain unimplemented are historical.

These 22 formal tickets are a subset of the broader Space/history checklist,
which also contains earlier prior-art and implementation items. This matrix is
not a claim that the entire Page or every earlier checklist item is covered or
complete. Preserve the separate historical-item crosswalk and its open states.
The subsequent integration implements concrete parts of those earlier items: streaming scratch/remap/coverage/accounting, native SR outcome propagation, settings ownership, exact placed-view overlap queries, and synchronous direct-SRV descriptor handshakes. Their full scope and remaining work are recorded in [the 109-item crosswalk](SPACE-CHECKLIST-CROSSWALK.md).

Engine source anchors refer to the **resolved engine after the complete ordered
patch series**, not the unpatched `engine/base-d` input. The detailed component
reports in that engine are `docs/phase2-shader.md`, `docs/phase2-texture.md`, and
`docs/phase2-fg.md`. Root source anchors beginning `launcher/` refer to the fork
itself. Use [performance-provenance.json](../performance-provenance.json) for the
final ordered patch inventory and source identity, and
[VALIDATION.md](../VALIDATION.md) for final integrated commands, results, explicit
skips, and native-execution status. This document deliberately does not freeze an
intermediate patch count, executable hash, or total test count.

**Implemented / native gate** means code and focused local checks exist, with
Windows/device/game acceptance still required. **Partial** identifies the exact
implemented subset and the remaining work. **Unimplemented** means analysis or
an existing fallback exists, but the requested new path is not provided. A
passing Windows target check compiles code; it does not execute D3D12, FidelityFX,
the game, or the Radeon driver.

## All 22 handoff tickets

| Ticket | Current state | Concrete implementation in this candidate | Remaining work or acceptance |
| --- | --- | --- | --- |
| **CAP-01** Automatic capture | **Implemented / native gate** | Normal launcher Play starts bounded frame, log, and process recording. Exit, crash, Stop, and eligible restart recovery produce a capped report. The report now also includes bounded phase state and modification identity when present. | Exercise normal exit, the reported crash, Stop during a hang, launcher termination/restart, PID reuse/uncertainty, and long-run rotation on Windows. Verify one readable archive, retained recent evidence, and actual capture overhead. |
| **P0-01** Native validation | **Partial; native gate open** | Portable regression/fault suites and Windows target compilation cover the implemented code. A dedicated native FSR fixture and explicit texture/write-watch/GPU checks are available. | Require the current candidate release/link result and execute native tests, including RX 7900 XT shader parity and the exact cutscene transition. Neither compilation nor WARP-only execution establishes Radeon or gameplay acceptance. |
| **P0-02** Stall attribution | **Partial** | Fixed-size per-thread phase snapshots cover residency, settle/relay/readback, pipeline building, FSR API wait/create/configure/prepare/callback/drain/retirement, native SR dispatch, and Present. Snapshots continue independently of new frame rows. Actual query retirement and bounded sampled pipeline reports improve GPU evidence. | A phase is not a call stack or a calibrated cross-queue GPU timeline. Native stack/ETW/DRED correlation, complete submission dependency reconstruction, and profiling overhead remain open. |
| **TEX-01** Atomic dirty-part selection | **Implemented opt-in / native gate** | One transaction projects the existing 4 KiB write journal and its epoch for each independent observer. Missing fine history becomes a full 64 KiB page; dirty CPU mip/slice selection keeps conservative tail coverage. | Execute the real Windows write-watch regression and remap/alias/concurrent-write stress. First use, unknown layout, volume, on-demand and GPU-detile paths retain full refresh. |
| **TEX-02** Selective source copies | **Implemented opt-in / native gate** | Conservative source spans are clipped, merged, and copied at original offsets. Dense/fragmented plans use full copy; a mapping race triggers a full recopy before full detile. Actual requested bytes and fallback reasons are counted. | Validate native sparse/mapped memory behavior and measure copy plus detile cost. The tested XOR span geometry is not permission to bypass runtime staging/ownership gates. |
| **TEX-03** Immutable selective uploads | **Partial; supported CPU-prelude path implemented** | Per-claim resource/refresh/submission identity and an initialization ledger produce an immutable selected-output snapshot retained by the consuming command list. Live snapshot allocations are bounded. Empty initialized updates can record no copies. | Run complete GPU readback parity. Ordinary early-recorded uploads, GPU detile, on-demand storage, ambiguous arrays, address-created and potentially aliased views remain full paths. Snapshot CPU cost and retained memory must be included in timing. |
| **TEX-04** Incremental GPU detile | **Unimplemented** | The existing full GPU-detile path remains. The CPU-only prelude fix avoids creating the GPU detiler for unrelated CPU work. | Version raw input, mask/tables, output initialization, and last-use completion before filtering GPU jobs. Repeated/discarded submissions and older consumers need native readback tests. |
| **MEM-01** Local mapping validity | **Partial; bounded local observations implemented** | The existing range-lock registry now supports bounded interval invalidation history, disjoint-change preservation, overlap/active-writer rejection, and lost-history/global fallback. Free/remap/alias callbacks participate. | This is not a replacement backing allocator or a complete CPU/GPU version registry. Native free/reuse/alias concurrency remains a gate; precision depends on existing range declarations rather than global `ALL` invalidations. |
| **MEM-02** GPU version forwarding | **Partial; copy-command joining only** | Adjacent readback copies with the same source owner and contiguous source/destination ranges can be joined. Original merge pieces, byte coverage, order, checks and waits remain. | Actual first-CPU-consumer detection, GPU-to-GPU version forwarding, deferred readback, and eliminating dependency round trips remain unimplemented. Fewer copy commands do not prove less copied data or less wait time. |
| **PSO-01** Share identical compilation | **Implemented / native gate** | Bounded weak pending-PSO interning extends sharing beyond prefetch-known keys. Concurrent shader conversion uses bounded single-flight publication, shared success/error, and panic wakeup. Full shader/stage/mask/graphics/settings identities prevent unsafe sharing. | Native cold-miss concurrency, driver error/retry behavior, compile-memory pressure, draw completeness and actual duplicate savings still need execution. Sharing does not repair every permanently failed shader or replace existing transient-memory handling. |
| **PSO-02** Demand scheduling | **Partial** | Speculative sibling queue admission is bounded. Old requested work gets an age boost within its queue; promotion starts its requested timestamp. Existing screen/compute priorities and compile-memory permits remain. | No learned route-demand preloader exists. The age threshold is not a global maximum wait: screen/blocked priorities still precede the requested queue. Measure first-use tails, missing work, cold/warm behavior and background contention. |
| **SHADER-01** Integer validation and hot shaders | **Partial; new lowering and sampling implemented** | Existing native BFE/packed-integer work now has explicit cache keys. Software-BVH address construction uses exact u32 limbs. Ten translation-mode scopes restore on unwind. Bounded automatic GPU samples identify observed hot pipeline hashes. | Execute native integer/BVH readback gates and inspect Radeon ISA/registers/spills. Automatic samples do not contain full replay inputs or establish exclusive per-pass/frame cost; a joined hot-shader census remains additional work. |
| **SHADER-02** Native-half chains | **Unimplemented; eligibility audited** | Required type/feature emission, capability checks, rounding/denormal/NaN/signed-zero and packed-source issues are documented. The existing f32-expanded path is preserved. | Implement Half serialization/metadata and only proven chains; exhaust unary encodings, test binary/FMA/mode joins, and require hardware output and temporal-image parity. RDNA3 capability alone is insufficient. |
| **RT-01** Faithful hardware traversal | **Partial software prerequisite; hardware coverage unfinished** | Exact software node-address arithmetic is reduced without changing box/triangle math, ray counts, builder selection, or recognition coverage. | Hardware traversal still needs complete observed shape coverage or valid synchronized software/native structures for mixed dispatches. Hit fields, callbacks, masks, refits and lifetimes need parity. Missing intersections cannot count as optimization. |
| **FG-01** Frame/input lifetime | **Implemented candidate / native gate** | One context API guard, documented lock order, immutable depth/motion ownership, matched HUD/color association, bounded frame slots, conservative failed-Present quarantine, and checked retirement protect input contents. A recovered-empty command-list Close now aborts Execute/Present instead of presenting configured FSR work whose Prepare was erased. | Execute real provider transitions, missing/repeated input, camera cuts, resize, cutscene skip and error cases. A foreign call that never returns remains unbounded; conservative ownership is not a native hang cure. |
| **FG-02** Provider async mode | **Implemented startup opt-in / native gate** | `LEILA_FSR_ASYNC=1` requests both creation support and per-frame async permission. Context identity includes flags, immutable owners survive interpolation use, and slot exhaustion falls back safely. Provider-owned queues remain in use. | Default remains synchronous. Native queue overlap, image correctness, copy cost, contention and displayed pacing must establish whether async wins. No separate custom compute scheduler was added. |
| **FG-03** FSR-specific fixture | **Partial; executable fixture implemented** | The FSR path of `upscaler-check --validate-framegen` supplies controlled moving content, depth/motion and HUD, explicit provider identity, transitions, and separate correctness/overlap modes. It refuses unavailable/ordinary-only results. | Run the actual DLL/device. API counters and accepted Presents are not generated-image correctness or physical scan-out. Combined title upscaling and native fault injection inside the foreign DLL are not covered by the fixture. |
| **HLE-01** Hot shim work | **Partial; immutable lookup improvement implemented** | Import resolution now uses an immutable export-name index while retaining registry precedence, symbol case sensitivity, DLL matching and fallback behavior. The modification loader can select declared title DLL replacements. | No measured hot runtime export has been replaced by a new optimized implementation. Sample self/wait time first, then test its complete ABI, state, errors, completion and cancellation behavior. |
| **MOD-01** Exact-build modifications | **Partial; data/payload infrastructure implemented** | A strict build-keyed manifest validates title, section, source and payload hashes. Transactional equal-length data patches have exact-byte checks and rollback receipts; title DLL/shader/asset payloads are connected to runtime use. | Executable sections are intentionally refused. Instruction-aware detours, relocation/unwind analysis and general binary hooks remain unimplemented. A verification text field is not an executed equivalence test. |
| **MOD-02** Expensive shader replacements | **Partial; registry and structural guard implemented** | Full source/variant keys, translated-baseline digest, VSH1 payload hash, host-binding equality, unchanged non-code container metadata and Windows DXIL validation gate replacement. Unknown/refused candidates use general translation. | No title-specific optimized replacement kernel or captured replay corpus is supplied. Prove complete buffers, side effects, precision and faster driver execution before accepting one. Structural compatibility does not prove algorithmic equivalence. |
| **MOD-03** Asset overlays and caches | **Partial; read-only overlay implemented** | Exact-build, original/replacement-hashed, equal-length files can override eligible read-only opens. Windows replacement leases deny mutation/deletion during the session; incompatible opens retain the original path. | No RAGE archive converter or host-ready immutable asset cache exists. Directory enumeration remains original; broader file semantics, conversion identity and bounded cache invalidation require separate implementation. |
| **SHADER-03** Proven wave32 promotion | **Unimplemented** | Existing wave eligibility and conservative fallback decisions remain unchanged. | Prove cross-half independence for actual hot shaders, retain divergence/mask-as-data negative tests, and compare Radeon ISA/LDS/registers and GPU timing before promotion. |

## What changes during ordinary play

### Evidence survives a missing frame callback

`crates/leila-gpu/src/bench/phases.rs` has a fixed pool of thread-owned slots.
Each scope records phase, event, thread, frame/detail identity and a monotonic
start time. Nested scopes restore their parent, including unwinding. The
recorder checkpoints `phase-state.json` on its existing periodic writer path;
it does not need another host Present to report a thread still inside a phase.
The completed totals are **inclusive CPU wall time** and can overlap each other
and GPU execution. Slot loss and unavailable observations remain explicit.

The capture still uses bounded, nonblocking frame production, recent CSV rings,
first/worst rows, periodic aggregate checkpoints, independently sampled process
state, rotating logs, and a final ZIP hard limit. The phase file and a path-free
`modifications.toml` identity report are known allowlisted inputs. A checkpoint
is not a complete final trace, and archive completeness is separate from frame
coverage. See [AUTOMATIC-DIAGNOSTICS.md](AUTOMATIC-DIAGNOSTICS.md) for the normal
Play/Stop/recovery flow and retained-data semantics.

`cardmeter` now associates queries with the command-list recording and actual
producer queue/fence. It reads resolved data only after confirmed completion;
CPU age and changed timestamp bytes no longer stand in for completion. Closed
lists can execute repeatedly, so their slots stay owned until recording reset
or disposal plus outstanding completion. Repeated executions are coalesced and
counted; overlapping multiple producers and removed-device results are not
invented as valid timings. Existing fences are reused without adding GPU waits.

With automatic diagnostics enabled, bounded pipeline sampling selects roughly
one in 256 binding candidates, capped at 32 spans per host-present index. It
reserves coarse-query capacity, bounds names/buckets, and reports observed hot
hashes through existing logs. Full pipeline/pixel-query flooding and binary
shader dumps are not enabled. Selection/completion/capping bias prevents scaling
these observations into a claimed whole-frame RT or shader cost. The legacy
single-span time cap and queue-frequency treatment remain follow-on work.

The query meter also guards the actual queue Execute/Signal bookkeeping. An
integration review found that reporting under this mutex could therefore stall
submission behind sorting, program-name lookup or a slow log sink. Completed
report payloads are now detached under the meter lock; formatting and logging
run after release. Sampled reporting copies only the selected top names under
the program-name mutex and releases it before logging. This removes a concrete
diagnostics/submission interaction; its native overhead still needs measurement.

### Redundant compilation and CPU-only prelude work

`crates/leila-pipeline/src/shared_work.rs` contains two bounded mechanisms:
weak interning of immutable pending work and single-flight concurrent conversion.
At capacity, an existing key can still join; unrelated required work bypasses
sharing rather than being dropped. Expensive conversion runs outside the map
mutex. A caught panic publishes failure to waiting callers, and translation
mode guards prevent a failed shader from contaminating the next worker task.

The pending key includes complete shader digests, stage/mask, exact graphics
descriptor fields including floating-point bit patterns, translation settings,
and refusal state. Stage is also part of the shader interner key. The host device
is process-wide; this is not a design for retaining objects across device
recreation. Shader variants include linking and settings, and replacement work
includes active pack identity. Existing pipeline libraries, compilation memory
permits and fallback paths remain in place.

Requested-age boosting is deliberately described narrowly: promotion resets
the request timestamp, but screen/blocked priority still comes first. It does
not guarantee every requested pipeline starts within the configured threshold.

An additional integration fix changes `host.rs::record_preludes` to inspect
actual `Staging::is_gpu()` producers. Previously a CPU-only batch could construct
the lazy GPU detiler and serialize because it contained an upload. Distinct
CPU-only lists can now use the existing parallel recorder; actual GPU producers,
small batches and repeated command-list pointers retain serial handling.
`Staging::record_detile` returns before requesting a GPU detiler for CPU staging.
This removes concrete unnecessary work without changing the texture content.

### Texture changes remain individually selectable

The connected selective path observes journal parts, selects subresources,
copies their conservative source spans, retains other CPU outputs, and freezes
selected linear outputs for a particular prelude. Mapping races, unknown
coverage, fresh/replaced destinations and failed admission use full work.
Mutable latest dirty masks are never substituted for an already recorded
consumer's input version. Snapshot allocations have a live byte budget and are
retained by actual list ownership.

The new texture/readback switches default off: `LEILA_TEXTURE_DIRTY_PARTS`,
`LEILA_TEXTURE_SOURCE_SPANS`, `LEILA_TEXTURE_LOCAL_MAPPING`,
`LEILA_TEXTURE_SELECTIVE_UPLOADS`, and `LEILA_READBACK_JOIN`. Their existing
parent paths and ownership restrictions still apply; the component report gives
the exact dependencies. FSR async also remains startup opt-in. Compilation
sharing and the exact u32 BVH address lowering have their own disable switches.
Combining a candidate does not mean silently enabling every experimental path.

Selective upload can introduce CPU reads of write-combined memory and extra
retained versions. CPU copies, GPU copies, initialization, contention and memory
must be measured together. Readback command joining preserves every previous
dependency; it is not GPU version forwarding.

### Shader and frame-generation changes preserve their contracts

The u32 BVH address operation is modulo-2^64 arithmetic using explicit limbs and
carry. Tests compare actual emitted/optimized IR against an independent
reference and translate console BVH32/BVH64 kernels. Box/triangle arithmetic and
the number of rays are unchanged. Existing native bitfield and packed-i16
changes remain separately selectable and now contribute to the GPU cache key.
No native-half chain, wave32 promotion, or complete hardware-RT coverage is
silently enabled by this work.

FSR context operations are serialized with the documented presenter/API/live
lock order. Input records own immutable depth, motion and associated color;
COM retention by itself is not treated as content lifetime. HUD captures match
the upscale already recorded at their capture point or the preceding submitted
input, never a future upscale later in the same list. The provider's previous-
frame completion guarantee releases only the previous admitted frame.
Ambiguous/failed Present outcomes retain owners until verified retirement.

Configure precedes PrepareV2 using one provider frame ID. Failed preparation
must disable generation before ordinary presentation; failed disable keeps the
work deferred. A final integration fix also distinguishes a real successful
command-list Close from recovery to an empty recording. If recovery erased
Prepare, Execute/Present is aborted and provider ownership is quarantined.
Successful closure of an intentionally empty list is not classified as failure.

The FSR path bypasses the separate host presentation worker, keeps the provider's
own scheduler, and removes an old steady-state diagnostic drain. Native async
benefit remains unknown after accounting for snapshot copies and contention.
None of these changes establishes that every cutscene is a movie plane or that
the user's skip failure is fixed.

## Modification infrastructure is now connected to execution

`LEILA_MOD_MANIFEST` explicitly selects one local pack at startup. The `mod-info`
command can print title/section identities, create a template, and verify a pack
without writing canonical title files. Pack loading checks all declared inputs
before installation; the installed pack is immutable for the process. No
automatically discovered game patch or optimized payload is supplied.

| Route | Exact checks and runtime boundary | Scope that remains open |
| --- | --- | --- |
| Prepared-image data patch | Full title BLAKE3; unique named non-executable section and its full digest; exact RVA, equal-length original/replacement bytes, declared preceding dependencies, bounds and non-overlap; check both original and prepared bytes. Apply transactionally before mapping. A receipt can restore exact bytes/identity only while its postcondition still matches. | Executable section patches are refused. No instruction relocation, detour/trampoline generation, unwind reconstruction or arbitrary instruction replacement is implemented. Existing engine patches are separate from this new pack interface. |
| Title DLL replacement | Verified original DLL and replacement payload digests, bare title-module name, declared ABI contract, bounded immutable payload; original digest is rechecked when that module is mapped through the existing title import loader. | A written ABI declaration does not verify calling convention, layouts, TLS, handles, exceptions or behavior. This is not arbitrary system-DLL injection and does not implement a faster replacement body by itself. |
| Translated shader replacement | Full source digest plus complete variant key; digest of the encoded translated baseline; payload digest; VSH1 decoding; exact host resources/root metadata/ray-query contract; same stage/model/version and non-DXIL/HASH container parts; actual Windows DXIL validator before use. | The guard proves structure, not equal pixels, atomics, ordering, precision or performance. Replay and hardware timing are required. Mismatch/refusal retains general translation. Manual `LEILA_SHADER_SAVE` can export baseline contracts; normal capture does not dump shader bodies. |
| Read-only asset overlay | Full title identity, original/replacement content digests, equal length, canonical restricted paths; verified replacement handle pins the file against write/delete on Windows; eligible read-only existing-file opens are redirected. | Original directory enumeration is retained. Incompatible access/share/disposition/flags keep the original path. No archive-format interpreter, title-layout inference or host-ready conversion cache exists. |

Manifest `quality = "equivalent"` records intent; it is not a proof. An intentional
LOD/lighting/crowd/texture change must remain labeled separately from equivalent
conversion. Pack fingerprints and counts enter diagnostics without copying
payload bodies, asset contents or local payload paths into that report.

Relevant implementation sources are `crates/leila-core/src/modpack.rs`,
`crates/leila-loader/src/modifications.rs`, `prepare.rs`, and `windows.rs`,
`crates/leila-shader/src/replacement.rs`,
`crates/leila-gpu/src/shader_cache.rs`,
`crates/leila-hle/src/modules/files.rs`, and `apps/leila/src/{inspect,run}.rs`.

## Validation and remaining decision points

The portable suites exercise actual production helpers: concurrent work sharing
and panic publication; transactional patch/rollback and strict payload identity;
texture selection and poisoned-scratch parity; immutable upload plans and byte
budgets; local range-lock invalidation; copy-command equivalence; shader integer
and BVH address semantics; query ownership across reset/repeated/multi-queue
work; phase snapshot publication; and FSR owner lifetimes and failure handling.
The native fixtures are checked as source, but execution remains its own gate.

Windows target engine/test, launcher, and frontend compilation gates have passed
during this round. Final integration reruns, build/link outcomes and precise test
totals belong in `VALIDATION.md`; changes made after a recorded check require a
new check. Existing ignored tests and the explicitly filtered exhaustive legacy
float oracle are not reported as passes. Linux tests that exclude native PE/OS
or GPU behavior do not substitute for the Windows tests.

No game/GPU run has been completed here. The first target report should determine
which phases actually occupy the critical path, whether requested work is
complete, which hashes justify controlled shader capture, whether selective
copies save time after their ownership cost, and whether provider transitions
complete correctly. The user's screenshots justify those priorities, but the
overlay queue estimate, CPU waits and allocation bars cannot be added into a
recoverable FPS amount. Their exact interpretation remains documented in
[SCREENSHOT-PRIORITIES.md](SCREENSHOT-PRIORITIES.md).

The additional source-grounded implementation queue is
[NEXT-OPTIMIZATIONS.md](NEXT-OPTIMIZATIONS.md). It separates proposed work from
this candidate and gives an acceptance and fallback for each change.

## Further historical-checklist implementation

The full Space review went beyond these 22 formal tickets. The following changes
are also integrated; each component document records its native acceptance limits.

| Area | Implemented behavior | Remaining boundary |
| --- | --- | --- |
| DirectStorage | Reuse initialized scratch without clearing overwritten bytes; keep live capacity charged through owner lifetimes; optional complete staging reservation and decode-once remap replay; report exact successful written prefixes; reject exhausted remap retries instead of returning false success. | New staging/replay modes are opt-in. Synchronous file I/O and separate worker pools remain; this is not completion-driven I/O or a shared CPU scheduler. See [streaming implementation](phase3-dstorage.md). |
| Placed-view overlap | Replace the fixed 256 MiB lookback and temporary overlap vector with an exact immutable-coverage index under the existing registry lock. Unknown coverage remains conservative. | This retains the existing append-only resource registry. It is not reclamation, a backing-generation allocator, or a general alias-lifetime protocol. See [coverage implementation](phase2-alias-coverage.md). |
| Late descriptor writes | Ordered read/write handshake and retained owner for same-frame direct read-only buffer SRVs written by synchronous title APIs; corresponding refreshes enter preparation; repeated submission replaces its prefix. | Background raw heap writes, UAV/CBV semantics and arbitrary cross-frame closed-list reuse remain open. Referenced slots retain the existing no-edit-while-submitted contract. See [descriptor repair](late-table-write-handshake.md). |
| Native SR | Distinguish queued, recorded, fallback, failed and discarded work; invalidate stale FG inputs; preserve history reset across concurrent invalidation; retain every list's SR context; fence-own fallback descriptors. | A provider error after partial recording has no invented same-list rollback. Base output can be stale/partial until successful recovery. See [SR and settings](phase3-settings-and-upscale.md). |
| Settings and overlays | Preserve external shader quarantines and explicitly saved F1 controls across restarts. Report actual SR provider/render samples, queue-estimate semantics and requested FG multiplier. Launcher emits explicit owned RT state. | Actual provider/game transitions remain native gates. No displayed FPS is inferred from a multiplier. |
| Failed-list evidence | Release counters record failed Close and empty recovery. The analyzer retains all intervals and rejects an apparent equivalent-work speedup if rendering was erased. | Counters do not reconstruct the erased draw count or replace image review. Older captures with absent columns stay unknown. |

The Windows scheduling fixture now injects driver policy into the actual pending
work constructor, so CPU age/promotion tests do not initialize a production GPU.
Production exclusions are unchanged. The preceding 42-patch CI failure and the
fix are recorded in [the fixture diagnosis](phase-two-native-queue-fixture.md);
only a successful rerun establishes native acceptance.
