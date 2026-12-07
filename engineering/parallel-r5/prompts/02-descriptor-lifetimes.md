# Prompt 02 — Descriptor lifetime and deferred work

Lane: 02-descriptor-lifetimes. Submission wave: 1. Branch: parallel/r5/02-descriptor-lifetimes.

Only root delivery directory for workers 01–08: engineering/parallel-r5/delivery/02-descriptor-lifetimes/.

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

- crates/leila-gpu/src/descriptor.rs
- crates/leila-gpu/src/descriptor/**


# Assignment 02 — Descriptor lifetimes and deferred publication

Begin in wave 1. Implement a substantial correction and work-reduction pass through descriptor ownership, deferred publication, and retirement. Preserve the public call shapes consumed by the heap/memory owner. New fed-heap typed-view wiring belongs to integration assignment 09 after assignment 01; do not implement it independently.

## Exclusive production ownership

You own `crates/leila-gpu/src/descriptor.rs` and `crates/leila-gpu/src/descriptor/**`, plus your assigned tests, evidence, and handoff directory. Read surrounding code as needed, but do not edit `memory.rs`, `draw.rs`, `host.rs`, `object.rs`, shader code, or another owner's files. Supply an exact integration attachment for any unavoidable external hook.

## Start from these established source facts

Several improvements attributed to other forks already exist here. `HostHeap::release` takes retained resources under the slot allocator lock before freeing slots. `descriptor.rs::Heap::drop` removes its `MEMORY` entry through `memory::release_heap`. `HostHeap::Made` already uses 512 striped mutexes. Preserve these solutions; do not claim their reimplementation as new progress.

The remaining delayed-publication machinery is less complete. `HostHeap` has a unique `id`, but `Flip` stores a raw `heap: usize` without that generation. `NEW_PENDING` keys also omit it. `texture_slot_show_ahead` captures the address in an asynchronous callback. `flip`, `take_pending_list_flips`, `restore_pending_list_flip`, and `texture_slots_flip` carry or select pointer-qualified work. The latter eventually calls `record_key(f.handle)`, which reads a stored guest descriptor address. Current heap teardown does not provide generation-aware cleanup for `FLIPS`, `PENDING_LIST_FLIPS`, `NEW_PENDING`, and `GPU_RANGES`.

Treat address reuse and late publication as a concrete source hazard to reproduce, not an already-diagnosed cause of the user's cutscene crash. Purging queues at destruction alone is insufficient: an already-scheduled callback can enqueue after that purge.

## Required production changes

1. Carry heap lifetime identity through every delayed descriptor operation. Reuse the existing heap id, with an explicit weak lifetime token, retirement state, or equally strong design that prevents late publication after retirement. Validate identity before accessing stored guest addresses. Do not introduce a second unsynchronized heap registry.
2. Implement exact retirement cleanup of pending jobs, membership records, and diagnostic heap ranges. Preserve other live heap generations. Make callback enqueue and teardown linearizable; a check followed by an unprotected enqueue is still a race. Document lock ordering and keep COM destruction outside broad registry locks.
3. Examine `HostHeap::release_batch` with `LEILA_KEPT_APART`. It observes allocation state, takes retained resources, and frees ranges in separately locked phases. Either establish and test the actual exclusive-caller contract or replace that sequence with a linearizable retirement protocol. Preserve wrong-id rejection, duplicates, overlaps, already-free slots, and `retire_resources=false` behavior. Do not publish reusable slots while old cleanup can consume a new owner's resource.
4. Remove established redundant work in deferred publication. Current global vector partitioning and repeated pending membership operations are concrete candidates. Introduce per-live-heap buckets or equivalent bounded batching only after defining lifetime ownership. Coalesce only operations with equivalent generation, slot, descriptor key, publication dependency, and observable ordering. Never merge distinct fences or overwrite a necessary intermediate publication merely because the slot number matches.
5. Reuse existing logging/counters to report stale-generation refusal, queue cleanup, admitted/coalesced work, and relevant contention. Logging is supporting evidence; the deliverable must change production ownership and processing.

## Acceptance and counterexamples

Build deterministic interleaving fixtures for: old heap retirement followed by same-address reuse; callback completion during/after teardown; pending-list reset versus completion; old retirement versus new slot acquisition; duplicated and overlapping batch releases; poisoned old guest handles; wrong ids and empty ranges. Demonstrate that stale work is rejected before the raw descriptor read. Use controlled scheduling or bounded channels, not sleeps that occasionally miss the race.

Extend the existing native descriptor tests, including `releasing_dynamic_slots_removes_only_their_resource_owners`, `a_batch_gives_slots_back_and_takes_what_only_the_taken_ones_keep`, and heap-removal coverage. Preserve late-table writes, descriptor key generations, queued resource retention, and the required submission/fence order. A missing adapter or zero selected tests is not a native pass.

Measure the current and candidate production queue/retirement helpers under a seeded workload with multiple heaps, hot slots, cancellations, teardown, and concurrent producers. Report operations, allocations, retained memory, and latency, including dense/single-thread controls. Do not manufacture an FPS conversion from those results.

Finish with runnable code, regression fixtures, actual results, source-hazard versus reproduced-defect classifications, exact changed paths, and a small integration attachment if necessary. Do not broaden into PSO caching, heap architecture, shader lowering, or speculative settings changes.
