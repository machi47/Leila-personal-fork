# Prompt 06 — RAGE streaming, memory and VM contract research

Lane: 06-rage-streaming. Submission wave: 1. Branch: parallel/r5/06-rage-streaming.

Only root delivery directory for workers 01–08: engineering/parallel-r5/delivery/06-rage-streaming/.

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

Produce an executable architecture dossier that constrains the producer-heap and storage work. This is a research-and-model assignment with code deliverables, not permission to edit runtime modules. The audience is lanes 01, 04, 05 and 09. Their work is already specified; supply the missing semantic constraints and adversarial workloads rather than another general optimization list.

### Questions you must resolve

1. Trace the plausible resource path: storage request, compressed source ownership, decompression, physical-page publication, CPU object construction, command recording, GPU consumption and retirement. Map every stage to an actual function in the pinned Leila engine. Identify which parts are observed and which are GTA VI hypotheses.
2. Separate three meanings of VM: RAGE script bytecode execution, CPU virtual memory/alias mapping, and guest executable/API compatibility. Do not assume an x86 game is being instruction-emulated, or that script VM knowledge describes its render thread. Explain exactly which proposed improvement is affected by which meaning.
3. Investigate resource page classes, shared backing, reference-counted deletion, late material binding, scene cancellation and transient frame storage in public GTA V/RDR2 integration code. Ask what each finding predicts for Leila's heap/shadow/DirectStorage paths. Do not transplant older-title offsets or layouts.
4. Derive when read coalescing, immutable decoded-buffer reuse, bounded prefetch and producer-announced uploads are legal. Include counterexamples: recycled file handle, remapped page, partial compressed block, discarded draw batch, late CPU mutation, and GPU-written control data read by CPU.
5. Establish notification/cleanup ordering from platform contracts: cancellation is not necessarily immediate reclamation, file read completion is not destination publication, and a GPU fence is not interchangeable with a storage event.

### Primary sources and source policy

Start with the actual pinned Leila files and engineering reports. Then inspect and commit-pin relevant CitizenFX/FiveM source: gta-streaming-five/include/Streaming.h; src/PatchStreamingPreparation.cpp; CfxCollection.cpp; StreamingFreeTests.cpp; applicable rage-allocator and RDR3/script scheduler code. Use Microsoft DirectStorage developer guidance, console storage documentation, XAsyncBegin/XAsyncGetResult and XTaskQueueTerminate contracts. Search public Rockstar technical presentations/papers and genuine GTA VI-specific primary material where available. An absence of a public contract is a result to record, not permission to invent it.

Initial links:
- https://github.com/citizenfx/fivem/tree/master/code/components/gta-streaming-five
- https://github.com/microsoft/DirectStorage/blob/main/Docs/DeveloperGuidance.md
- https://learn.microsoft.com/en-us/gaming/gdk/docs/features/console/storage/directstorage/directstorage-overview
- https://learn.microsoft.com/en-us/gaming/gdk/docs/reference/system/xasyncprovider/functions/xasyncgetresult

Every claim must be classified as observed in this Leila version, specified platform behavior, observed older-title implementation, direct public GTA VI evidence, or GTA VI inference. A web search snippet or another agent's assertion is not a source inspection. Pin code references and retain access dates for evolving documentation. Use public code and self-authored fixtures; do not seek proprietary dumps, leaked source, keys or game assets.

### Required artifacts in your assigned delivery directory

- sources.json: source URL, project/title, immutable revision where available, relevant symbols, access date, provenance and limitations.
- hypotheses.json: at least 12 consequential hypotheses; for each, exact Leila functions, prior evidence, competing explanation, predicted observable signature, falsifier, confidence rationale and owning lane. Confidence is qualitative unless you have calibrated probabilities.
- contracts.md: ownership and happens-before tables, with concrete lifetime diagrams where helpful. Include a source-to-consumer contract for heap 5 CPU instance lists; let lane 08 establish the exact supported table.
- fixtures/: at least 12 deterministic small traces covering scene changes, cancellation, fragmented remap retry, file reuse, blocked large reads, late completion, CPU/GPU alternation and retirement. Include both admissible and forbidden transformations.
- reference_model.py or an existing appropriate test framework: executable model that checks publication, byte-version and notification invariants. Fixed seeds, finite work and bounded waits. The model must not merely assert its own output; include counterexamples that the tempting invalid optimization fails.
- decision-table.md: implementation now, eligible behind specified guard, needs target report, or rejected/already implemented. Cite exact functions and say what repeated work would disappear.
- report-map.json: current automatic-report field to discriminating observation, with missing data explicitly marked. Do not invent report contents. GPU BUSY in this fork is a queue-empty estimate, not per-pass timing.

### Completion

Run the models, retain machine-readable pass/fail outcomes and publish a complete handoff. Give lane 01 a short producer/mapping contract and lane 09 an ordered set of executable checks. A broad RAGE essay, speculative offsets or a request for the user to profile manually is not the deliverable. No runtime patch is required from this lane; its runnable models and source-bound decisions are the implementation input.
