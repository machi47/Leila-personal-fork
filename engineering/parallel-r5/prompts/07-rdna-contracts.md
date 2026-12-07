# Prompt 07 — RDNA3 rendering and shader semantic research

Lane: 07-rdna-contracts. Submission wave: 1. Branch: parallel/r5/07-rdna-contracts.

Only root delivery directory for workers 01–08: engineering/parallel-r5/delivery/07-rdna-contracts/.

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

Build the semantic and hardware evidence needed to reduce the actual shaders executed on the RX 7900 XT. Your first customer is lane 03's native-half lowering; your second is lane 09's acceptance matrix. Research must end in runnable kernels/oracles and exact compiler decisions, not a list of GPU optimization slogans.

### Start from verified remaining work

At the frozen engine tree, emit/bitcode.rs::TypeDef lacks a Half variant. Lower::packed16 expands half operands to f32 through legacyF16ToF32, performs f32 operations, converts with legacyF32ToF16 and repacks. Separate round16 mode analysis and rounding helpers exist. Determine which transformations can preserve console semantics rather than assuming native half is interchangeable.

Do not repeat the already shipped BDD/worklist, convergence cache, int-address/BVH load or pipeline sharing improvements. Distinguish compile-time CPU reduction from GPU shader execution reduction.

### Required research and executable proof

1. Read Microsoft's true 16-bit scalar type and SM6.2 contracts, AMD's console-generation and RDNA3 ISA references, the RDNA performance guide, relevant DXIL operations/metadata and current compiler source. Model signed zero, NaNs, denormals, rounding modes, saturation/clamp order, high/low lane selection, modifiers and output packing.
2. Create an opcode eligibility matrix for packed add/multiply and any additional justified operations: supported semantic modes, host features, exact rounding boundaries, reasons to decline and required cache identity. FMA requires a separate contract; do not equate fused and unfused evaluation.
3. Write an independent reference for half conversion/arithmetic using existing reliable exact/soft-float facilities where suitable. Exhaust the 65,536 half encodings for unary conversions; cover boundary, tie, NaN, underflow, overflow and structured/random operand pairs. Avoid unbounded all-pairs tests. Do not use the current translator as the only oracle.
4. Supply small self-authored HLSL/DXIL-compatible kernels and fixtures that distinguish the old expansion from a valid native-half sequence. Include known counterexamples to invalid contractions and unknown CFG rounding joins. DXIL validation and real GPU execution are separate evidence levels; record unavailable tooling accurately.
5. Investigate wave32/wave64 boundaries and software BVH traversal as future work, with exact references to current lower/intersect paths. A supported wave size is not proof that cross-lane semantics can change. A hardware ray-query feature is not proof that the console BVH representation matches DXR. Do not build a competing translator or hardware-RT port in this lane.
6. Use public GTA V/RDR2 rendering work and any direct GTA VI technical evidence to form a pass/consumer hypothesis map: geometry, material/descriptor reads, shadows/lighting, post processing, temporal resources and upscaling. Label older-title knowledge and inference separately. Trailer pixels cannot identify a precise shader opcode, queue or internal structure.
7. Define how final Radeon ISA, register pressure, spills, memory traffic and timings would accept or reject a candidate. Do not turn instruction-count reduction or theoretical occupancy into an FPS prediction. The user's existing automatic ZIP may contain selected shaders/resources, not every shader, pass or hardware counter.

Primary starting points:
- https://github.com/microsoft/DirectXShaderCompiler/wiki/16-Bit-Scalar-Types
- https://github.com/microsoft/DirectXShaderCompiler/wiki/Shader-Model-6.2
- https://github.com/microsoft/DirectXShaderCompiler/blob/main/docs/DXIL.rst
- https://gpuopen.com/learn/rdna-performance-guide/
- https://gpuopen.com/learn/occupancy-explained/
- AMD's published RDNA2/RDNA3 ISA manuals and versioned machine-readable ISA where applicable.

### Required artifacts

Within your delivery directory create sources.json, opcode-contracts.json, hypotheses.json, acceptance-matrix.json, kernels/, oracle/, fixtures/ and REPORT.md. Every proposed compiler rule must identify its current Leila function, semantic precondition, counterexample, work removed and required test. Include an immediately consumable NATIVE16-CONTRACT.md for lane 03, and the smallest exact capability/cache wiring requirements for lane 09.

Run the bounded CPU oracle and all available compiler validation. Keep raw failures and unsupported cases. Do not alter production source, settings, wave size or precision. A disproof of a broad native-half optimization must still yield a narrower legal subset if one exists; report no legal subset if that is the actual result. Supply functional tests and decisions, not invented certainty.
