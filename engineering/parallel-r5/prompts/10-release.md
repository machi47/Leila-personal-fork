# Prompt 10 — Independent qualification and GUI release

Lane: 10-release. Submission wave: 4. Branch: parallel/r5/10-release.

Only root delivery directory for workers 01–08: engineering/parallel-r5/delivery/10-release/.

Dependency handoffs: parallel/r5/09-integration. Resolve exact commit snapshots.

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

Create parallel/r5/10-release from the exact completed 09 integration commit. This overrides the earlier workers-only instruction to branch from parallel/r5-base. If it already exists, inspect and continue its work without overwriting it.

The workers-only delivery restriction does not apply to your required integration/qualification edits. You own the shared files at this stage, after prior workers have finished. Preserve their receipts and exact source attribution.


## Assignment

You are the independent qualification and release owner. Read the completed lane-09 integration handoff, resolve its exact commit, and create your work branch from THAT commit, not the frozen 84-patch baseline. Do not redo all optimization research or wait for the user to assemble anything. Validate the actual candidate, fix concrete blockers in your branch and deliver one downloadable GUI EXE when its required build gates pass.

### Independent review

Check inputs.lock.json against lane artifacts and compare the integrated engine tree with a fresh hash-checked reconstruction. Inspect the highest-risk boundaries: producer snapshot/alias/queue/fence ownership; descriptor generation before raw guest-handle reads; IOCP cancellation and reclamation; async result consumption and reentrant block reuse; XMA marker boundaries; native-half rounding, denormals and capability/cache identity. Confirm that failed/missing native tests were not reported as passing and required test selectors actually run nonzero expected counts.

Verify production activation and fallbacks, not merely presence of new source. Classify each component as active/eligible, experimental-gated, or excluded. Retain a complete stable fallback for cases it supports. Do not silently enable a feature requiring unavailable semantic proof. Conversely, do not turn all useful changes off just because game FPS is still unmeasured.

### Preserve the user's installation contract

The release must be the GUI leila.exe embedding the matching optimized runtime AND diagnostics/replay helper, not the internal CLI with the same basename. It must reuse the current installation folders and saved Series X/3840x2160/FSR choices. Runtime unpack and any required shader preparation stay automatic. Do not require game unpack/rebuild, deletion of caches, console commands, compiler installation, a profiler, or a GitHub token on the user's PC.

Check periodic ZIP requests about every 15 minutes after the game process starts, final ZIP after normal exit/Stop/ordinary crash, and recovery after launcher interruption where owners are known dead. Packaging has an actual 448 MiB cap. Preserve Show diagnostics and meaningful failure states. A power loss or disk failure cannot guarantee a complete report; do not promise it. Do not publish personal gameplay evidence to GitHub automatically.

### Native build and release

Use the existing Windows candidate workflow and exact source/provenance gates. First finish fixes and review the complete candidate on your branch. Then fetch performance/7900xt-4k, verify its head and preserve any concurrent user work; merge with a lease/fast-forward path, never force push. The user has authorized building and publishing this fork's candidate. Do not ask again solely because the last step is a release.

If the existing workflow can safely run against the qualification branch, use that to check before promotion. Otherwise preserve its current exact-source promotion protocol; merging the finalized candidate to the performance branch starts the existing authorized build/publish process. Do not publish manually around a failed gate. Do not let worker branches dispatch independent releases.

Run and inspect required native CPU, shader/DXIL, concurrent alias/guard, DirectStorage, pipeline/cache, capture/launcher and release-promotion checks. Run new lane selectors. WARP SM6.6 was unavailable in the previous hosted runner; check actual capability and record unavailable honestly. Hosted Windows compilation is not target Radeon or gameplay acceptance.

Build and verify the complete GUI artifact. Validate AMD64 PE32+, GUI subsystem, exact source commit/tag, prepared engine tree, full patch inventory, embedded runtime/helper metadata, features, asset size and SHA-256. Confirm that the published bytes match the tested candidate and that the direct download link works. Retain existing successful releases for comparison/rollback. Use a clearly described experimental prerelease if actual Radeon/game validation is absent.

### Performance/report handling

If the user has supplied a new diagnostic ZIP to this chat or an explicitly authorized artifact is present, inspect its build identity and coverage before drawing conclusions. Otherwise state that the user run is outstanding. Do not search other chats/private files for it or publish it. Compare rendered-frame distributions in milliseconds, stalls, work/bytes, resource pressure, crashes, and active paths; distinguish FG/display presents from rendered FPS. Diagnostic captures can perturb timing. GPU BUSY is a queue-empty estimate, not an isolated shader timing.

### Complete deliverable

Publish the exact successful GUI release, then commit final build/publication evidence and update the user-facing installation guide and feature matrix. Give the user the direct EXE link, short installation/run instructions, active changes, exclusions, whether shader preparation will rerun, automatic-report behavior and precise unmeasured limits. No unsupported 'best fork', +30 FPS or 60-FPS claim. If a required gate cannot be fixed, retain a concrete tested candidate/diagnosis and name the blocker instead of publishing an unverified binary.
