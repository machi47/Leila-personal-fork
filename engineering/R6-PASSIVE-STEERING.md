# R6 standing owner steering: reconstruct the execution path, not Leila's surface

**Owner direction, 2026-12-08.** Applies continuously to the active R6 goal on `dev/r6-critical-path` and associated local engine worktrees. This is an adversarial decision filter, not a separate assignment. Read it at substantive checkpoints and after context loss. Do not restart the architecture survey or stop the current productive implementation merely to ingest this note.

**Checkpoint discovery update, December 11:** Read the latest fork `CLAUDE.md` along with this document. At the existing checkpoints, review newly created and updated issues, including new comments on previously read issues, using the last checked timestamp/comment IDs to avoid rereading unchanged history. Record substantive acknowledgments in the existing checkpoint. Distinct new implementation tasks receive separate issues; issue #1 links them. An already implemented request does not need a duplicate issue.

## Active execution correction — 2026-12-11, issue #9

The owner requires **60 genuinely rendered FPS at native 3840×2160 internal resolution, with the required picture quality preserved**. Current benchmarks still omit RT work. A material intermediate gain of +5–10 FPS from approximately 22 FPS needs **8.42–14.20 ms less whole-frame time**.

The earlier allocator/movrel-qualification order is complete. The allocator defect was real but lacked an FPS-impact case; its comparison was neutral. The earlier +1.37 FPS movrel result was skipped shadow work; the corrected narrow mode contributes about +0.15 FPS. Preserve the useful fixes and their results. They do not satisfy the requested material intervention.

**Immediate priority: [issue #9](https://github.com/machi47/Leila-personal-fork/issues/9), a bounded qualification of the existing GPU-local page path, followed by implementation selected at the required frame-time scale.** This is an unresolved opportunity, not an established 5 FPS fix.

1. Preserve an already-running candidate and its result. Do not automatically begin another narrow shader campaign. The earlier global plain-legacy-multiply diagnostic saved roughly 2.9 ms of GPU-list time but only 1.6 ms of whole-frame time. The selected-pixel speculation proposal has not established a substantially wider effect. Treat it as secondary unless such a mechanism is demonstrated.
2. Resolve the placement question previous comparisons did not exercise. Default mode 3 explicitly places direct window tiles in system RAM; the existing mode 4 supplies a GPU-local read cache. Use existing native captures/resource bindings to identify expensive consumers, verify actual local admissions and the relevant coherence path, then make one matched comparison. Reuse qualifying unpublished local evidence if available. Do not build a duplicate cache or a new profiler.
3. If the cache admits nothing, distinguish missing candidates from residency refusal. Correct a demonstrated accounting/admission defect or justify exchanging colder residency inside the total budget. A correct pressure gate is not a bug; do not bypass it. Allocated GB, descriptor coverage and the cache's estimated saved-ms field do not establish PCIe traffic or saved frame time.
4. Choose one substantial mechanism or a small explicit combination of nonoverlapping savings across shader representation, residency, ownership and synchronization. Individual changes need not each save 8.42 ms, but a small prerequisite must name the larger mechanism it unlocks. Preserve native quality and measure the whole frame; GPU-list savings alone are not delivered FPS.
5. Keep the conclusion proportionate. The old approximately 38 FPS calculation is not a hardware ceiling, and hardware specifications do not prove an exact 5–10 FPS opportunity. Neither a zero-activation comparison nor a crashed diagnostic closes an unexercised architectural path.

Use the existing checkpoint for actual activation, affected consumers, native result and implementation/disposition. No additional reporting framework or repeated architecture survey is requested. Stop expanding a candidate once the relevant decision is settled. The detailed source findings and bounded fallback are in issue #9.

Existing execution constraints continue: one RGA compiler process at a time for the large shader; honor memory-pressure stops and account for capture memory. Carry forward the owner's existing resume authorization for the same authorized jobs; a new restriction or materially different action is assessed separately.

## 1. Reset the performance interpretation, not the project

The reported NOFG gameplay result moved from 20.02 to roughly 26.75 rendered FPS. The largest individually measured gains came from enabling existing dedicated relay-copy and raw constant-buffer mechanisms. The per-lane relative-register waterfall lowering is a real compiler change. The physical-section M1 prototype is real implementation work but unsafe as currently written and disabled. These are valuable findings, not evidence that the architecture is efficient or the hardware ceiling is close.

At 26.75 rendered FPS, approximately 37.38 ms remains per frame; the 60 FPS target permits 16.67 ms. Recovering that difference requires about 55% less critical-path duration. The owner's larger ambition is radically higher throughput, potentially tenfold where demonstrably feasible. Treat that as an exploratory ambition, not a proven hardware capability or an excuse to miscount frames. The primary acceptance objective is stable 60 genuinely rendered FPS at native 3840×2160 internal resolution with the required picture quality preserved; continue toward higher proven attainable performance. Historical quality-upscaled results are separate baselines. FG never counts as rendered-performance closure.

## 2. Reason backward from the title and the actual hardware

The existing compatibility pipeline is not a specification. Begin with a title-side operation, its observable execution contract, and the shortest valid path to this machine's capabilities. Map the intermediate representations and dependencies only as far as needed to decide what to remove. Ask why a stage exists, what would break if it disappeared, whether its output is required by the title or merely by another compatibility stage, and whether eliminating both stages is possible.

The machine has a Ryzen 7 7800X3D (8 Zen 4 cores, 16 threads, 96 MB L3), Radeon RX 7900 XT (84 RDNA3 CUs, 20 GB local GDDR6, ~800 GB/s peak local bandwidth, 80 MB Infinity Cache), 64 GB DDR5, Windows 11 and native AMD drivers. The Series X uses an 8-core Zen 2 CPU, 52 RDNA2 CUs and 16 GB shared GDDR6 (10 GB at 560 GB/s and 6 GB at 336 GB/s). The desktop GPU alone has more installed memory than the entire console; aggregate installed capacity is 5.25 times higher. This is a large opportunity for specialization, not a universal throughput multiplier. The machine also has distinct CPU/GPU memory domains, PCIe transfer/coherence costs and differences in console-specific storage, execution and platform features.

For each significant path decide which processor actually produces and consumes the data, which memory domain should be authoritative, which layouts and visibility guarantees are required, what can stay resident, and which stable transformation can happen once rather than every frame. Treat the faster CPU, cache capacities, local GPU bandwidth, independent memory pools and abundant capacity as architectural design resources. Do not blindly reproduce the console's physical topology or assume all installed memory is available as VRAM.

## 3. Acquire decisive information directly

Use accessible actual title executable imports, instruction sequences, retained names and metadata, shader containers, accessible asset structures, allocation/mapping APIs, command/resource descriptors and measured hardware execution. Do not infer the title's intent exclusively from a slow Leila function or old RAGE versions. Distinguish observations from hypotheses. Preserve original files and protections; read-only local analysis is authorized, not protection circumvention.

Before another manually reconstructed table or speculative trace, ask whether a reusable parser, index, converter, compiler probe, native API test, symbolic mapping or resource-lifetime graph can answer the question more directly. Exploit existing offline shader tooling and RGP/RGA/PIX/ETW where supported. Bind each information-acquisition effort to a concrete implementation decision; stop acquisition when that decision can be made. Avoid spending the allowance repeatedly collecting already-known facts or rebuilding test infrastructure.

## 4. Challenge complete subsystems, not individual knobs

These are candidate architectural directions, not a checklist to complete mechanically. Select and implement the best justified vertical slice now, and expand when evidence supports it.

**Physical memory and resource representation.** Consider canonical generation-qualified physical-page identity, canonical resources with multiple descriptor views where legal, sparse/reserved backing, GPU-authoritative ranges, independently CPU-authoritative ranges, immutable converted resources, owned versioned publications, selective CPU materialization and direct GPU forwarding. Exchange memory capacity for fewer recurring conversions, copies, barriers and CPU/GPU dependencies. Use CPU-visible local memory or upload heaps only for eligible producers with documented access constraints. Keep frequently consumed GPU data in suitable local memory; distinguish residency, reservation, mapped coverage, unique physical bytes, and actual traffic. Do not blindly maintain identical copies or make global fault-driven synchronization the sole replacement architecture.

The M1 shared-tile prototype is a useful experiment, not an accepted ownership architecture. Read the independent review at branch `dev/r6-session-repair`, `engineering/r6-session-audit/m1-candidate-memory-review.md`. Do not re-enable it before establishing allocation-generation identity, alias owner activation/barriers and cross-queue ordering, exact version-checked delta propagation under appropriate synchronization (or a canonical-resource design that eliminates that propagation), and real chunk-budget admission/retirement. Independently test newer CPU writes, remap/handle reuse, partial ranges, pending transfers, alias hazards and fallback. Preserve the experimental source. Replace it rather than patch around a defective premise if a more direct representation is justified.

**Command and synchronization architecture.** Recover actual producer/consumer dependencies, access scopes, queue ownership, and lifetime. Explore canonical dependency IRs, command templates, precise resource states, batched translation, parallel preparation and the removal of per-command mediation. Separate GPU completion from CPU visibility, command allocator reuse, mapping lifetime and CPU-to-GPU publication. Thousands of barriers/cache invalidations/command buffers are evidence worth investigating, not permission to skip necessary synchronization. Earlier RGP figures are from an older captured frame; acquire updated evidence and do not add overlapping durations. Test reductions using exact access/alias contracts and independent correctness oracles.

**Shader/compiler architecture.** Treat original console ISA, translated IR/DXIL and actual RDNA3 ISA as distinct. Exploit existing offline runtime-exact translator/corpus and hardware tools. Investigate systematic changes to uniformity and range analysis, representation of scalar/vector state, register lifetimes, relative indexing, wave semantics, packed arithmetic and resource addressing across shader families. If the current IR cannot express original semantics efficiently, evaluate a specialized lowering or alternative compiler/backend rather than accumulating unrelated peepholes. Preserve NaN, zero, rounding, lane, memory and control-flow contracts. Build independent oracles and compare actual compiled and executed workloads. Do not treat reduced static instructions or estimated occupancy alone as an FPS result.

**CPU, DLL/API mediation and preprocessing.** Profile exclusive CPU work rather than waits masquerading as compute. Consider generated native fast paths, reusable descriptor/ABI metadata, immutable asset/layout preparation, content-addressed decoding/conversion, persistent caches, and completion-driven streaming. Preserve version and capability identity. Use existing native tooling and stable inputs; build a supporting converter, library, runtime or new execution framework if it eliminates an entire repeated transformation. EXE/DLL/language/API choice by itself is not an optimization; justify the actual removed work.

## 5. Establish the affected work and act at the required scale

Use existing native evidence first. A diagnostic that removes a suspected cost can establish sensitivity for the exercised workload; a non-equivalent transformation, a crash before gameplay, an unchanged backing path or a static-instruction extrapolation does not establish an exhaustive ceiling. Keep diagnostic omissions separate from accepted optimizations. Obtain only the missing quantity that changes the implementation decision; do not let one unavailable profiler halt productive work.

Select substantial vertical slices based on expected critical-path impact, correctness feasibility and measured activation. Complete the producer-to-consumer execution path, not just a new allocator, switch, counter or declaration. Keep conservative fallback and prove its boundary. When a small change unlocks a genuinely large effect, retain it, but do not substitute a collection of such changes for solving the larger architectural problem. Neither diff size nor token consumption is a success measure.

## 6. Continuous decision filter

At each substantive checkpoint, silently challenge the proposed next action:

- Is the work a required title operation or an artifact of Leila's present representation?
- Is there a more authoritative source of information or a reusable acquisition tool?
- Can the entire operation disappear, be fused, or happen offline?
- Does the proposed design exploit the differences between these two hardware architectures, rather than merely accommodate them?
- Does the change generalize across significant live workloads? Can the real eligible coverage be measured?
- Is this approach being chosen because it is easy rather than because evidence makes it superior?
- Does this investigation unblock a specific implementation decision, or merely defer construction?
- Is the previous failure already recorded? Can a fundamentally different approach bypass it?
- Are we progressing toward a compiled, activated, independently validated production mechanism?

If the answer exposes a weak approach, change the action, not just the explanation. Avoid repeated survey/reporting turns. Keep the existing goal active; immediately resume substantial implementation.

## 7. Evidence, preservation, completion

Preserve relevant integrated R5/R6 work and the latest conservative candidate. The older playable engine is a historical regression control only. Use isolated candidates, compatible caches and the established benchmark infrastructure. Keep proprietary title data, personal settings and diagnostics local. No force pushes, unapproved release publication, original-game changes, security weakening or unsupported kernel drivers.

Every accepted architectural milestone needs committed cumulative production source, native correctness tests (including negative/fallback cases), an exact compiled candidate identity, runtime activation/coverage, and comparable NOFG rendered gameplay measurements at the same settings and comparable scenes/cache warmth. Separate CPU exclusive work, waits, GPU execution and presentation; report frame-time distributions. A component result can justify a next step but is not gameplay proof. Defer visual-only and FG work unless essential to correctness or measurement. Do not substitute instrumentation, switched defaults, or diagnostic omission for the requested architecture.

There is **no owner-imposed elapsed-time, turn-count, token-budget or implementation-complexity limit**. Use the full included subscription allowance productively; persist engineering state and resume after provider limits when available. Do not buy credits or incur separate API charges. Do not end a turn just because the next action has been identified. If one mechanism is blocked, execute another productive path unless a genuine external blocker prevents progress. Do not describe incomplete work as completed.

This note supersedes the stale twelve-hour limit in earlier instructions. It supplements the active reconstruction specification without replacing its correctness and isolation constraints.
