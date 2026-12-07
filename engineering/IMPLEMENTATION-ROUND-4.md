# Round 4: streamed title memory, abandoned work, and shader preparation

Updated 7 December 2026. This round adds eight ordered patches to the previously
published 76-patch fork. The resulting engine tree is
`b0823df7f44df05c771124b520a733542162b979`; the complete recipe and hashes are in
[`performance-provenance.json`](../performance-provenance.json). Native build
status and the exact released EXE are recorded in [`VALIDATION.md`](../VALIDATION.md)
and each release's build metadata. Target gameplay has not been measured.

## Connection to the running title

The implementation follows Leila's actual Xbox physical-allocation, DirectStorage,
shader-lowering and D3D12 pipeline paths. RAGE-style streamed pools, reused views,
video-plane aliases and changing scene workloads are relevant consumers of these
paths; an engine-family analogy does not establish their frequency in GTA VI.
No GTA V offsets, guessed structures, unknown executable detours or title-file
edits are introduced. The existing title identity/entry-byte guards remain.

The earlier screenshots show long frame times, a high estimated queue-busy
interval and limited reported VRAM headroom. The overlay's GPU BUSY value is a
queue-empty estimate, not measured GPU-pass execution time. It does not prove
that any one of these source paths accounts for the frame time. The changes below
remove established work and repair established
contracts; the automatic gameplay report must establish which ones dominate on
the 7800X3D / RX 7900 XT.

## Implemented mechanisms

| Source path | Specific previous behavior | Change and eligibility |
| --- | --- | --- |
| `leila-hle/modules/dstorage.rs::cancel_with_tag` | The cancellation export logged the request and allowed all queued reads to finish. | Remove matching pending reads using `(tag & mask) == value`, in that queue only. Running jobs keep ownership; future reads and completion notifications preserve their contract. Default active when the title requests cancellation. |
| `dstorage.rs::into_pages` and `dstorage/transfer.rs::Decoded` | Fragmented destinations already needed a full scratch decode, but each remap attempt discarded and recreated it. | Retain that successful immutable prefix through all landing attempts. Contiguous direct fills retain zero extra staging or copy. Default active for the scatter fallback. |
| `dstorage.rs::Lanes::start` | Optional fitting-lane bypass had no bound; incoming small reads could keep a blocked request waiting. | Allow at most four bypasses before draining. Preserve the allowance across partial drain/alternating winners; clear obsolete ownership after cancellation. Existing fitting-lane switch unchanged. Priority selection also uses one traversal. |
| `dstorage.rs::page_list` | Every 1 ms wait poll allocated another vector for a fixed-size page list. | Reread volatile page entries into the same allocation. Same timeout and page-known checks. Default active. |
| `leila-gpu/inplace.rs` and `inplace/view_index.rs` | Reverse aliases used only section handle/offset, despite recycled handles and existing allocation generations. | Qualify aliases by generation and reject current-section access through an older mapping. Default active. |
| View replacement | Repeated/replaced announcements could duplicate aliases or retain old tail entries. | Idempotent insertion and removal of the complete previous mapping before replacement. Default active. |
| Physical-page storage | A separate vector allocation existed even for a page with one virtual address. | Inline the single address; allocate a vector only for real aliases. One tree per generation-qualified section keeps identity outside each page key. Default active. |
| Sparse queries and write publication | Physical ranges performed per-page lookups; write propagation built temporary vectors. | Visit present range entries and publish all aliases under one read lock without temporary per-page vectors. No `MANY_VIEWS` truncation in the streaming publication path. Default active. |
| `watch.rs` guard opening | A single unaliased block constructed general-purpose work vectors. | Use the locked single-block path without allocation; general unguarding reuses its input slice. Publication ordering and foreign protections remain. Default active. |
| `leila-shader/structure.rs::Bools::vars` | Reachable nodes and variables used growing linear membership scans. | Hashed visitation preserves DFS/first-use order, with small constant/single-variable fast paths. Default active. |
| Path-condition solver | Every fixed-point round reconsidered unchanged blocks. | Revisit consumers whose inputs changed; reuse and correctly reset forgetting scratch. Overflow/loop policies preserved. Default active. |
| `emit/lower/analysis.rs` | Nested postdom rows, repeated scratch allocation and complete CFG rescans. | Flat bitsets, a reusable intersection row and predecessor-driven updates; at most one outstanding work-list entry per block, with rescheduling when dependencies change. Default active. |
| Divergence and convergence queries | Some callers built all branch-region vectors, or recalculated unchanged convergence facts repeatedly. | Fold region unions directly and cache wave/group facts separately within one immutable lowering attempt. New fallback attempts have new caches. Default active. |
| `pipeline/make.rs`, `pipeline/recent.rs` | A newly used, initially unknown PSO could lose its last owner before another equivalent title object was created. | Retain up to 1,024 ready first-use graphics pipelines. Full shader/graphics/settings identity; bounded hot-aware admission; sampled system and DXGI pressure release. Default active only with sufficient headroom and pending sharing enabled. Masked variants also use complete-key adoption. |

The detailed implementation contracts, including source-level boundaries, are in
[streaming](round4-dstorage-materialization.md),
[title memory](phase5-title-memory.md),
[shader analysis](round4-shader-analysis.md), and
[pipeline reuse](round4-pipeline-retention.md).

## Executed portable and component evidence

| Check | Result | Scope |
| --- | --- | --- |
| CPU shader suite | 368 passed, 0 failed, 8 ignored, 1 explicitly filtered | The unchanged exhaustive `legacy_mul_forms_are_exact` oracle was stopped and is not claimed as passing. Seven new differential/deep/malformed/cache-isolation tests passed. |
| Production DirectStorage ownership/coverage fixture | 14 passed | Includes one acquisition and one decode across three fragmented landings, exact successful prefix, failure nonpublication and concurrent capacity ownership. |
| Production physical-view index fixture | 5 passed | Includes 4,000 randomized mapping/remapping operations against an independent model. |
| Production pipeline-retention policy fixture | 6 passed | Identity, ownership, bounded admission/progress, pressure clear and DXGI hysteresis. |
| Release-promotion tests | 13 required | Actual x64 GUI PE validation, exact source/artifact identity, retry and failed-upload behavior; current result is recorded in validation evidence. |

Synthetic component measurements are useful for the work they isolate:

| Workload | Reference | Candidate | Interpretation |
| --- | ---: | ---: | --- |
| Logical 4 GiB physical-view index, 65,536 pages | 76,458 allocations; 7,807 µs median | 10,923 allocations; 5,946 µs median | Nine Linux/system-allocator iterations; removes 65,535 tiny allocations. |
| BDD chain with 8,192 reachable nodes, 20 traversals | 315.548 ms median | 5.644 ms median | Three release-profile repetitions; synthetic membership-scan stress. |
| Reverse-ordered 512-block CFG, 10 postdom analyses | 72.623 ms median | 0.283 ms median | Three release-profile repetitions; deliberately stresses the former scan order. |
| 10,000 initialized convergence-cache queries | — | 11.784 µs median | Cache-query component only. |

The [shader validation receipt](round4-shader-analysis-validation.json) retains
all raw measurements, including the slower candidate repetition, exact commands,
test counts and exclusions. These measurements do not estimate Windows gameplay
FPS or GPU shader execution. Native CPU/DXIL, alias/guard, cancellation/order and
normal release compilation remain required gates for the EXE.

## Delivery and preserved behavior

The downloadable GUI launcher bundles the updated normal runtime and diagnostic
helper. Open the new `leila.exe` with the same Windows account, retain the existing
folders, and use Play. No manual game unpack/rebuild, terminal, separate helper
download or GitHub credential is required. If translation identity changed, the
launcher handles compatible shader preparation automatically.

Saved Series X / 4K output / FSR choices remain. Existing automatic reports are
requested about every 15 minutes, and after exit, capped at 448 MiB. Show diagnostics
selects the ZIP for chat. This round does not change capture selection or pretend
captured-run FPS is an acceptance benchmark.

The Windows runner uses smaller development/test debug output and disables CI
incremental compilation to reduce compiler memory and cache volume. The normal
release profile, SIMD/C/ASM builds, assertions and native test gates remain.

## Native validation follow-up

The first 83-patch Windows attempt failed closed because two concurrent-memory
selectors were qualified with `watch::tests` instead of `watch::many_askers_tests`.
The first incorrect selector ran zero tests; it was not accepted as a pass.
All earlier selected native shader, pipeline, generation and guard checks passed.
Repeated Cargo invocations also rebuilt the same GPU test executable in about
92 seconds per invocation. The revised CI builds a test executable once for each
crate/feature group, takes its actual path from Cargo compiler-artifact JSON,
and reuses that executable while preserving exact selectors and counts.
Named stages have finite timeouts. No test gate or production feature is removed.

Patch 0084 repairs a separate test-harness liveness issue: an assertion before a
barrier release could leave a scoped worker waiting forever. A capacity-one channel
now disconnects during assertion unwind and has a ten-second receive deadline.
Every cancellation, refcount, staging, status and byte-content assertion remains.
This is not a diagnosed game crash or the cause of the observed CI rejection.

The corrected [84-patch Windows run](https://github.com/machi47/Leila-personal-fork/actions/runs/47823385354)
passed all required native groups, including both corrected concurrent-memory
selectors and the DirectStorage cancellation/ownership tests. It built the normal
runtime, analysis helper and complete GUI, then published the exact source as
[release `performance-6e87875f4695`](https://github.com/machi47/Leila-personal-fork/releases/tag/performance-6e87875f4695).
The actual GUI PE header, content hash, 84-patch recipe, Git tag and all nine
published asset hashes/sizes were verified. WARP SM 6.6 replay is recorded as
unavailable; target Radeon/gameplay results remain unmeasured. The completed
receipts and retained source-time history are in [VALIDATION.md](../VALIDATION.md).

## Open boundary

The complete CNF producer-announced GPU heap is still unported. Its staging
allocator, copy-queue ordering and fed-shadow ownership must be integrated as one
system; copying only the 17 callbacks would not establish those contracts. This
round improves the real existing memory path and preserves GPU_UPLOAD twins,
readback ownership, late descriptor writes, FSR lifetimes and required fences.
It supplies no new hardware-RT replacement or demonstrated cutscene-crash cure.
The requested 60 rendered / 120 displayed FPS remains a target for the Radeon run.
