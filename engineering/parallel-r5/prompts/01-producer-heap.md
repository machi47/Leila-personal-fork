# Prompt 01 — Producer-announced GPU heap

Lane: 01-producer-heap. Submission wave: 2. Branch: parallel/r5/01-producer-heap.

Only root delivery directory for workers 01–08: engineering/parallel-r5/delivery/01-producer-heap/.

Dependency handoffs: parallel/r5/02-descriptor-lifetimes, parallel/r5/06-rage-streaming, parallel/r5/08-cnf-delta. Resolve exact commit snapshots.

## Operating contract (read before work)

Execute this assignment; do not stop at a plan. Work autonomously within the specified ownership. The user has authorized changes, commits, Windows candidate builds and release delivery in this fork, but only lane 10 publishes this campaign. Do not send messages to people or upload personal diagnostics. Do not ask the user to use a terminal, assemble patches, manually profile or reconcile agents.

Repository: machi47/Leila-personal-fork. Current released-runtime source: 6e87875f4695522371f07fb1288ed39900d00cf8. Frozen campaign source baseline: ab1c98144a06a684cceb48fa603e9a0bfddbf852. Exact reconstructed 84-patch engine tree: b0823df7f44df05c771124b520a733542162b979. The immutable parallel/r5-base branch adds the campaign instructions without runtime changes. Resolve and retain its commit before work. Read repository AGENTS.md if present, CODEX-START-HERE.md, VALIDATION.md, engineering/IMPLEMENTATION-ROUND-4.md and engineering/parallel-r5/PROTOCOL.md; the more specific lane ownership below governs concurrent edits.

Target: Windows 11, Ryzen 7 7800X3D, RX 7900 XT 20 GB, 64 GB RAM; keep saved Series X, 3840x2160 output, FSR and frame-generation choices. 60 rendered / ~120 displayed FPS is an unmeasured target. Do not lower the workload/settings, discard required draws/barriers, alter precision without semantic proof, patch guessed title offsets, or change game assets to manufacture a speedup. Fix the compatibility layer with real production code. Known source bugs are evidence for a fix, not proof of the user's exact crash cause.

Workers 01–08 may commit ONLY under their assigned delivery/<lane>/ directory in the launcher repository. Reconstruct engine/base-d plus all ordered hash-verified patches from performance-provenance.json into a fresh private workspace; never develop against base-d alone. Verify the engine tree above. Work and test on that reconstructed engine. Export real git-format patches for owned source paths to your delivery directory, together with tests, reports and receipts. Do not write global patch numbering, provenance, WORKPACK hashes, CI, launch defaults or shared summaries. Lane 09 performs those changes once.

An unavoidable shared-file change must be a minimal, complete integration attachment in your delivery folder, with exact target path, dependency, purpose and application order. Apply it locally to compile/test your real implementation and record that tested tree; lane 09 applies/reconciles it in the combined engine. Do not submit pseudocode as wiring. Avoid dependency changes unless necessary; document existing-package reuse and lockfile impact. Do not broaden production ownership unilaterally.

Use the precreated lane branch; if absent create it from the immutable anchor. If it already contains work, inspect and continue without overwriting it. Never force-push, rewrite another lane, mutate the anchor, or publish a worker EXE. GitHub commits are the handoff medium; chats do not need direct communication. Resolve dependency branch artifacts once to exact commits. Check in substantial checkpoints, then a final handoff.json marked ready, partial or blocked. Do not write a central shared status file. Report ready only for a functional finished packet with accurate test coverage; unavailable native/GPU evidence must remain unavailable.

Use existing libraries, bounded memory/concurrency, defined lock order, complete error handling and rollback/refusal paths. Async work must retain kernel-visible and title/resource owners until actual completion, not merely until cancellation is requested. Prefer deterministic counterexample/regression tests for ownership and semantic changes. Never disable existing gates or count zero selected tests as passing. Retain raw results and workload limits; synthetic speedup is not game FPS. No full game binaries, dumps or copyrighted assets in commits.

Required handoff: handoff.json with schema/campaign/lane, source baseline, engine baseline tree, dependency commit pins, state, ordered patch paths and SHA-256, touched engine paths, integration attachments, tested engine tree, exact test commands/counts/statuses, production activation/fallback and remaining risks; REPORT.md; native-tests.json for required new selectors; and evidence/ with bounded results. Research lanes replace runtime patches with source manifests, executable models/oracles and fixtures. The receipt intentionally contains no SHA of its own containing commit; lane 09 resolves GitHub branch HEAD and locks it. See PROTOCOL.md for the field contract.

End with links to your branch/immutable handoff, a short summary of implemented work, test evidence, and ready/partial/blocked. Do not stop after suggesting what another agent should implement in your owned section.

## Exclusive engine source ownership

- apps/leila/src/heap_events.rs
- apps/leila/src/heap_events/**
- apps/leila/src/run.rs
- crates/leila-game/src/lib.rs
- crates/leila-game/src/hooks.rs
- crates/leila-game/src/hooks/**
- crates/leila-loader/src/detour.rs
- crates/leila-loader/src/detour/**
- crates/leila-gpu/src/heapfeed.rs
- crates/leila-gpu/src/heapfeed/**
- crates/leila-gpu/src/heap_twin.rs
- crates/leila-gpu/src/heap_hooks.rs
- crates/leila-gpu/src/heap_marks.rs
- crates/leila-gpu/src/shadow.rs
- crates/leila-gpu/src/shadow/**
- crates/leila-gpu/src/host.rs
- crates/leila-gpu/src/host/send.rs
- crates/leila-gpu/src/host/send/**
- crates/leila-gpu/src/host/upq.rs
- crates/leila-gpu/src/host/card_copy.rs
- crates/leila-gpu/src/host/heap_order.rs
- crates/leila-gpu/src/watch.rs
- crates/leila-gpu/src/watch/**
- crates/leila-gpu/src/inplace.rs
- crates/leila-gpu/src/inplace/**
- crates/leila-gpu/src/queue.rs
- crates/leila-gpu/src/queue/**
- crates/leila-gpu/src/gpu_owned.rs
- crates/leila-gpu/src/gpu_owned/**


# 01 — Producer-fed graphics heap: remove repeated shadow work

## Mission and prerequisites

Implement the complete producer-fed graphics-heap path in Leila. Replace repeated discovery, shadow refresh, byte comparison and unnecessary readback **for the exact ranges whose ownership contract permits it** with immediate producer snapshots feeding one GPU backing. This assignment includes the producer hooks, upload lifetime, Shadow ownership and queue ordering needed to make that mechanism real. It is not satisfied by a hook logger, another memory dashboard, or a dormant module with no production callers.

Start only after the exact research-06 RAGE/VM and research-08 CNF handoff snapshots specified by the common protocol exist. Read their evidence ledgers and unresolved contradictions before editing. Treat proposed RAGE models as hypotheses; use the versioned implementation and checked executable identity to determine actual layouts and hook placements.

## Verified starting points

The current fork has no complete producer-fed single-backing heap. Its `heap_twin.rs` uses GPU_UPLOAD memory and write-watch; `heap_hooks.rs` instruments view-heap stores. Neither implements CNF's 17 producer announcements. Preserve the delivered generation-safe physical alias index, streaming-write publication, guard transitions and existing fallback paths.

Compare `larpcity/larp@0b5e87d5934daf5894eece85d96cf49dcaa04abd`, especially `apps/larp/src/heap_events.rs`, `crates/larp-game/src/hooks.rs`, and GPU `heapfeed.rs`, `staging.rs`, `shadow.rs`, `host.rs`. Relevant hook-table behavior also exists at main pin `2d63cd79f312485381d2c45364ac6eadfc1e4515`. Preserve required attribution and license notices when adapting source.

Resolve three specific hazards instead of copying them:

- Actual `FrameHeapGlobals` says CPU-written heaps `[1,2,3]`, GPU-owned exclusion **`cards: [4]`**, and CPU instance lists in **heap 5**. Older comments and our historical comparison incorrectly say to exclude heaps 4 and 5. The `frameheap_view_finish_fill_items` hook publishes heap-5 per-LOD instance lists.
- CNF `no_upload_memory()` warns and drops an announcement. Our implementation must never silently leave the GPU backing stale after an allocation failure.
- CNF `Shadow::on_element` creates overlapping placed buffers for typed element grids and explicitly omits aliasing barriers. Implement a legal, tested D3D12 ownership/state solution or retain a conservative compatible path.

## Implementation work

### 1. Checked producer integration

Add versioned producer-hook tables and wrappers before title execution through the assigned `apps/leila/src/run.rs` boundary. Reuse existing checked patch/detour machinery where suitable. Validate the **original executable** BLAKE3, not the overlay's Leila build ID. The inspected supported identity is `b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93`.

Require all **17 production placements**, expected entry bytes and correct displaced-instruction relocation. The optional eighteenth hit-record hook is diagnostic. Preflight placements where possible; partially installed wrappers must remain original-function pass-through until complete activation. Unknown hashes and any required mismatch retain the baseline path.

Implement enqueue/discard, graphics/compute kick, frame flip/write-back, material create/set/copy/texture/bind, record/draw-packet and instance-list producers. Preserve original-call order, nesting, transient-page reuse and concurrent material setters. Range arithmetic must be checked, bounded by validated mappings and derived from the exact table.

### 2. Owned snapshots and bounded staging

At publication, snapshot the actual CPU bytes into owned upload storage. Never queue an unowned title pointer for later rereading. Serialize overlapping publications consistently, including compatibility-layer CPU writes. Initial fill and subsequent announcements must have one ordering contract so initialization cannot lose a write.

Place new staging implementation under crates/leila-gpu/src/heapfeed/staging.rs (inside your owned heapfeed directory), rather than adding an unowned top-level staging module. Use reusable staging arenas with bounded retained memory and explicit completion ownership. Allocate outside locks taken by submission; after reacquiring, revalidate mappings, exclusions and ownership. Retain every submitted piece until its corresponding completion requirement. Exercise out-of-memory and queue failures deliberately.

Define pre-activation refusal and post-activation failure separately. Once GPU-owned bytes are newer, toggling the feed off is insufficient: drain and reconcile to a correct baseline, or stop explicitly with preserved diagnostic evidence. Do not continue with missing uploads.

### 3. One backing and correct Shadow behavior

Introduce an explicit feed ownership mode in `Shadow`, integrating `refresh_ranges`, `gpu_writes`, `copy_back_with`, `update`, and lookup/exact-copy decisions. Eligible fed bytes must actually bypass redundant ordinary refresh/diff/readback. Keep required CPU-visible GPU results and other resources on their existing contracts; do not disable readback or write tracking globally.

Pin mapping coverage/generations during snapshots. Preserve physical aliases, section-handle reuse protection and remapping rules. Coordinate with `heap_twin` so both mechanisms cannot claim incompatible ownership of the same range.

### 4. Submission and descriptor integration

Integrate producer uploads with `Host::card_take`, `card_record`, `submit` and completion retirement. Graphics and compute consumers must wait on the correct copy epoch. Existing `host/upq.rs` copies to a bounce buffer; it is not CNF's arbitrary destination-copy queue. Reuse only components whose resource and fence contracts match.

Descriptor code belongs to another worker. Supply its minimal integration attachment and a precise strong-owner-retaining typed-binding contract. Current `descriptor/host.rs::view_home` may create `shadow::exact(start,len)` for off-grid typed views; this must not silently introduce another stale backing. Cover 12-byte `R32G32B32` views at every dword residue, extent bounds, legal alias transitions and resource lifetime. Keep module declarations, shared manifests and telemetry changes in the integration attachments specified by the common protocol.

## Tests and acceptance

Deliver differential memory/ownership fixtures and native integration tests for:

- Unknown identity, incorrect entry bytes and partial hook installation.
- Initial-fill races, overlapping writers and later-frame overwrite before submission.
- Heap-4 exclusion plus heap-5 CPU instance-list publication.
- Compatibility-layer writes, aliases, remap/free and recycled handles.
- Staging reuse before/after fences; allocation, signal and wait failures.
- Graphics/compute ordering, typed-view residues and legal resource transitions.
- GPU-to-CPU control-data readback, nested material mutation and transient discard/reuse.
- Several frames of cutscene-like resource destruction and recreation.

Benchmark actual bytes scanned/copied, CPU submission work, allocation counts, staging occupancy and queue waits against the existing path. Report source and native validation separately from hardware/game acceptance; do not convert synthetic speedups into FPS.

Done means a reconstructable implementation with an explicit eligibility predicate reached by normal startup, real production consumers, safe fallback/reconciliation and exercised correctness tests. Supply the integrator a justified activation policy that preserves the user's GUI-only workflow. If a required ownership claim remains unproved, identify the exact blocker and keep that unsafe case ineligible; do not rename incomplete logging as a completed port.
