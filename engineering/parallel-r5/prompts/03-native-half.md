# Prompt 03 — Native half shader execution

Lane: 03-native-half. Submission wave: 2. Branch: parallel/r5/03-native-half.

Only root delivery directory for workers 01–08: engineering/parallel-r5/delivery/03-native-half/.

Dependency handoffs: parallel/r5/07-rdna-contracts. Resolve exact commit snapshots.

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

- crates/leila-shader/src/**
- crates/leila-shader/tests/**
- crates/leila-shader/examples/**


# Assignment 03 — Native half arithmetic with explicit equivalence contracts

Begin in wave 2 after assignment 07 has published its RDNA/rendering contract handoff and counterexample fixtures. Read that artifact at its exact committed revision. Implement native 16-bit shader arithmetic through the actual translator, with conservative eligibility and a complete existing-path fallback. This work targets shader execution expansion, not another general compiler-cleanup pass.

## Exclusive production ownership

You own `crates/leila-shader/src/**` and shader-specific tests/examples. Your primary files are `emit/bitcode.rs`, `emit/bitcode/opt.rs`, `emit/lower.rs`, `emit/lower/round16.rs`, `emit/shader.rs`, `emit/mod.rs`, and the existing native shader harness. Avoid unrelated rewrites within that broad ownership.

GPU capability-query and translation-cache call sites outside this crate are integration attachments for assignment 09. Do not edit GPU runtime, descriptors, launcher settings, recipe/provenance files, or shared build scripts. Define a small explicit capability/contract input with a conservative default, preserving current callers until the integrator supplies verified capabilities. Do not infer support solely from a GPU name or Shader Model number.

## Established starting behavior

`emit/bitcode.rs::TypeDef` has `Float` and `Double`, but no half type. Constants, casts, serialization, optimizer handling, and feature metadata consequently lack a complete native-half representation. `Lower::packed16` processes each packed half by calling `legacyF16ToF32`, calculating in f32, calling `legacyF32ToF16`, masking, and repacking. `Lower::round_half`, `f16_nearest`, and `f16_toward_zero` already express mode-sensitive conversion behavior, while `packed16` directly calls the legacy conversion. `emit/lower/round16.rs` already analyzes mode flow through the CFG.

The opportunity is to remove eligible conversion/arithmetic expansion and preserve half values across proven chains. The existing behavior and the console instruction specification are distinct references: agreement with an existing approximation alone does not prove console fidelity. Do not relabel the already-completed integer BFE, packed integer wrapping, multiply-high, wide MAD, BDD, or convergence-cache changes as new work.

## Required implementation

1. Add a real half type, exact half constants, required typed casts, LLVM bitcode serialization, and corresponding DXIL declarations/feature metadata. Audit every `TypeDef`, constant, cast, operand-width, folding, census, and validator match affected by the new type. Optimizers must not silently treat a half as f32 or reinterpret its constant bits. Validate minimal standalone half shaders before changing instruction lowering.
2. Consume assignment 07's per-op semantic matrix. Encode eligibility as a testable production decision: instruction variant, mode, selectors/modifiers, required rounding, exception/denormal handling, and actual host capability. Unknown information refuses the native path. Start with the smallest useful proven subset, such as eligible packed add/multiply; preserve the existing path for every unsupported operation.
3. Integrate eligible emission into `Lower::packed16` and relevant conversion sites. Preserve high/low input selection, negation, signed zero, infinity, NaN handling, subnormal transitions, clamp order, result packing, and intermediate rounding. Explicitly test CFG mode joins and unknown modes. Do not add blanket fast-math, flush-to-zero or wave-size changes. Do not demote title FP32 operations or storage to FP16. Native-half casts may implement operations already specified as half while preserving their exact rounding boundaries.
4. Retain native half values across a proven chain when this removes conversions without crossing an observable bit reinterpretation, mask/merge, required rounding boundary, memory effect, or control-flow ambiguity. Start within a basic block; expanding across CFG edges requires additional proof. The old lowering remains available for A/B comparison and conservative fallback.
5. Treat FMA/fmac and min/max as separate contracts. Half FMA cannot replace a multiply/add sequence solely because both look numerically similar. If the native operation cannot reproduce console-visible behavior, retain the current representation for that site and report the exact refusal condition.
6. Include capability and semantic-contract version in the shader-side identity exposed to integration. Attach precise external changes needed to extend GPU cache identities and host capability publication; unknown capability selects the old path. Reuse existing cost/evidence facilities for accepted/refused sites and emitted expansion, without changing shared diagnostics schemas independently.

## Required proof and performance evidence

Use assignment 07's self-authored instruction fixtures and independent references. Exhaust all 65,536 half encodings for unary conversion. Cover structured binary/ternary boundary pairs, seeded stratified random inputs, halfway ties, overflow, underflow, both zero signs, infinities, signaling/quiet NaNs where relevant, selector permutations, clamp/negation combinations, and divergent mode joins. State the supported comparison semantics explicitly; do not quietly exempt failures by widening tolerances after observing them.

Test before and after optimizer passes. Round-trip emitted types/constants through the real serializer and run DXIL validation. Extend the existing Windows dispatch/readback harness to execute native and legacy candidates on identical buffers with guard regions, recording adapter, driver, capabilities, shader identity, and exact completed cases. A WARP-only result is distinct from Radeon acceptance; unavailable SM/capability support and zero-test selection must be recorded as unavailable or failed, never passed.

Benchmark complete representative kernels, including conversion-heavy and already-efficient controls. Report serialized DXIL, emitted operation mix, compilation cost, and actual GPU timings where available. When Radeon tools are available, compare ISA, VGPR/SGPR use, spills, LDS and occupancy for the exact same entry point and pipeline. Fewer IR instructions or smaller DXIL alone do not prove lower GPU time. Keep measured microkernel gains separate from the user's game FPS.

Deliver a working conservative implementation even if only a subset qualifies. Keep unvalidated or semantically unresolved paths gated off; do not turn an unfinished optimization into a silent visual change. Include a complete fallback, actual test receipts, unsupported-mode counterexamples, external integration attachment, and an eligibility/readiness matrix that assignment 10 can use without rediscovering your reasoning.

Primary contracts to verify against the research handoff include Microsoft's `16-Bit-Scalar-Types` and `Shader-Model-6.2` documentation, the applicable AMD console ISA instruction semantics, and AMD's RDNA performance guidance. Those sources constrain implementation; they do not establish which instructions dominate GTA VI. No title shader, game file, or universal FPS improvement is assumed.
