# R6 timing-closure lane — implementation handoff

**Independent branch:** `parallel/r6/causal-timing-closure`. Fork source pinned at `9ef5f984402a2646852dd59c77ee61fd45156b66`; integrated R5 engine tree `68f04360a4098fe02b9b28afc3e352e18d2d1402`; reported R6-m1d engine tree `6d51a29e6130eea2eba23d992533f16fc91144a1`. This packet does not change the active development branch, release, engine recipe, game installation or caches. It is meant to be consumed alongside the other independent R6 packets. Current local unexported changes must be reconciled forward, not reset.

## Executive decision

Treat the title/runtime/driver as a timed dependency network. Frame closure is 16.667 ms, measured on equivalent rendered title work, not the sum of profiler counters. The latest exported conservative candidate is about 26.75 FPS (37.38 ms); it must lose about 20.72 ms (55.4%) of its governing interval to reach 60. This lane targets the execution-control subsystem rather than building a competing physical-memory allocator or shader translator.

The source shows three consequential architectural facts:

1. Base `cardmeter.rs::on` defaults true. `begin/end` writes two timestamps and resolves each timed span immediately. Existing patch [0030](../../../engine/patches/0030-retire-gpu-queries-by-producer-fences-and-sample-hot-pipelines-automatically.patch) correctly adds producer-fence retirement and sampled pipeline spans, but preserves immediate per-span resolves and adds a global meter mutex held across actual ExecuteCommandLists, Signal and Reset. The RGP r62 record reports 268 timestamp stall barriers and 268 query-resolve copies per frame; r86 full pipeline timing overlapped a build, so neither record quantifies observer cost on the latest candidate. **A real question about an active mechanism, not a claim of recovered milliseconds.**
2. Base `host.rs::late_signal` puts `Late::Signal` in the landing line. `relay_land` performs fetch/CPU merges/read_backs and then publishes `fence::set`. `queue/behind.rs::Job::met` checks the guest CPU-visible atomic. GPU execution completion, CPU publication and reclaim are different contracts but meet at this one gate. `fence.rs::gpu_address` exposes the atomic address, `written` handles address writes, and CPU Signal may rewind. Therefore replacing all guest fences with native monotonic fence values is WRONG.
3. `host/two_queues.rs::on` explicitly says both plan and 1 are plan-only; command lists are recorded as DIRECT. `Plan::place` is not a native compute backend. `queue/behind.rs::Job::Joined` records cuts in `parts` and passes them to `host.execute_parts`. Inspect the final emitted scopes, not the number of joined title calls. Separate ExecuteCommandLists calls enforce completion between workloads; one call with multiple lists can permit driver overlap. Removing cuts changes ordering and implicit promotion/decay semantics.

These observations are anchored in the checked-in base bodies and relevant patch hunks; the full reconstructed Windows tree was not independently materialized in this environment. The local agent must verify exact anchors against the current prepared engine. RAGE's imported physical mapping APIs and older RAGE knowledge support resource identity hypotheses, not undocumented title-specific layout claims. Do not infer allocator contracts from executive commentary. Existing lane 06 already documents the limits of older-title analogies and provides a streaming contract.

## Immediately execute: distinguish real work from the observer

Do not rebuild a runtime for the first intervention. Use the exact current conservative candidate binary, same warmed compatible cache, same NOFG profile and scene, and the existing local series harness. Use the already successful benchmark isolation; do not recreate menu automation.

```powershell
$lane = 'D:\Dev\Leila-personal-fork\engineering\parallel-r6\causal-execution'
node "$lane\closure.cjs" self-test
node "$lane\completion-oracle.cjs"
node "$lane\probe-summary.cjs" self-test
# Pass the actual executable and warmed cache used by the current accepted R6 bench.
node "$lane\observer-ab.cjs" create $candidateExe $warmCache 'D:\Dev\leila-out\plan-observer-ab.txt'
& 'D:\Dev\leila-out\series.ps1' -Plan 'D:\Dev\leila-out\plan-observer-ab.txt' -ExitAfterWorldS 240
```

The two arms are coarse list timing on (sampled and full pipeline modes explicitly off) and meter entirely off. Order ABBA. Verify actual switches from each engine launch log using `node observer-ab.cjs check LOG coarse|off`. Check all other switches and provider activation, source/exe/cache/driver identity, scene, no concurrent build, no dropped work, and normal exit. The plan generator requires an explicit exe/cache and does not launch anything. The local harness format comes from R6-STATE; inspect the existing local script before launching if it has changed. If a normal diagnostics profile has sampled pipeline timing, add a matched normal-vs-coarse pair separately to separate that cost.

Do not use meter-off card_lists_ms as zero. `host/frame_log.rs::sample` leaves those counters absent when cardmeter is off. The authoritative NOFG result is title-present cadence with a continuous explicit gameplay interval; use independent RGP/WPA evidence to establish actual GPU activity. A captured RGP frame is not itself a clean gameplay benchmark.

The [source-anchored intervention](meter-intervention.cjs) changes default timing to opt-in (explicit full timing/diagnostic flags still work) only on a clean exact r6-m1d worktree:

```powershell
node "$lane\meter-intervention.cjs" $isolatedEngineRoot --check
node "$lane\meter-intervention.cjs" $isolatedEngineRoot --apply
```

Do this **only** if the matched same-binary test establishes a meaningful observer cost and the owner wants a normal-play policy change. Build a separate candidate, preserve the frame CSV/report transport, document missing meter fields, and do not present the switch as the whole architecture. For a newer tree reconcile the exact source anchor deliberately; the script refuses to overwrite it. Native validation of this change remains required.

## Native driver experiment, independent of the title

`scope-probe.cpp` + `run-scope-probe.ps1` instantiate the target RX 7900 XT and use six equivalent compute arms: separate Execute calls vs one batch, each crossed with no per-list timing, immediate per-list resolves, and deferred grouped resolves after all queries have been recorded/executed. Every arm uses identical independent buffers, shader instructions, seeds and word counts; all output bytes are checked against an independent CPU arithmetic oracle. Allocation, recording and correctness readback are outside the timed scope; common head/tail timestamps and final native fence provide bounded timing. Two more arms compare CPU-blocked producer->copy handoff to an actual native queue Wait on the producer fence. Do not subtract timestamps from different queue clocks.

```powershell
# Run on idle GPU; this builds only the small probe with existing MSVC tools.
& "$lane\run-scope-probe.ps1" -OutputDirectory 'D:\Dev\leila-bench\scope-probe' -Lists 256 -Rounds 128 -Reps 8
node "$lane\probe-summary.cjs" 'D:\Dev\leila-bench\scope-probe\<run>\results.csv'
# Separately run a debug-layer parity pass; do not combine debug and normal timings.
& "$lane\run-scope-probe.ps1" -OutputDirectory 'D:\Dev\leila-bench\scope-probe' -Lists 64 -Rounds 32 -Reps 2 -DebugLayer
```

Repeat at 64 and 512 lists and several fixed rounds to distinguish fixed scope cost from actual GPU arithmetic. Use same driver settings and no background load. Native data remains local; commit only derived nonproprietary summaries, executable/source/result hashes and errors. The probe is source-reviewed, **not compiled or executed on Windows here**. A positive synthetic result is a reason to implement a runtime path, not a game FPS projection or evidence of title parity.

## Five concrete implementation work packages, in causal order

### 1. Observer-free runtime and execution-owned timing batches

**Implement:** preserve 0030's Tracker and existing recorded-list identity. Keep normal gameplay free of per-list query traffic when observer cost is demonstrated. In explicit diagnostic mode, add a one-shot deferred-resolve path at the actual native execute boundary, not at arbitrary recorded-list ends. Allocate timestamp pair at recording, write end query, but separate `recorded_complete` from `resolve_submitted`. Existing inline resolver stays the fallback for replayable/repeated list recordings, pipeline statistics, incomplete records and unknown queue ownership. Group only exact initialized adjacent pairs belonging to submitted one-shot lists; do not resolve holes or unordered lists. Enqueue one resolver on the same queue after the protected producer scopes, preserving fences and retaining query heap/readback/allocator until the resolver's real completion. Preserve frame/queue identity and measure dropped/untimed pairs explicitly.

**Source anchors:** cardmeter.rs begin/end/execute/signal/reset/discard/collect; cardmeter/retirement.rs (0030); host.rs execution and cardmeter wrappers; patch 0038 releases locks before report formatting. Do not remove or replace that retirement fix. Separate global bookkeeping from native calls only with per-physical-queue submission ownership and exact registration ordering. A list reset/discard before submission cannot leave a queued resolve. Repeated execute without reset, queue signal error, device removal, incomplete pair, reused list identity and per-queue clock changes must have adversarial tests. Never resolve incomplete queries (Microsoft ResolveQueryData contract).

**Exit gate:** matched native synthetic test and matched gameplay demonstrate scope/observer cost; debug layer parity; old full diagnostics remain available and absent samples correctly marked. If observer effect negligible, retain measured evidence and do not spend further work on this milestone.

### 2. Separate native completion, CPU publication and recyclable ownership

**Implement:** retain native producer fence identity and value as a first-class token. Split `Flight` into GPU execution ownership and an owned publication packet. For an initial eligible subset of flights, move all required `deferred().texture_backs`, `backs`, mapping generations, destination pins, CardPlan/own/texture_back_ranges and publication order into the latter before admitting the producer. The landing packet must not borrow mutable HostList state, descriptors or scratch being recycled. Only GPU-exclusive list/allocator credit may return once that specific native fence has completed and the publication packet owns its dependencies. Keep readback buffers, shader resources, mapping pins and other publication owners until their own consumer completes. Maintain separate bounded counts/bytes for flight list credits and landing backlog. Do not globally advance FINISHED or release descriptor generations earlier: audit its existing users individually, preserve conservative retirement for noneligible owners. Do not turn 256 into infinity; make admission atomic on both capacities.

**Source anchors:** host.rs Flight, Late, Line, read_backs, relay_land, land, bury, late_most, late_blocked; resource readback types; list::Detached::release_tables/release_scratch; descriptor generation and IOCP ownership patches. The [completion oracle](completion-oracle.cjs) encodes distinct ownership and capacity, rejects stale generations, unsubmitted tokens, double publication and the u64::MAX device-removed sentinel. Treat `landing_packet_owns_all_references` as a real implementation proof obligation, not a flag to set optimistically.

**Exit gate:** exact same output bytes and event order; native fence-completion/recycle tests plus pending landing, stale destination remap, device loss, delayed consumer, backpressure, multi-queue and repeated recording tests. Measure returned GPU-exclusive credits, landing backlog bytes, and actual title p50/p95 intervals. If all consumers still need publication, don't claim credit release removes a critical dependency.

### 3. Native GPU-only fence routing and actual command-scope reconstruction

**Implement:** first, add a generation-qualified native dependency ticket to the exact title queue Signal operation once its native producer prefix was actually submitted. Preserve original guest value publication/events through the existing CPU landing path. Only forward a consumer wait to native queue order or ID3D12CommandQueue::Wait for a fence class proven lifetime-exclusive, monotonic, non-address-exposed and with a complete producer prefix and no CPU-preparation/visibility dependency. Guest values can rewind; CPU signals or gpu_address exposure are disqualifiers. A later exposure cannot retroactively cancel an already queued native wait, so proof must cover the fence lifetime and consumer admission lease, not just the observed prefix. Unknown producer or mixed writer remains legacy. Do not use one global scalar FINISHED for multiple native queue timelines. Device epoch and host fence identity are part of the ticket.

Next, turn `host/two_queues.rs::Plan` into an actual native backend for a narrow certified compute-only batch class. Record COMPUTE lists using COMPUTE allocators and compatible commands, with native resource/state/ownership constraints; DIRECT lists remain DIRECT and copy/graphics-only work stays on existing paths. Start with isolated known buffers and no host read/descriptor mutation. Do not route already-recorded DIRECT lists to a compute queue. For cross-queue reads, explicit native state/ownership and fence dependencies; for same physical queue, preserve order and the required resource barriers. Keep guest fence publication separate. Preserve logical queue fairness and present ordering.

Third, remove synthetic Execute call cuts only when independently justified. The [scope oracle](closure.cjs) groups adjacent independent, fully declared, generation-stable buffer scopes, maximum 32, with no observable boundary, hidden accesses, implicit state dependency, physical alias conflict, or overlap with a write. Use it as a restrictive admission contract for an initial vertical slice, not a command-stream optimizer that can ignore hazards. Maintain existing cuts for title fences, waits, mapping changes, query/CPU observation and unknown bindings. Add `scope_id`, original call id, native queue, real Execute ordinal and rejection reason to a bounded low-cost trace. Prefer preserving known command order over guessing.

**Source anchors:** fence.rs Fence, set, written, gpu_address; queue/behind.rs Job::Wait/Run/Joined/Signal, Ask::met, take_along/go; host.rs late_signal, execute_parts, submit, native send; host/two_queues.rs Probe/Plan/Placed. Existing joins are not proof that the driver sees a single execution scope.

**Exit gate:** native GPU wait vs CPU wait test, CPU event/value parity, rewind/address-exposure/unknown-signal negative cases, queue and scope lifecycle tests, separate native queue proof from RGP. Actual runtime eligibility/coverage and removed host wait edges; compare both latency and throughput. Avoid deadlocks from waiting for a future signal that cannot be issued on a blocked queue.

### 4. Dependency-exact barriers and physical resource visibility

**Implement:** build the access contract around actual canonical physical allocation+generation+byte/subresource ranges, descriptor generation, native resource layout, queue, and read/write access. Use current resource metadata and shader analysis, not virtual-address equality alone. Preserve 0081 generation-safe title views. On every candidate batch, compute exact RAW/WAR/WAW and alias transitions; emit conservative barrier fallback for unknown accesses, textures with incompatible layout, CPU write races, hidden/bindless access and mapping reuse. Replace global ACCESS_COMMON narrowing only with explicit proved access scopes; COMMON is not equivalent to no access. Retain existing `replay_narrow_barrier_groups` conservative behavior until its complete interval and state assumptions are established. Do not infer legal barrier removal merely from an unrelated immediate next dispatch; hazards may occur later. Track a pending write/visibility obligation until the actual next conflicting consumer.

**Do not duplicate the other memory lanes.** Consume the generation-qualified M1 repair and producer-fed heap contracts. If canonical physical GPU resources cannot share layouts, require exact GPU-side forwarding/conversion with owned source versions, not whole sibling CPU copies. Keep CPU-facing publication where actually required. A GPU-only fence route is ineligible if prep reads an alias through CPU memory. This is why memory ownership and scheduling must be integrated at their interfaces, not tuned independently.

**Exit gate:** native parity for read/write/alias, two queues, implicit state, descriptor late mutation, remap and unknown access fallback; no validation errors or device removal. Compare RGP barrier *timing/critical drains*, not sums/counts alone. Only then expand resource class coverage.

### 5. Close the remaining real rendering cost using the compiler and offline paths

**Implement:** reuse the exact offline emit_one/RGA toolchain and the other shader lane's production changes. Prioritize the hot program family with largest measured *exclusive remaining* cost after observer and execution-control corrections. Propagate original uniformity, ranges, lane identities and lifetime across the IR before lowering; reuse the raw-CBV/waterfall wins. For costly relative register selects, require a range/induction proof or testable dynamic-index representation with exact old values, not a guessed register window. Legacy multiply lowering requires IEEE/console exceptional-value equivalence, not blanket plain multiplication. Stable immutable descriptors, PSO/resource conversion and translation metadata should be precomputed/cached with complete content/driver/capability/generation identity. Use local 64 GB RAM for reusable CPU artifacts and VRAM for actual GPU-authoritative working sets; do not treat aggregate capacity as local GPU bandwidth.

**Exit gate:** original/translated ISA and native image/arithmetic parity, then new NOFG title intervals and independent GPU work. Recompute governing paths after each milestone; if a different path becomes critical, stop optimizing the old one. The R6 state already lists the next shader hypotheses; do not rerun those investigations without a specific changed decision.

## Deterministic closure tools

- `node closure.cjs timeline timeline.json START_US END_US`: reads the existing diagnostics Chrome export; union of nested spans per thread, explicit wait overlap and GPU *submission-span* coverage, not measured active GPU waves. The export does not contain all raw dependency IDs. Use raw source timeline/report and a calibrated RGP/ETW trace to establish causal edges. Do not infer them from temporal proximity. Check the companion timeline.txt for dropped events.
- `node closure.cjs dag example-synthetic-dag.json`: tests the scheduling/critical-path mechanism on an explicitly synthetic example. A real input needs exclusive durations, actual observed span endpoints, explicit required/hypothesis/unknown edge evidence, all real resource/scheduling dependencies, capture identity, and closure residual. The analyzer refuses to remove required/unknown edges. Counterfactuals are experiments, not equivalence proof. For the next real trace: include title API wait, CPU prep exclusive work, native queue submission, producer fence, relay readback, CPU publication, actual consumer, resource retirement, and frame-completion boundary. Include unexplained time as unknown rather than hiding it. Keep separate clocks; require documented calibration and fit residual.
- `node closure.cjs scopes scopes.json`: conservative offline admission oracle for independently complete buffer footprints. Inputs must be produced by a source-verified adapter, not fabricated from aggregate counters.
- `node closure.cjs frames START_MS END_MS frames.csv`: requires contiguous host rows and matching elapsed/interval values. Explicit gameplay boundaries; do not count menus or generated presents. Title p95 only if all title intervals are individually represented; otherwise returns bounds, not invented percentile. Pass multiple ordered nonoverlapping retained segments if necessary. Do not mix worst-frame samples with contiguous rows.
- `node closure.cjs compare paired.json`: schema `leila.paired-bench.v1`; at least 2 matched pairs, each baseline/candidate has `csv` (array of relative paths), `start_ms`, `end_ms`, and `meta` with workload_id, game_sha256, driver_id, adapter_id, settings_sha256, input_trace_sha256, exe_sha256, engine_tree, source_commit, nofg, cache_warm, clean_exit, correctness_pass, no_concurrent_build. Require >=30 s, >=98% covered interval, zero dropped/failed/non-shown presentations, zero cold compile/load/miss counters, and 5% matching draws/dispatches per title event. These checks are deliberately conservative. For workloads where those counts legitimately differ, preserve the rejection and establish separate independent equivalence evidence; do not just weaken the threshold. Operator metadata is not magically verified by the tool.

Historical independent check: `historical-window.json` comes from the older actual diagnostic archive, not R6. It has 984 host intervals, 983 title presents over 59.9635 s, 16.393 title FPS, 47.9% individual-title-interval coverage and 92.01 ms host-interval p95. It includes 13 new pipelines and 9 loaded; this is not a perfectly warm acceptance window. The historical 35.55 ms copyback, 38.10 ms list spans and 22.78 ms wait are not exclusive additions.

## Primary references and boundaries

- [Microsoft ExecuteCommandLists ordering/driver merging](https://learn.microsoft.com/windows/win32/api/d3d12/nf-d3d12-id3d12commandqueue-executecommandlists)
- [Native queue Wait](https://learn.microsoft.com/windows/win32/api/d3d12/nf-d3d12-id3d12commandqueue-wait), [Signal](https://learn.microsoft.com/windows/win32/api/d3d12/nf-d3d12-id3d12commandqueue-signal), [multi-engine synchronization and fence rewind](https://learn.microsoft.com/windows/win32/direct3d12/user-mode-heap-synchronization)
- [ResolveQueryData](https://learn.microsoft.com/windows/win32/api/d3d12/nf-d3d12-id3d12graphicscommandlist-resolvequerydata), [resource state promotion/decay](https://learn.microsoft.com/windows/win32/direct3d12/using-resource-barriers-to-synchronize-resource-states-in-direct3d-12)
- [AMD RGP](https://gpuopen.com/rgp/), [RGP manual](https://gpuopen.com/manuals/rgp_manual/), [AMD RDF library](https://github.com/GPUOpen-Drivers/libamdrdf). Use supported RDF parsing rather than assuming a compressed chunk can be read raw. R6-STATE explicitly says its earlier rgp_queues.py backlog estimate used a wrong clock mapping; do not use it as causal proof.
- [R5 lane 06 contracts](../../parallel-r5/delivery/06-rage-streaming/REPORT.md), [R6 state](../../R6-STATE.json), [M1 source series](../../../engine/candidates/r6-m1-39a6612/README.md). Actual title binaries/assets and native captures are local. No proprietary shader or game files were copied into this packet.

**Status:** portable reference code and tests run; native microbenchmark source and checked observer intervention delivered; native compile, engine integration, current-title trace and performance are not yet performed. The native operator can execute this packet now, without a new GUI release or further broad research. The next action is the same-binary observer ABBA and the independent scope probe, followed by a production vertical slice based on what governs the current measured path.
