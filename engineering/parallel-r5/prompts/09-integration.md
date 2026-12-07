# Prompt 09 — Integrate the eight isolated work packages

Lane: 09-integration. Submission wave: 3. Branch: parallel/r5/09-integration.

Only root delivery directory for workers 01–08: engineering/parallel-r5/delivery/09-integration/.

Dependency handoffs: parallel/r5/01-producer-heap, parallel/r5/02-descriptor-lifetimes, parallel/r5/03-native-half, parallel/r5/04-storage-io, parallel/r5/05-audio-async, parallel/r5/06-rage-streaming, parallel/r5/07-rdna-contracts, parallel/r5/08-cnf-delta. Resolve exact commit snapshots.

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

## Ownership override for this final-stage role

The workers-only delivery restriction does not apply to your required integration/qualification edits. You own the shared files at this stage, after prior workers have finished. Preserve their receipts and exact source attribution.


## Assignment

You are the only integration owner. Consume completed GitHub handoffs from lanes 01–08 and produce one coherent, reconstructed and tested candidate. The user should not have to relay chat transcripts, assemble patches, resolve conflicts or rebase branches. This is engineering implementation/integration work, not a request for another plan.

### Acquire and freeze inputs

Read the eight known lane branches in campaign.json and each delivery/<lane>/handoff.json. Resolve every branch to an immutable commit. Write inputs.lock.json with commit, receipt hash, patch/file hashes, tested engine tree and readiness. Branch HEAD is the authoritative receipt identity; never demand an impossible self-referential receipt SHA. Read full reports and failures. Do not merge a partial or blocked packet as completed. If a bounded repair can be completed here, do it, retain origin and explain the change; if a semantic prerequisite is missing, exclude that component explicitly while continuing with independently valid components.

Use normal Git merges of the namespaced delivery commits into your integration branch so the packets remain accessible. These branches should touch disjoint delivery directories only. Then reconstruct the exact frozen 84-patch engine and apply each runtime packet's ordered patches. Verify hashes and path ownership BEFORE applying. Use the actual Git patch parser and file inventory, not just a regex over added lines. Unexpected writes to another owner's module or build files are a contract conflict to resolve, not something to overwrite silently.

### Engine integration order and boundaries

1. Audio/async lane 05, storage lane 04, descriptor lane 02, shader lane 03, producer heap lane 01.
2. Apply minimal shared integration attachments deliberately, after their owners' core changes. Do not blindly git-am two competing edits to descriptor/host.rs. Reconcile its generation-safe delayed work with the fed typed-SRV binding contract.
3. Own module exports, capability queries, full translator/cache identity, configuration plumbing, production selection/fallback, additive diagnostics fields and dependency features. Preserve established APIs where practical. Existing packages take priority over a new scheduler or allocator framework.
4. Integrate the native-half device capability check and full semantic variant into cache identity. Existing prepared shader files may require automated regeneration; retain the current launcher receipt/preload flow and explain cache compatibility accurately.
5. Integrate producer hook activation before title execution, mapping-generation guards, bounded staging, queue admission and typed view legality. A subset of installed hooks must never activate the feed. An allocation failure after activation must not silently lose newer data.
6. Preserve DirectStorage source-read cancellation ownership through completion, existing destination publication, and exactly-once scheduler retirement. Do not call a request completed merely because disk I/O finished.
7. Run research fixtures from lanes 06–08 against actual implemented boundaries wherever possible. A synthetic reference model is not itself production validation; port discriminating cases into the appropriate real module tests.

### Finish the actual integration

Implement the shared adapter code completely. Export the resulting engine commits as the next sequential patches under engine/patches. You alone update performance-provenance.json, prepared engine tree, global WORKPACK hashes, relevant build/test scripts, native selectors/counts, source documentation and license notices. Validate reconstruction from a fresh directory and compare its tree to the tested tree. Preserve the original baseline recipe and release metadata; do not rewrite earlier patches just to make new ones apply.

Do not weaken or delete existing checks. Missing tests, an unavailable GPU, a timed-out test and a failing test are distinct statuses. Add focused native selectors for new ownership/semantic contracts, with exact nonzero expected counts. Reuse the compiled-once native harness already present rather than reintroduce many cargo rebuilds per selector.

Preserve the user's Series X/4K/FSR choices, existing installation and saves, auto preload and GUI-only play/report workflow. Capture remains bounded at 448 MiB, periodic/final/crash recovery remains intact, no GitHub token/upload is added. Expose new counters through the existing evidence system only where they establish active path, refusals, bytes/work removed and failures. Do not add heavy captures every frame or mistake diagnostics overhead for baseline performance.

Every feature needs an activation table: implemented production path; default/automatic guard; exact fallback; native evidence; hardware/game evidence still absent. Do not label a disabled prototype as a delivered optimization. A higher-risk feature can remain experimental while independent validated fixes ship; record that honestly.

### Candidate-ready handoff

On your integration branch publish delivery/09-integration/handoff.json, inputs.lock.json, integration-ledger.json, feature-matrix.json, test-results.json and REPORT.md. Record patch count/tree, wiring edits, all excluded components and unresolved target-GPU gates. Confirm no stray files from user game installations or reports were committed.

Do not publish a release or move performance/7900xt-4k. Lane 10 starts from your exact integration commit, independently checks it, runs Windows CI, and handles publication. End with a link to the immutable integration commit and explicit readiness, so the user can start prompt 10 without any Git work.
