# Lane 06 — RAGE streaming, memory and VM dossier

## Result

Implementation-support research only. No production engine changes, launch defaults, game assets or release touched. Anchor `74ab0c91b52e25231bab61e94c8d36bc3c43999f`; source baseline ab1c98144a06a684cceb48fa603e9a0bfddbf852; expected engine tree b0823df7f44df05c771124b520a733542162b979. The assignment requires actual reconstruction: direct Git failed DNS, connector cannot provide a local checkout, and single-call full recipe replay exceeded its call limit. Source inspections are anchored at the immutable fork commit: base bodies plus actual relevant later patch hunks and engineering records. This does **not** equal independently replayed full engine tree. State remains partial pending reconstruction verification. No actual session ZIP inspected, native Windows/Radeon/GTA VI test not performed.

## Results and integration priority

1. Lane 04: pipeline file read completion separately from decode. Preserve Lanes::finish/Lane::flush ordering, exact successful-prefix landing and conservative direct-write failure notice. Keep stable OVERLAPPED, Job, HeldFile, scratch and reservation until real completion. Pending-tag cancellation and fragmented remap retention are already implemented; don't reimplement or report them as new. Coalescing/prefetch/cache only behind guards in contracts.md and independent parity.
2. Lane 01: use source-to-consumer identity and happens-before table. Exact lane-08 table is mandatory; heap 5 is candidate CPU instance lists only with exact producer finish-fill, not GPU exclusion merely by number. Preserve 02 late-SRV boundary, all mapping generation/alias invalidation, copy state/fence ordering, immutable contents until actual consumers, discard and GPU-owned exclusions. Never use storage signal as GPU retirement.
3. Lane 05: XAsync Begin is synchronous provider initiation; reserve atomically without calling provider under global map lock. Result claim exclusive per generation; conditional release; cancelled callbacks must drain and cannot consume a new generation. Older allocator API reinforces sub-buffer extent != whole allocation. Not a cutscene diagnosis.
4. Lane 09: lock exact research and implementation handoff commits, reconstruct and verify baseline, run reference models from lane directory; verify named tests and real native gates for actual lane patches. Run one guard/one fallback, adverse interleavings and equal work/output. Integrate 05→04→02→03→01 with tested dependency API. No new runtime switch authorized by research. 60 rendered/~120 displayed remain unmeasured goals.

## Evidence

- sources.json: pinned Leila manifest, relevant base bodies and later patches, inspected CitizenFX GTA V/RedM sources, Microsoft desktop/console/Win32/GDK contracts, limited Rockstar primary evidence.
- hypotheses.json: 18 falsifiable, source-bound target hypotheses with competing explanations and lane owner.
- contracts.md: resource path, three VM meanings, older-title limitations, byte versions/notification/retirement, heap-5 contract.
- decision-table.md: what to implement, guard, reject, preserve, or measure.
- report-map.json: actual documented collector fields and explicit missing observations. No inferred report content.
- reference_model.js: dependency-free Node-compatible abstract model, 16 deterministic fixture pairs, actual executed function bodies in connector isolate, 16 good + 16 rejected adverse traces, exact results under evidence/. It is not a real codec, GPU, Rust implementation or scheduler. Fixture IDs match hypotheses; coalescing/prefetch model is separately supplied if committed.
- native-tests.json: no new native selectors from research; required acceptance recommendations for implementation lanes. Prior 84-patch native run not claimed as ours.

## Ordered checks (integrator/developer, not user terminal task)

From this lane directory: node reference_model.js. Check exactly 16 fixture pairs; no zero count; compare each expected failure. Run coalescing model if present. Then verify actual lane04 native IOCP fake/real completion results: source parity, per-request status, pending abort/close/partial/remap/large progress; confirm exact selectors from lane04 handoff. Run lane02/01 native generation/descriptor/alias/producer tests and negative activation tests (missing hook, unsupported build, unknown mapping, late mutation, discarded list, multiple actual consumer queues). Run lane05 tests for Begin/GetResult/cleanup/cancellation. Finally run full combined source reconstruction, required native Windows gates, equal settings/output/equivalent work; if missing evidence, keep fallback and mark target unmeasured.

## Limits

No complete exact engine reconstruction, no native execution or real title capture. Public older-title page counts, refcount integration and script wrapper do not establish GTA VI layouts, late material internals, GPU heap ownership or script bytecode execution costs. No public technical contract for GTA VI allocator/streaming ABI found. The table pin/producer proof is lane08's prerequisite. Source code ranges referenced are base or patch hunks, not final-file line numbers. Current automatic report is bounded; queue-empty GPU estimate not per-pass timing. Synthetic counts are not FPS. 

### Supplemental executable guard oracle
`node coalescing_model.js` replays 10 independent guard fixtures; 10 expected results and 7 deliberately unsafe variants matched/rejected in V8. Models source coalescing, short-read independent fallback, immutable generation separation, speculative budget/no publication, and independent multi-queue retirement. This is abstract ASCII data, not a production codec or native I/O implementation. Node CLI not run in this environment.
