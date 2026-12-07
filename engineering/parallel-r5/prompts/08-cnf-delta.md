# Prompt 08 — CNF/LARP mechanism and producer contract audit

Lane: 08-cnf-delta. Submission wave: 1. Branch: parallel/r5/08-cnf-delta.

Only root delivery directory for workers 01–08: engineering/parallel-r5/delivery/08-cnf-delta/.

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

## Exclusive ownership

Your research/models/fixtures in the delivery folder only; no production engine files.


## Assignment

Audit the actual CNF/LARP mechanisms against this exact Leila fork and turn the comparison into a port specification. The earlier comparison covered v1.2.1 and an AMD branch, not every newer community change. Your primary deliverables are a complete 17-producer heap contract and a precise delta/compatibility matrix consumed by lanes 01 and 09.

### Version pins to preserve

- Original-audit main/v1.2.1: 2d63cd79f312485381d2c45364ac6eadfc1e4515.
- Original-audit AMD: 0b5e87d5934daf5894eece85d96cf49dcaa04abd.
- v1.2.3 tag: eb85fe362f24b4c7379e20e68ad657e33910d0b6, published 2026-12-07T04:27:31Z.
- v1.2.3 release explicitly targets NVIDIA/Windows and advises AMD users to remain on v1.2.1 pending newer builds. This is not Radeon validation.
- XMA carry PR 722 merge: 29ba7abf82bbf37dc6797fbd1c85cd5e14c0f7b8.
- Async lifetime PR 1742 merge: 0a9cc063e22c7750a5e9cd95660e731af85bbf5f.

Fetch current release/tag/AMD branch metadata once and pin anything newer separately. Do not silently move the comparison base or attribute every community commit to CNF. Inspect source and diffs, not only release notes. Honor upstream licenses and preserve attribution for any proposed reuse.

### Mandatory producer ledger

Read heap_events.rs, heapfeed.rs, the known-build/hook tables, shadow.rs, titleviews, queue submission and staging ownership. For all 17 required production placements, record:

source pin; hook/function; original-call timing; argument interpretation; exact byte-range transformation; ownership/lifetime; CPU/GPU direction; build/entry-byte guards; exclusions; overlap ordering; corresponding Leila seam; and a falsifying fixture.

Include enqueue/batch/discard, graphics/compute submission, frame flip/writeback, material setters/binds/texture-index production, record48/drawpacket and view-finish instance lists. The hit-record hook is optional diagnostics, not an eighteenth activation requirement. Verify each offset from the actual pinned table; do not infer from GTA V layouts.

Correct the historical prose discrepancy: the inspected source tables use written_back [1,2,3] and cards [4]; heap 5 is CPU-written instance lists published by view_finished. Some comments and the older Leila comparison said to exclude 4/5, which is wrong for these tables. Revalidate at newer pins rather than hard-coding either claim.

Document two unsafe-to-copy details: upstream no_upload_memory warns and loses an announcement; Shadow::on_element acknowledges omitted aliasing barriers for overlapping placed resources within a submission. Require proper allocation-failure reconciliation and legal typed-view ownership/barriers in our port. Explain how 12-byte typed SRV grids interact with Leila view_home/shadow::exact; give all three dword-residue counterexamples.

### Delta matrix beyond the heap

Review v1.2.1→v1.2.3 and AMD-specific differences, prioritizing PRs 722, 1742, 1735, 1836, 1419, 1064, 1765, 687 and 1313 and their actual associated source. For each mechanism classify: already equivalent, partially equivalent, absent, incompatible, NVIDIA-only, insufficient evidence, or worth a controlled experiment. Include exact Leila functions and existing tests, not keyword matches.

Known overlap to confirm: ordinary descriptor retirement already takes retained owners before publishing slots free; memory::release_heap already runs on heap drop; HostHeap already has 512 stripes; object cleanup is range-limited; compiler sharing and recent-PSO retention already exist. Current additional hazards include generation-less delayed descriptor work and the optional split release_batch path. The XMA large carry write is still present, while several XAsync lifetime protections are already implemented. Do not assign all upstream bullets as missing.

Compare storage/materialization, sparse allocation, SIMD shadow diffing and PSO retention without double-counting mechanisms we already implemented. Explain what remains of persistent drawn-pipeline history separately from bounded in-run recent retention.

### Concrete output

Create sources.json, producer-contracts.json, port-map.json, compatibility-matrix.md, typed-view-fixtures/, contract_tests/ and REPORT.md in your assigned directory. Add at least one executable checker that validates all 17 ledger entries against the inspected tables and proves the heap-5 and typed-view examples. Keep tests finite; label static checks versus native execution accurately.

Provide an ordered full-heap integration checklist and a file/function dependency graph for lane 01. Provide lane 09 a list of safe transferable changes, already-covered changes, semantics requiring proof and deliberately rejected shortcuts. Research only in this lane: do not edit runtime files or create a second competing heap implementation.
