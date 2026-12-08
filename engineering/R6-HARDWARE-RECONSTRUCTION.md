# Project: Hardware-specialized reconstruction of the Leila execution runtime

(The user's specification, kept verbatim in intent; condensed where noted. Machine state lives in `R6-STATE.json`.)

## 1. Fundamental objective
Achieve a substantially more direct, efficient execution architecture for GTA VI on this PC: at least 60 genuinely rendered FPS, more where feasible. Do not polish Leila incrementally. Determine the optimal implementation for the title's actual requirements and this hardware, and construct it. Leila is a source of mechanisms and reference behaviour, not the boundary. Whole subsystems may be rewritten, replaced, fused, bypassed or moved: supporting executables, native libraries, alternative backends, specialized compilers, offline converters, generated code, runtime specialization and asset pipelines are all legitimate. Difficulty is not inferiority.

## 2. Hardware-first reasoning
- **Series X:** 8-core Zen 2; RDNA2 with 52 CUs; 16 GB shared GDDR6 (10 GB at 560 GB/s, 6 GB at 336 GB/s); console VM, resource addressing, storage and decompression.
- **This PC:**
  - Ryzen 7 7800X3D: 8 Zen 4 cores, 16 threads, 96 MB L3, AVX2/AVX-512/FMA.
  - RX 7900 XT: 84 CUs, 20 GB GDDR6 at ~800 GB/s, 80 MB Infinity Cache.
  - 64 GB DDR5; Windows 11 Pro with native AMD drivers.
- **Main disadvantage:** split CPU/GPU memory (PCIe latency, bandwidth, coherence). Solve it; don't inherit console constraints or keep blanket synchronization.
- **Questions for every decision:**
  - Which processor owns the data, and which pool holds it?
  - Who consumes it, and with what locality?
  - Can compute move closer to the data, or the result stay where it was produced?
  - Can a representation be built once and reused, or the operation run directly on the hardware?
  - Can capacity eliminate recurring computation?
  - Can recurring PCIe transfers be eliminated rather than accelerated?

## 3. Information acquisition
Read-only analysis of the actual title comes first:
- PE imports, exports and sections, strings, RTTI, call sites;
- shader metadata and bindings, archives and manifests;
- descriptors, mappings, command sequences and synchronization.

Rules:
- Never modify game files or circumvent protections.
- Build machine-readable indexes where useful.
- Separate observation from deduction, analogy and hypothesis.
- Use existing tools before new instrumentation: PIX, RGP, RMV, RGA, ETW/WPA, debuggers, counters.
- Build focused reusable acquisition tools when needed. Never repeat manual analysis a tool could do.

## 4. Explicit end-to-end execution model
For each major subsystem, map:
- the title operation and its Xbox semantics;
- Leila's interpretation and every intermediate representation;
- allocations, copies, synchronizations and ownership transitions;
- Windows and driver operations, then CPU/GPU execution and consumers.

Produce a dependency graph that distinguishes:
- real dependencies, lifetimes, visibility and physical aliases;
- artificial dependencies and repeated work;
- work that could be ahead-of-time, eliminated, concurrent, or is genuinely throughput-bound.

Ask whether each expensive stage should exist at all. Keep the graph proportionate.

## 5. Memory architecture (immediate priority)
- The title manages physical pages with scatter-mapped aliases; Leila keys GPU representations by virtual address. Replace that mismatch.
- Make physical identity, mapping generation, layout and ownership first-class.
- Evaluate:
  - physical-page-backed identity;
  - GPU-authoritative and CPU-authoritative regions;
  - immutable data and generation-aware representations;
  - explicit producer→consumer links and native heap placement or aliasing;
  - sparse/reserved resources, layout compatibility, GPU→GPU forwarding;
  - selective CPU visibility, demand materialization, bounded generation-safe retirement.
- Use 64 GB RAM deliberately: immutable caches, decoded data, metadata.
- Use 20 GB VRAM for GPU working sets.
- Consider upload heaps and ReBAR within their limits.
- Measure residency for real.
- Don't just move shadows into another heap.
- Handle incompatible typed aliases with explicit contracts.
- Don't substitute global page-fault handling for an ownership model.
- **First milestone:** an end-to-end production path for a substantial, provably eligible class of aliased or GPU-authoritative resources, then expand.

## 6. Native CPU execution and compatibility mediation
Examine:
- ABI and API mediation, COM/vtable dispatch;
- validation, descriptor construction, scheduling, locks;
- allocators, VM operations, parsing and conversion, CPU emulation of hardware operations.

Specialize, generate, cache, fuse or replace hot translation paths. Separate real compute from blocked time. Don't just add threads.

## 7. GPU execution and shader architecture
- RDNA2 → RDNA3.
- Follow the full translation path: original → IR → DXIL → driver → execution.
- For expensive real title shaders, examine: semantics, wave width, registers, divergence, occupancy, locality, synchronization, binding, expansion, spills, duration.
- Consider native half, packed math, wave specialization and RDNA3 codegen without changing semantics.
- Other IRs or backends are allowed if demonstrably superior.
- Use hardware measurements to separate workload cost, driver cost and translation cost.

## 8. Offline conversion and preprocessing
Move stable work out of gameplay, with content- and version-hashed invalidation:
- shaders and pipelines;
- layouts, swizzle, immutable assets, geometry;
- descriptors and metadata;
- archive indexes and decompression results;
- specialization.

Only where it actually affects gameplay latency.

## 9. Scheduling, synchronization and critical path
- Find the actual dependency behind each wait.
- Separate GPU completion, CPU publication, resource lifetime and list retirement.
- Evaluate dependency-driven scheduling, bounded admission, async submission, multiple queues, persistent ownership and direct forwarding.
- No excessive buffering or input latency.
- An existing switch or a lock release is not an architecture.

## 10. Storage and streaming
- Reconstruct the path: storage → I/O → decompression → publication → layout → consumption.
- Consider completion-driven I/O, persistent decoded caches, direct destinations, batching, async or GPU decompression where compatible, and offline conversion.

## 11. Experimental freedom
- Radical, isolated, reversible, labelled experiments are allowed, including diagnostic omission to find upper bounds. Those are not optimizations.
- Keep game files, saves and the installed runtime intact.
- No protection circumvention, no weakened security, no unsupported kernel drivers.
- Never present reduced work as a gain. Preserve all work and evidence.
- Defer visual polish (letterbox, FG artifacts).
- **FG off for rendered-performance acceptance.**

## 12. Diagnostics
- Diagnostics must connect, across a frame:
  - title operation, physical identity and mappings;
  - resource identity and generation, producer and consumer, ownership;
  - transfers, synchronization reason, queues and fences;
  - residency, shader/pipeline identity, duration and critical-path impact.
- Representative gameplay, bounded and aggregated, with offline analysis.
- Every addition answers a specific question that leads to a decision. Instrumentation is not the product.

## 13. Efficient autonomous execution
- Reuse working launch and benchmark infrastructure.
- **The 106-patch integrated work is the development baseline; 84 is the regression control.**
- Use your own branch and integrate carefully.
- Use persistent targets, incremental builds and isolated caches.
- No GPU benchmarks or heavy compiles during acceptance.
- Check processes yourself and don't ask questions tools can answer.
- Separate real blockers from operational mistakes.
- Use bounded waits.

## 14. Persistent engineering state
`engineering/R6-STATE.json` holds:
- source commit and tree, the candidate and its provenance;
- hypotheses with evidence, facts, uncertainties;
- mechanisms evaluated, failed experiments;
- the current milestone, remaining work, native tests, benchmarks, and the next action.

Update it at every checkpoint. Read it before restarting a subject. Game data and payloads stay local.

## 15. Mandatory self-review
Before each major decision and before ending a turn, ask:
- Am I eliminating, not optimizing, a compatibility mechanism?
- Am I using the original title's intent?
- Am I using tools, without repetition?
- Am I using this exact hardware?
- Is this unnecessary constraint, mere incrementalism, or unblocking work?
- Is there production code? Is it active in gameplay? Is there an equivalent-work gain?

Apply it; don't narrate it.

## 16. Quantitative closure
- **Baseline:** ~16–20 rendered FPS (50–61 ms). **Target:** 16.67 ms, which means removing ~67–73%.
- Don't sum overlapping counters.
- Measure each separately: rendered FPS, frame-time distribution, displayed FPS, CPU busy/blocked, GPU busy/idle, queue overlap, residency, transfers and syncs, working set, correctness.
- Same settings and warmth; separate menus, cutscenes, loading and gameplay.

## 17. Execution priority
1. Preserve work and establish the integrated source and baseline.
2. Gather the minimum evidence.
3. Build the first physical-memory-identity and ownership slice.
4. Validate it and its activation.
5. Compile and measure.
6. Expand or replace.
7. Move to the next bottlenecks: CPU, GPU, shader, storage, synchronization.
8. Integrate into cumulative candidates.

FG, letterbox, instrumentation, unchanged builds and switch experiments do not count as milestones.

## 18. Completion and continuation
- Spec: this file. State: `R6-STATE.json`.
- Begin implementation immediately and execute the next action, not just identify it.
- A milestone means production code, tests, artifact, activation evidence and comparative gameplay measurement.
- Failed approach: preserve the evidence and take the best alternative.
- Continue until the objective is met or a genuine external blocker. No completion by persuasion.
- **Owner correction (2026-12-08):** no owner-imposed elapsed-time, turn-count or token limit. Use the included subscription allowance productively, checkpoint and resume at provider limits when available; do not purchase extra usage or incur API charges. A provider usage pause is not completion.

## 19. Standing owner steering (read throughout execution)

Read and apply [`R6-PASSIVE-STEERING.md`](R6-PASSIVE-STEERING.md) at implementation checkpoints, after context compaction, and before selecting the next substantial engineering action. This is a supplement to the existing goal, not a separate task or a request to restart investigation. Check the upstream fork branch for new owner steering without disturbing dirty local worktrees. See root `CLAUDE.md` for discovery instructions.
