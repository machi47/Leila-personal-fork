# Close the measured movrel gain before the smaller uniform-branch experiment

Reviewed repository head: `7d83d1f7f2ac4bc2b1559936d4300a8a68db13e2`.

## Priority and observed result

Plan127 measured the movrel-window candidate at 23.26/23.12 FPS versus 21.70/21.94 FPS, with GPU list time 37.09/37.15 ms versus 40.15/40.06 ms. This is a +1.37 FPS candidate, not yet an accepted quality-preserving gain. Its hottest affected shader, `7b2c3c1d` (`CS_ShadowTileBalanceRTCost`), still lacks an observed-output comparison on native data.

Plan130 currently puts the ActivateRays RGA experiment, warm-ups, a uniform-branch ABBA and a metered run before that outstanding native capture. Reverse that priority: first make and validate the capture, then close the movrel output question; run the smaller uniform-branch experiment afterward. Its own published estimate is about 0.3 ms in a 0.57 ms shader.

The user has explicitly said `continue` after the stopped-job question. Persist that authorization for the named jobs, use bounded concurrency, and do not ask for the same authorization again unless a new stop or materially different action requires it.

## Existing comparison does not close the target

The f111 comparison executed 132 commands with changed pipelines. Only 13 commands changed compared bytes, covering two other shaders. The other 119, including the two `7b2c3c1d` dispatches, changed no compared pieces. Matching the final f111 picture was also non-discriminating: skipping the target shaders left that picture unchanged.

The current native n164 replay runs deterministically after the castable-view repair, but reports poor recorded-picture fidelity (12.9 dB) and zero compared pieces for all 180 changed commands. These results cannot accept the target shader merely because A and B agree.

## A second capture gap remains beyond page buffers

Verified source chain in `engine/base-d/crates/leila-gpu/src/replay/`:

1. `record.rs::device_rest` (around lines 881–898) puts `ID3D12Device10::CreateCommittedResource3` in the unrecorded-method list. The same list excludes reserved-resource creation, and `queue_rest` excludes tile mappings.
2. `record.rs::Recorder::resource` (around lines 467–477) registers every resource whose creation was missed as `Place::BackBuffer`.
3. `snap.rs::Capture::snapshot` (around lines 459–466) skips initial GPU contents for every `Place::BackBuffer` resource.
4. Candidate patch 0090 repairs replay resource creation for those unknown castable textures. It does not repair the recording classification or recover input contents already omitted from n164.

Therefore disabling page buffers removes one known unsupported path, but does not establish that a new capture includes the initial contents of the 59 castable textures whose creation was missed. These omissions may or may not affect a particular target's dependency chain; that must be established rather than assumed.

## Bounded implementation needed

Implement recording of the actual `CreateCommittedResource3` path used for these castable textures:

- Register the method in `record.rs::device_table`, remove it from `device_rest`, and forward the exact call through the existing `own!` pattern.
- On successful creation, register a committed resource with its actual heap properties/flags, clear value, resource descriptor, initial barrier layout and castable-format list. Do not classify it as a swap-chain back buffer.
- Preserve the new creation metadata in the capture and replay it through `CreateCommittedResource3`. The current wire schema's `Place::Committed` stores only heap properties/flags; `Desc` is the older resource description, and `made_in` stores legacy resource states. A blind cast from barrier layout to legacy state or silently dropping formats is not a correct general implementation.
- For the observed COMMON-layout, non-feedback texture path, connect it to the existing snapshot/restore machinery so the input bytes are actually captured. Unsupported layout/feedback/protection cases should be explicitly reported rather than silently called faithful.
- Keep old capture decoding supported. A new tagged placement variant or explicitly versioned compatible metadata is sufficient; do not reinterpret old bytes in place.

This is a bounded recorder repair. It is not a request to add all sparse-resource recording before evaluating movrel.

## Acceptance of the measured candidate

Use a current native capture in which the relevant target has observable output and the input resources it depends on are present. The A replay must faithfully reproduce the captured input/output baseline. Confirm that the target pipeline was actually substituted in both arms, compare its outputs immediately after the target dispatch using the existing A/B/A/A mode, and compare downstream shadow results where relevant. Treat incomplete capture, absent target execution, no observable target data, or unstable compared data as inconclusive.

Do not replace this gate with another all-pipeline performance series. The performance comparison is already recorded; the remaining question is whether its saved time comes from equivalent work.

## A useful correction to the existing comparison report

Patch 0088 adds `differ_shaders` in `replay/play/diverge.rs`. It increments the `exact` list count even when all changed commands have zero observed changes, and always returns `Ok(())` after printing results, including differing results. If scripts use its exit code or its `exact` wording for acceptance, distinguish `different`, `equal with observed coverage`, and `inconclusive` per pipeline. A target-specific acceptance mode should fail on missing substitution, missing observable coverage, incomplete capture, or a stable A/B difference. A generic exploratory mode can keep reporting without failing.

## Source audit of movrel itself

Patch 0084 stores the register window into a thread-private array, clamps out-of-window indices to a separately initialized sentinel slot, applies the execution guard at the selected store, then loads the register window back. This read-through found no definite semantic bug in that logic. The focused test exercises reads, writes and out-of-window indices, but does not replace native-data coverage of the shader responsible for the unexpectedly large downstream timing change.

No Windows build or GPU validation was performed by this review. A full capture-hook patch was not fabricated: the wire-format and barrier-layout contracts need implementation and verification in the Windows tree.
