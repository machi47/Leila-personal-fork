# Prompt 04 — Completion-driven storage reads

Lane: 04-storage-io. Submission wave: 1. Branch: parallel/r5/04-storage-io.

Only root delivery directory for workers 01–08: engineering/parallel-r5/delivery/04-storage-io/.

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

- crates/leila-hle/src/modules/dstorage.rs
- crates/leila-hle/src/modules/dstorage/**


# Assignment 04 — Completion-driven streaming I/O

Implement a substantial runtime improvement: stop occupying CPU decode workers while eligible compressed-source reads wait for storage. Begin immediately from the supplied baseline; this assignment does not depend on a research chat finishing.

## Exclusive ownership and inspected starting points

Own `crates/leila-hle/src/modules/dstorage.rs` and `crates/leila-hle/src/modules/dstorage/**`, including local tests and new internal modules. Keep all other production paths read-only. Follow the common handoff protocol for unnumbered engine patches in your assigned namespace. Do not regenerate global patch numbering, provenance, dependencies, CI, launcher defaults or releases.

The existing source establishes a concrete opportunity:

- `Files::read_at` defaults to `seek_read`. `read_overlapped` calls `GetOverlappedResult` with waiting enabled, so its caller still blocks.
- `work()` occupies one worker through `execute`, source acquisition, decompression and destination landing. `shared_workers(16)` returns four.
- `NativeFile::read` exposes a synchronous DLL ABI; its function signature is not a completion interface.
- `Lanes::start`, `Lanes::finish`, `Lane::flush`, `HeldFile`, `Scratch`, `read_source`, `read_into_buffer`, `into_destination_mode` and `into_pages` carry the important ordering and ownership contracts.

Read `engineering/phase3-dstorage.md` and `engineering/round4-dstorage-materialization.md`. Pending-tag cancellation, immutable decoded scratch reuse across fragmented remaps, capacity accounting, bounded fitting-lane bypass and page-list allocation reuse already exist. Preserve them; do not present them as new work.

## Required implementation

Separate source acquisition, decode and landing for eligible file-backed compressed requests. Use the existing Windows bindings and IOCP facilities, with a fake completion backend for deterministic tests. The current dependency enables `Win32_System_IO`; a new async framework is not required.

Give every pending read a stable heap-owned kernel request, stable `OVERLAPPED`, owned destination scratch, file ownership and exact request identity. Never let pending kernel I/O refer to a stack `OVERLAPPED`, movable vector allocation, borrowed guest slice or released file. Carry the original `Job`, `HeldFile`, sequence, staging reservation and error identity through completion and final publication.

An I/O completion should enqueue ready source data for bounded CPU decode work, without performing decompression on the completion dispatcher or holding scheduler locks. Refactor the existing codec/materialization path to consume that prepared source without reading or copying it again. A request finishes once, after its actual landing or terminal error. `Lane::flush` must still wait for every preceding unfinished request and retain first-error semantics before publishing status, fence or event notifications.

Bound outstanding bytes, kernel requests and ready decoded work. Preserve the existing large-request progress exception and fairness rule. Account for actual retained capacity and avoid releasing admission while another owner still holds the buffer. Do not obtain apparent throughput by creating unbounded threads or memory.

Preserve synchronous direct guest-memory writes, memory-source requests and unsupported paths. Keep the current native DLL bridge as a synchronous fallback; do not invent callbacks in its ABI or require a new separately downloaded DLL. Failure to initialize the new backend must preserve useful operation and record the actual fallback reason.

Implement cancellation and close as explicit states. `CancelIoEx` return does not establish kernel completion. Retain kernel-visible memory until completion is drained, including cancellation races, timeouts and failed shutdown. Do not fire a title notification early because an internal stage completed. Do not silently change the existing semantics of a running guest write. If an optional adjacent-read coalescer is added, restrict it to proven-compatible file identity, offsets and ordering; preserve per-request errors, cancellation and completion.

Keep physical-page publication, GPU memory/shadows, copy queues, shader compilation, frame generation and shared CPU admission interfaces unchanged. Record an exact proposed interface in your handoff if a later extension requires one; finish the viable independent path now.

## Required evidence

Build tests around the production ownership/scheduling code, with deterministic completion order and bounded channels rather than probabilistic sleeps:

1. Out-of-order source completion produces byte-identical output and correct status/event/fence order against a sequential reference.
2. Cancel before submission, during I/O, before decode and during landing; prove one terminal completion and no premature drop.
3. Close queue/file with work outstanding; pending kernel objects survive until drained.
4. Partial reads, EOF, submission failure, allocation failure, retry errors and fallback preserve exact errors and initialized-byte coverage.
5. Remap retries reuse decoded data; admission capacity remains charged through actual ownership.
6. A large blocked request progresses despite small arrivals; no decoder/completion dependency cycle.

Run native Windows temporary-file IOCP parity/cancellation tests where available. An unavailable native test is not a pass. Add a synthetic mixed-latency/decode benchmark reporting decoder blocked time, allocations, throughput, p95 completion latency and peak owned bytes for old and new paths. Retain slow results and configuration identity. These measure components, not game FPS.

## Completion

Deliver working integrated module changes, exact tests and results, the patch sequence, unchanged-interface proof and remaining native acceptance limits. Explain which work is removed per request and when the path is eligible. A diagnostics-only change, another worker-count tweak or an architecture proposal is insufficient. Preserve the user's saved Series X/4K/FSR choices and make no unmeasured FPS promise.
