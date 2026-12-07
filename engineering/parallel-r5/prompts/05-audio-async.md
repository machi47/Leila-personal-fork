# Prompt 05 — Audio carry and async operation ownership

Lane: 05-audio-async. Submission wave: 1. Branch: parallel/r5/05-audio-async.

Only root delivery directory for workers 01–08: engineering/parallel-r5/delivery/05-audio-async/.

No prerequisite worker completion is needed.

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

- crates/leila-hle/src/modules/audio.rs
- crates/leila-hle/src/modules/audio/**
- crates/leila-hle/src/modules/xasync.rs
- crates/leila-hle/src/modules/xasync/**
- crates/leila-hle/src/modules/xaudio2.rs
- crates/leila-hle/src/modules/xaudio2/**


# Assignment 05 — Audio state ownership and async transition safety

Implement the concrete missing audio-state fix and strengthen asynchronous operation ownership. Start immediately; research findings can inform the later integration review, but are not prerequisites for this assignment.

## Exclusive ownership

Own `crates/leila-hle/src/modules/audio.rs`, `audio/**`, `xasync.rs`, `xasync/**`, `xaudio2.rs` and `xaudio2/**`. Other production paths are read-only. Follow the common patch/handoff protocol. Leave DirectStorage, physical memory, FSR, shader code, launcher process termination, manifests, Cargo dependencies, CI and releases to their assigned owners.

## First deliverable: eliminate oversized XMA carry writes

The current `audio.rs::carry_bytes`, `save_carry` and `resume_carry` store decoder carry in the title's overlap buffer at context word 8. With `FRAME_SAMPLES = 512`, the write is 522 bytes mono or 1,034 bytes stereo. `heap_bytes` bounds that write against the containing APU allocation, not a smaller title sub-buffer inside that allocation. A small standalone buffer rejects the carry; a small sub-buffer inside a larger allocation can pass the check and have adjacent data overwritten.

This exact source pattern remains in our baseline. It is a demonstrated unsafe assumption, not proof of the user's cutscene crash cause.

Read the actual source patch for LARP PR #722, merged as `29ba7abf82bbf37dc6797fbd1c85cd5e14c0f7b8`:
https://github.com/larpcity/larp/pull/722

Adapt its host-owned carry mechanism rather than copying its context API blindly. It writes a 16-byte marker and keeps carry in a bounded host map. Our source still uses `Context(*mut u32)`; upstream's patch uses `ContextWords` and a separate lock design.

Implement bounded, generation-aware host ownership with copied-marker support, single consumption, stale-marker rejection, channel validation, teardown clearing and eviction that cannot return another voice's state. Validate the marker footprint through the available buffer contract; a whole-heap bound alone does not prove arbitrary sub-buffer capacity. Do not substitute another large private structure in guest memory. Use checked identity allocation and a defined overflow/refusal policy. Keep carry-map locking short and document ordering against heap, context and voice locks.

Tests must include both a 256-byte standalone overlap allocation and a 256-byte sub-buffer inside a larger allocation, with canaries beyond the marker, for mono and stereo. Add copied-marker continuation, consume-once, wrong-channel, stale generation, eviction, identity rollover/refusal and teardown/reallocation tests. Compare output continuity across consecutive contexts, input exhaustion and looping. Preserve fallback audio behavior on invalid state. Do not copy upstream's gameplay validation claim.

## Second deliverable: atomic async admission and result ownership

Read LARP PR #1742, merged as `0a9cc063e22c7750a5e9cd95660e731af85bbf5f`:
https://github.com/larpcity/larp/pull/1742

Its fixes overlap only partially with Leila. Our `pending_with` already retains its data through `Arc`, the worker retains its `Call`, `Call::run`/`cleanup` defer cleanup while providers run, and delayed delivery rechecks termination. Existing tests cover cancellation, reused blocks, cleanup publication and queue shutdown. Preserve these protections; replacing this implementation wholesale with upstream would discard working contracts.

Address the actual remaining boundaries:

- `XAsyncBegin` performs existing-call lookup, status initialization and insertion under separate `CALLS` lock acquisitions. Make admission/reservation atomic without breaking supported completed-and-zeroed block reuse or reentrant cleanup.
- `XAsyncGetResult` can let multiple callers enter `OP_GET_RESULT`. Add an exclusive generation-aware result claim; retryable identity/buffer errors must leave the result available.
- Its trailing `release(block)` removes by address. An old operation must not remove a newer call at a reused address, including reuse from provider callbacks.
- Review delayed completion callbacks in `complete_call`: queued callbacks must obey the documented lifetime contract and cannot silently act on a different operation at the same address.

Use an explicit state/identity design. Do not hold the global call map lock while invoking title/provider callbacks or waiting for completion. Preserve exactly-once cleanup, status publication, result sizing, cancellation, manual/composite queues and self-termination behavior. Consult Microsoft XAsync/XTaskQueue documentation and describe any contract distinction; do not suppress callbacks or report success to make a race disappear.

Deterministically test simultaneous Begin, simultaneous GetResult, too-small-buffer retry, cancellation during provider work, reentrant block reuse, completion after termination and delayed callback cancellation. Assert exact provider invocation/cleanup counts and exact result bytes. Use bounded channels and fail promptly if a worker does not finish. Retain the existing regression suites.

## Third deliverable: shorten audio decoding lock hold time

The existing `Xma::pump` holds a per-voice mutex through `pump`/`decode`, and its caller holds the global `XMA` read lock through the pass. `decode` also creates fresh PCM storage per frame. Implement a bounded snapshot/decode/commit path with reusable scratch where it removes real work.

Keep context and allocation owners alive across decoding; merely moving raw pointers outside the lock is invalid. A generation-checked commit must discard stale output after disable/re-enable, input replacement or context teardown. Preserve live ring read/write positions and title updates occurring during decoding. Keep decoding sequential where codec history requires it. Never parallelize frames of one stateful stream speculatively.

Test a deliberately paused decode against disable, re-enable, read advancement and context release, then verify no stale publication, deadlock or premature free. Measure allocation counts, decode throughput and maximum/p95 control-operation lock wait against the reference. If a necessary lifetime contract cannot be established within owned files, document that exact blocker and ship the completed carry/async fixes; do not ship an unsafe lock split.

## Completion

Deliver production changes, meaningful tests, native/portable results, the unnumbered patch sequence and a precise source comparison showing which upstream mechanisms were already present and which you added. Separate repaired contracts from unverified gameplay impact. Preserve saved graphics choices. Neither telemetry alone nor claiming the cutscene crash fixed without reproducing it completes this assignment.
