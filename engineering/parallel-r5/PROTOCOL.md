# Independent-chat protocol for Leila round 5

This campaign uses five implementation workers, three research workers, one integration owner and one independent qualification/release owner. Workers communicate only through immutable GitHub artifact snapshots. The user pastes prompts and tests the GUI; no user-managed rebase is required.

## Baseline and identity

The source baseline is ab1c98144a06a684cceb48fa603e9a0bfddbf852. The current GUI release was built from 6e87875f4695522371f07fb1288ed39900d00cf8. Both use the exact prepared engine tree b0823df7f44df05c771124b520a733542162b979 and the 84-entry patch recipe. parallel/r5-base is an immutable campaign-instructions anchor with unchanged runtime inputs. Worker branches start there. The release branch starts from the completed integration commit instead.

Read the actual source recipe. scripts/prepare-candidate.ps1 reconstructs and verifies the source on Windows; other environments may reproduce the same copy, SHA-256 verification, ordered git-am and tree comparison without changing the recipe. Native Windows validation remains a separate gate. No worker should assume a scratch checkout from another conversation exists.

## Submission waves

1. Start 02, 04, 05, 06, 07 and 08 concurrently. Their source defects/assignments are already concrete and independent.
2. Once the first group has committed final handoffs, start 01 and 03 concurrently. Lane 01 consumes research 06/08 and reads 02's public boundary notes. Lane 03 consumes research 07. If a required research contract remains unresolved, complete that prerequisite before enabling a dependent mechanism; do not guess it.
3. Once all eight handoffs are available, start 09. It locks exact branch commits, merges only namespaced delivery artifacts, then integrates the engine changes and shared wiring. It resolves any remaining integration work itself.
4. Start 10 from 09's completed candidate-ready commit. It independently checks/builds/publishes and returns the GUI EXE.

These are completion gates, not arbitrary delays in minutes. Do not leave agents sleeping for hours. If interrupted, resume the same chat and branch. A partial packet may be inspected but must not silently count as an implementation success. Start the next group from visible handoff links; no transcript aggregation is needed.

## Why namespaced patch packets

This repository vendors an engine base plus ordered patches. Ten agents independently adding patch 0085 and rewriting preparedEngineTree would conflict even if their runtime files were disjoint. Therefore workers 01–08 write only engineering/parallel-r5/delivery/<lane>/**. Runtime diffs live there as ordered patch files. Lane 09 alone installs/renumbers them under engine/patches and regenerates shared metadata.

Each worker's root Git branch is a delivery envelope; its reconstructed engine has a private Git history. Export genuine git-format-patch output with complete context and binary changes only when independently justified and license-safe. Include all owned source/test changes and hash every payload. New filenames should be lane-specific when possible. No direct edits to engine/base-d. No cross-worker cherry-pick, merge or rebase needed before integration.

## Ownership

campaign.json lists exact engine path globs per engineering worker. Prefix /** means descendants; a listed exact file is owned only by that lane. Research lanes own their delivery models and fixtures, never production paths. Module declarations, Cargo files, capability/cache integration, diagnostics schema, manifests, CI and global docs are shared integration work.

An integration attachment is a complete minimal patch or actual replacement function, with exact target paths and prerequisite order. The worker applies it temporarily when testing. It is not permission to modify that shared file in the root delivery branch. Lane 09 validates and reconciles overlapping attachments deliberately; it does not treat whitespace-clean application as proof of semantic compatibility.

### Specific cross-lane contracts

- Storage 04 retains source requests/buffers and publishes through the existing physical-write interface. It must not implement a second heap/alias tracker.
- Heap 01 owns producer snapshots, staging, backing and queue/fence state as one system. Its typed-view descriptor consumer attachment is applied after descriptor 02. Binding must retain backing ownership, exact offset/extent and generation; use legal resource/alias states.
- Descriptor 02 preserves normal call shapes and strengthens generation/retirement within its module. It does not redesign fed heap backing.
- Shader 03 owns emission semantics. Device capability, full cache identity and runtime selection call sites are wired by 09. Every compile path and helper must agree on the variant; no stale shader/PSO reuse.
- Audio/async 05 must preserve current queue/provider ownership protections while making admission and result consumption linearizable. It does not edit launcher termination or storage queues.
- Research 06–08 gives versioned contracts and executable falsifiers; it does not select default runtime behavior by speculation.

## Handoff fields

handoff.json is UTF-8 JSON with schema=1, campaign="leila-r5-parallel-2026-12-07", lane, state (ready|partial|blocked), sourceBaseline, engineBaselineTree, dependencyCommits, orderedPatches, integrationAttachments, touchedEnginePaths, testedEngineTree, tests, activation, fallback, risks and artifacts. Patches/attachments/artifacts name paths relative to the lane delivery folder and include SHA-256. tests records command, environment, expected/actual counts, result and log path. Empty patch lists are valid for research; tests must still describe its executable models. Do not include the receipt's own hash or own branch commit in itself.

Workers commit the payload, then the final receipt/checkpoint on their lane branch. The integrator resolves immutable HEAD, checks ancestry to the campaign anchor, enumerates the complete changed-file set and validates every payload hash. It records those immutable commits in inputs.lock.json. A handoff is not authoritative merely because its state string says ready; claims and test logs must agree.

## Integration and promotion

Lane 09 locks inputs, validates namespaced root writes and disjoint engine ownership, applies 05→04→02→03→01 plus ordered wiring, and resolves actual shared API conflicts. It updates recipe/source tree, tests and docs exactly once. Source-free reconstruction must match the tested combined tree. If the target branch changed concurrently, preserve those commits and resolve with a checked merge; never force update.

Lane 10 is the sole publisher. It starts from 09, preserves required native gates and produces the existing GUI with both embedded executables. A successful hosted Windows build is not a measured Radeon/game result. Preserve the existing release for the user's ongoing first run, label experimental components, and give exact build identity and rollback/download links.

## Performance meaning

Track runtime work removed, bytes/copies, queue occupancy, lock-held time, CPU/GPU durations at their actual scope, memory peaks and correctness. Keep compile time, loading, steady rendering, pacing and crash avoidance distinct. The user's selected-shader capture is bounded and can perturb performance. The overlay GPU BUSY is a queue-empty estimate; shared GPU memory use is not proof of per-frame eviction. No additive FPS predictions, fidelity reductions or arbitrary barrier deletion.
