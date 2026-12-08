# R6 execution-architecture closure: cut boundaries, not the workload

**Independent contribution:** boundary causality / native queue execution.  
**Frozen fork base:** `9ef5f984402a2646852dd59c77ee61fd45156b66` (R6 documentation and 106-patch integrated development history).  
**Reference candidate:** exported `engine/candidates/r6-m1-39a6612/`, engine tree `6d51a29e6130eea2eba23d992533f16fc91144a1`, M1 section-card memory OFF. Latest local tree may be newer; ingest that work rather than reverting to this frozen head.  
**Ownership:** This branch contributes reusable code, exact independent probes, executable admission/ownership oracles, and source-specific integration specifications. It does not overwrite the active branch or claim a compiled Leila optimization. Native engine integration and Radeon execution require the local Windows agent.

## 1. Why this lane exists

The target is equivalent-work 60 rendered FPS / 16.667 ms on the 7800X3D + RX 7900 XT, 64 GB DDR5 and 20 GB local GDDR6. The CPU/GPU memory domains are distinct. The point is not to turn all of system memory into VRAM; it is to keep each producer-consumer chain in the most appropriate domain and remove artificial dependencies. The latest exported repeated NOFG candidate rates are 26.80 / 26.70, ~37.4 ms mean; the remaining deficit is ~20.7 ms. That deficit cannot be assigned to individual overlapping counters.

Directly reanalyzed historical session `session-000001a251df66fd-00003490-00000002.zip`: source `8db292171a3a7f9a08add9d04d715d30c88faee5`, ordinary exit. Last ~59.96 s: 985 continuous host rows, 984 title presents, 60005.004 ms summed host intervals. Title-present rate 16.3986/s; mean host interval 60.919 ms. Mean per-host-row card_lists 38.034 ms, copyback 35.480 ms, waited_card 22.729 ms, prep 14.693 ms, submit_before_prep 14.022 ms, present call title_in_present 11.892 ms, copyback 1.174 MB; 4394.7 draws and 1814.2 dispatches; zero recorded dropped operations or pipeline waits. Historical configuration/scene differs from R6. **Summing those timings would be invalid.** The raw session archive remains local.

R6 state separately reports r62 RGP: 44.96 ms frame, 48.99% idle, 829 graphics command buffers, **62 graphics submissions** in the RGP GUI, 3527 translated barriers and 11518 cache invalidations, 268 timestamp-stall barriers and 268 resolve copies. The aggregate queue parser instead reports ~580 submissions/frame over an approximately eight-frame window that includes capture stretching. Do not conflate these two count definitions or capture windows. The same state labels 36.2 ms of card-list spans a GPU ceiling in r61; that inference is not established. List intervals may include waits and overlap, and GPU-active intervals depend on trace coverage. New measurements must use a common interval and exact build. The correct question is: which dependencies prevent useful work from executing concurrently, and how much work is artificially introduced?

## 2. What the source actually does

The anchors below are from the frozen **vendored base files**, not a claim that current reconstructed R6 line numbers match. Reconstruct the latest engine from the ordered recipe, then locate functions and inspect all intervening patches before applying changes.

| Original operation | Leila boundary | Source / symbol |
|---|---|---|
| Guest list submission | Cuts at waits; detaches recorded lists; holds jobs for values/fences | `crates/leila-gpu/src/queue.rs`: `execute`, `submit_cut`, `submit_split`, `value_met` |
| Guest jobs | Single behind lane, joins neighboring work but retains original subdivision and delayed guest signals | `queue/behind.rs`: `Lane`, `Job::take_along`, `Job::go`, `jobs_of` |
| Host submit | Global submitted lock, reads/copies/heap readiness and publication; cuts at pending reads/steps | `host.rs`: `execute_parts`, `send_late`, `submit`, `blocked_with`, `joinable` |
| Actual native execution | Split groups submitted by repeated `ExecuteCommandLists`, then native fence signal | `host.rs`: `submit`, `send_published` |
| Residency | Latest global allocation fence snapshot read before native submit | `host.rs`: `resident_soon`, `ASKING`, `ASKED`, `LATER`, `before_send` |
| GPU completion | Relay drains a landable prefix after checking host fence | `host.rs`: `relay_worker`, `landable` |
| CPU visibility and guest notification | Fetch/merge copy results, publish guest values/signals, update FINISHED and reclaim list capacity | `host.rs`: `relay_land`, `relay_card_back`, `land`, `Line`, `Late`, `Flight` |
| Barrier translation | Guest access scopes and ranges compressed away; wide native COMMON barriers | `list.rs`: `Title*Barrier`, `CompactBarrier`, `pack_barrier_groups`, `replay_narrow_barrier_groups` |
| Observability | Timeline stamps around submit groups; native queue identity and copy-fence identity not fully exported | `timeline/record.rs`, `timeline/report.rs`, `host/stamps.rs` |

This identifies **five architectural cuts**. Implement them in the following order, advancing on evidence rather than token expenditure. Do not make them five overlapping experiments in one executable.

## 3. Cut A — native submission boundary certificates (first)

### Why

In `queue/behind.rs::Job::take_along`, joining `Run` into `Joined` adds `parts.push(order.len())`; the joined job still calls `execute_parts`. In `host.rs::submit` and `send_published`, parts become native cuts, and each cut invokes `before_send` and a separate `ExecuteCommandLists`. This can preserve the fixed costs and stronger completion order of the original boundary even though CPU work has been joined. `joinable` is a CPU-mirror/copy admission test, **not** a complete native hazard certificate. `joins()` is also conditional on other modes and defaults to one part in the base; measure actual coverage before attributing the overhead to this mechanism.

D3D12 allows overlapping list execution within one ExecuteCommandLists call, but separate calls provide stronger completion ordering; implicit state decay also differs. AMD recommends fewer small native command buffers and submissions. A blanket merge would be unsafe.

### Actual change to enact

1. Run the delivered native probe on RX 7900 XT, first with D3D12 debug layer if installed and then release. Use the same list objects with separate vs batched calls; fused modes independently test list granularity. Use queued vs live feed to separate most CPU feeding gaps. Record the full matrix, verify all output words and the poison prefill, and reject incomplete runs.
2. Extend the **detached recording metadata**, not a global mutable heuristic, with immutable `AccessSummary`: native resource identity + retained lease, allocation generation, physical interval/alias identity, actual layout/state, read/write mode, known descriptor/indirect closure, deferred helper and publication effects. Add `BoundaryCertificate` on each joined part. Keep original title part boundaries and semantic cut reasons; build a separate vector of native Execute groups **after** all existing split/prepare decisions and actual native state validation. The provided `boundaryPlan` is the independent conservative oracle.
3. First admit only disjoint native output resources / compatible read-only sharing with complete closure, no pending wait/signal/CPU observation, no query dependency, no mapping or alias activation, no residency prerequisite change, and no required inter-call promotion/decay. For any unknown descriptor, indirect address, shader/resource access, hidden helper, pending write, alias overlap or device error, preserve old cuts. Check conflicts against the entire accumulated batch, not just the previous part. Do not infer safety from virtual address disjointness.
4. Feed exactly the same lists in order in `Host::submit` and `Host::send_published` using the certified groups. Keep the final fence, title signal ordering, lifetime and original fallback unchanged. Initially cap groups (e.g. 16 parts), retain an explicit opt-in experimental switch, and record eligible/denied cuts by reason and actual native API calls. If `before_send` needs a new wait across a proposed merge, refuse that merge until Cut B proves resource-qualified residency. Later consider fused/replayed recording templates only when the native experiment shows an additional benefit and the immutable state/bindings can be re-established exactly.
5. Qualification: independent tests for overlap, write conflict, prior member conflict, generation reuse, barriers, shared read-only view, unknown descriptors, waits, guest signal ordering, omitted/cancelled work, and capacity. Native debug validation plus exact output fixtures. A/B matching warmed NOFG gameplay with native call reduction, frame time, p95, input latency and no new hangs. If separate/batchall is negligible or eligible coverage is small, do not spend the next session widening unsafe cases; proceed to B/C.

**Deliverables already provided:** `scripts/r6-causal/core.mjs` admission oracle, `fixtures/boundaries.json`, and independent `native/submit_probe.cpp` with 18 mode/feed cells and repeated, full-output checked samples. These are not implemented production batching.

## 4. Cut B — remove unrelated global residency dependencies

`resident_soon` serializes EnqueueMakeResident requests under ASKING and publishes an increasing ASKED value after success. `before_send` loads the most recent global ASKED and calls queue.Wait when that fence is behind. It is invoked on graphics, relay-copy and own work. An unrelated new resource can therefore become a prerequisite of already-ready work. It can also enqueue the same wait repeatedly while the CPU sees an incomplete fence. The base code ignores the native Wait HRESULT. **Only active when the runtime actually uses asynchronous residency; confirm switch and wait count.**

Enact: make each successful residency request produce a `ResidencyTicket { fence_epoch, value, allocation_generation }`. Attach it to the allocation's owned lease; retain that lease with all native resources/descriptor snapshots referenced by each immutable prepared group. Compute max required ticket over the *complete actual resource closure*, including copies, queries, transient uploads, tiled heaps, hidden comparison passes and descriptors. This replaces the unrelated global watermark for certified groups. Unknown closure keeps the existing global requirement. Hold allocations/residency through GPU completion; an eviction or remap invalidates the lease and forces requalification. Never combine unrelated fence epochs by numeric max. If the native driver/residency API does not provide the required ordered monotonic timeline, use distinct retained dependencies rather than this single-watermark representation.

Add per-native-queue, retained fence identity + epoch, maximum **successfully enqueued** wait value under a queue-order admission lock. Skip a repeat only when actual fence completion or an already-enqueued wait on that exact queue/timeline makes it redundant. Publish the cached value after successful native Wait, not before. Device removed sentinel is failure, never completion. Handle the current ignored HRESULT. Never infer that a queued wait on one queue orders another queue. Keep a bounded cache and explicit retirement; identity pointer reuse must not reuse watermarks.

Run independent oracle in `ownership.mjs`. Test unrelated newer allocation, required late allocation, incomplete closure, resource generation reuse, eviction/lease loss, failed Wait, different queue and fence epoch, device removal. Native test: stall a residency gate on a separate queue in a self-authored D3D12 fixture, verify independent eligible work progresses and dependent work cannot. Do not deliberately oversubscribe VRAM or modify installed graphics driver. Profile only real active path. This is a meaningful whole-class dependency removal, not a global disabling of residency checks.

## 5. Cut C — decouple native completion, landing ownership and guest publication

`relay_worker` already determines native-completed prefixes. But `relay_land` gathers copies, waits for fetch, merges CPU state, tells guest fences, updates FINISHED and reconstructs Line.lists / written ranges before reclaim/notification. `send_late` throttles list admission with WHY_MOST on this land-gated count. Faster transfer queue helped because it shortened that chain, not because the chain disappeared.

Enact: introduce separate monotonic **per native queue completion** and **guest visibility publication** tokens. Extract a move-owned `LandingWork` packet from a completed Flight: exact generation-qualified ranges, readback allocation leases, card compare slots, deferred writes, guest fence references and all needed ownership. Release only native command-list/allocator and purely GPU-retired descriptor/scratch leases once their actual native fences are complete and the packet owns every landing dependency. Keep CPU mirror and guest publication leases in the landing queue; enforce in-order guest writes/signals and preserve cross-queue dependencies. Do not repurpose the existing FINISHED scalar globally. Audit every FINISHED consumer (UAV pool, shadow, resource and descriptor retirement); migrate explicitly to the correct token or keep legacy publication token. Keep two independent bounded credits: native in-flight lists/allocators and landing bytes/slots/packets. Backpressure must still bound both. A failed extraction, unknown lease or missing native queue fence retains entire old Flight path.

For CPU-visible queries and memory values, do not fake completed guest signals. `Late::Write` and `Late::Signal` remain ordered publications. Actual title polling cannot be released early. `late_met_known` is a known-value shortcut; do not treat it as proof that later writes/alias generations or CPU observers are irrelevant. Initially separate only the native objects that are demonstrably unreferenced by landing; expand scope through the ownership oracle.

Tests: GPU completion with landing delayed, exact guest signal not yet observable, subsequent independent admission, no premature allocator reset while readbacks use leases, retained compare slots, new generation reuse, out-of-order native queue completion, bounded landing backlog, failure/device removal. Use real fence execution and debug layer for native qualification. `ownership.mjs` contains independent separation checks. Measure GPU completion-to-native retirement vs completion-to-guest publication, native credits, landing credits, actual queue idle and frame-time p95. If the gap is small in current R6, prioritize D. This avoids tying every execution resource to a CPU visibility stage, without pretending CPU visibility itself is unnecessary.

## 6. Cut D — preserve access semantics through the barrier translator

`TitleGlobalBarrier` / `TitleBufferBarrier` / `TitleTextureBarrier` include access masks (and buffer range/texture layout/subresource metadata). `CompactBarrier` retains kind, sync, resource only. `replay_narrow_barrier_groups` emits enhanced COMMON -> COMMON and often global fallback. D3D12 enhanced AccessBefore=COMMON is broad and can flush unintended caches. This is a concrete information-loss boundary. Keep guest enums distinct from documented native masks.

Enact: introduce a compact semantic barrier IR preserving validated sync/access pair, original guest range and view/physical identity generation, texture layout/subresources and flags. Translate supported bit combinations through explicit, tested tables. Use exact native access scopes only when actual resource states, usage, layout and prior writes prove that translation; for buffers, D3D12_BUFFER_BARRIER Offset must be zero and Size entire native buffer or UINT64_MAX. Keep guest range for hazard tracking, not an unsupported partial native buffer barrier. Use valid host resource-specific barriers for eligible resources; native texture transitions require actual host layout/subresource semantics. Unknown or aliasing cases retain original conservative barrier. Dedup only semantically identical barriers within the same safe barrier group; don't remove write hazards or barriers across state transitions. Keep old path selectable and compare emitted counts/cache activity on exact RGP capture. Tests must cover NO_ACCESS, unknown bits, write→read/write, read→read, multiple typed views, alias activation, queue changes, subresource range, global fallback, validation error. This cut can remove cache flushes across whole classes of title barriers rather than just dropping a barrier count.

## 7. Cut E — move preparation off the serialized commit path

`Host::submit` acquires submitted lock before numerous prep operations. `send_published` demonstrates existing split publication; the base checks for changed fills under a diagnostic path and still must preserve actual descriptor state. The right change is a **versioned prepared submission** transaction, not more worker threads or longer queues.

Enact: freeze title recording and descriptor generations, owned source bytes/leases, known mappings and physical access summary; let bounded workers build immutable copy/descriptor/translation plans without touching shared native queue or guest publication state. At commit under the ordering lock, revalidate generation, required dependencies and actual resource states; on any mismatch reprepare or retain serial fallback. Move expensive pure preparation outside the lock, not wait/copy/descriptor ownership. Retain ordered queue publication, per-resource residency tickets, visibility edges and capacity. Separate recording workers from native submit owner. Reuse stable templates and cached immutable operations if their keys include resource and mapping generations, pipeline identity and all inputs. Only promote completed vertical slices. Test concurrent descriptor writes, remap, CPU mutation between plan and commit, queue cancellation, stale captures, device loss, bounded memory pressure. Measure exclusive lock-held CPU time and actual feed gaps; avoid adding overlapping CPU times. The base prior throttle-outside-lock trial was neutral: do not repeat it.

## 8. Causal decision method, not another investigation loop

Use existing local bench (`series.ps1`, `analyze.py --gameplay`, RGP tools) and exact candidate/cache identities. Existing `LEILA_TIMELINE` diagnostics exports are directly accepted by `scripts/r6-causal/run.mjs timeline`. Transport through actual engine `--set` handling; capture one short diagnostic gameplay window and compare overhead vs uninstrumented release. Timestamp spans bracket submissions and include stalls. Chrome exporter identifies fence number and sender, but lacks native copy-queue identity and complete causal edges; its wake flows are heuristic. Do **not** turn those into an exact GPU dependency graph.

When a decision needs a complete graph, instrument only its boundary with stable session-local IDs and explicit edges: CPU preparation/commit begin/end, native queue ID+generation, submit-call IDs vs list IDs, queue fence Signal/Wait with fence object identity/epoch/value, actual completion, resource owner/generation, landing packet and guest publication identity, exact present/title frame markers. Record a common CPU clock and per-queue GetClockCalibration/frequency for GPU timestamps where supported; copy timestamp support must be queried. Carry capture-loss counters and unknown edges explicitly. Keep raw game assets, addresses and payloads local. No GPU debug timestamp overhead in acceptance run. Model nodes from those explicit edges, not from temporal proximity or guesswork; use `graph` command to compute baseline reproduction and counterfactual single/pair cuts. Relative gaps retained, frozen release times retained and idealized gaps removed are model scenarios, not real bounds. Do not sum per-thread waiting or GPU interval sums into a frame-time deficit.

Decision rule:
* Queued synthetic batch benefit + substantial real eligible boundary coverage -> implement A.
* Global residency wait appears on actual critical chain -> implement B. Otherwise preserve it and stop spending effort on it.
* GPU completion materially precedes guest publication, with native admission blocked -> implement C.
* RGP shows narrowable COMMON scopes on critical queue -> implement D. Distinguish barrier drain from overlapping duration.
* GPU feed gaps correlate with lock-held preparation -> implement E.
* If hardware remains saturated after removing those categories, pivot to original-vs-native shader instruction and memory access work from the other lanes. Do not mislabel the absence of CPU feed gaps as proof all compatibility GPU work is necessary.

Acceptance comparison: same source lineage, scene and input sequence, 4K quality-upscaled Series X-equivalent settings, NOFG, warmed pipeline caches, release build, stable test conditions, paired repeated windows, median and p95/p99 title frame times, no missing frames, no unexpected dropped work, no corruption or new device removal. Each promoted mechanism needs actual activation count and output equivalence evidence. Report regression separately from improvements. No 60 FPS claim until measured on representative gameplay. Do not run game benchmarks simultaneously with builds, other agents' GPU work, or RGP unless explicitly the diagnostic run.

## 9. Sources and validation limits

Source anchors (frozen vendored base):
- [queue joined jobs](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/base-d/crates/leila-gpu/src/queue/behind.rs#L594-L707)
- [native submission groups](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/base-d/crates/leila-gpu/src/host.rs#L9264-L9302)
- [residency fence and before_send](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/base-d/crates/leila-gpu/src/host.rs#L514-L615)
- [relay completion](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/base-d/crates/leila-gpu/src/host.rs#L5905-L5963)
- [landing and retirement](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/base-d/crates/leila-gpu/src/host.rs#L7998-L8180)
- [barrier packing](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/base-d/crates/leila-gpu/src/list.rs#L3030-L3280) and [replay](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/base-d/crates/leila-gpu/src/list.rs#L3348-L3510)
- [R6 state](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engineering/R6-STATE.json)
- [Microsoft ExecuteCommandLists contract](https://learn.microsoft.com/windows/win32/api/d3d12/nf-d3d12-id3d12commandqueue-executecommandlists)
- [D3D12 state promotion/decay](https://learn.microsoft.com/en-us/windows/desktop/direct3d12/using-resource-barriers-to-synchronize-resource-states-in-direct3d-12)
- [Enhanced barriers](https://learn.microsoft.com/en-us/windows-hardware/drivers/display/enhanced-barriers)
- [D3D12_BUFFER_BARRIER](https://learn.microsoft.com/en-us/windows/win32/api/d3d12/ns-d3d12-d3d12_buffer_barrier)
- [D3D12 multi-engine synchronization](https://learn.microsoft.com/en-us/windows/win32/direct3d12/user-mode-heap-synchronization)
- [AMD RDNA Performance Guide](https://gpuopen.com/learn/rdna-performance-guide/), [RGP](https://gpuopen.com/rgp/)

The console memory imports and prior page-attribution findings are evidence from local agent reports, not independently inspected retail binaries in this session. No proprietary source, archive, executable or game files were copied or changed. No inferred Rockstar implementation detail is represented as verified. This environment lacks Windows/MSVC/Radeon, so the native probe and proposed runtime integrations are not hardware-validated. The 19 original V8 tests, 18 ownership-oracle tests and ten Python synthetic report assertions are independent of the game. Test and fixture outputs are not FPS measurements.

## 10. Local integration handoff

Fetch this branch into the fork and use the independent scripts directly, without merging other changes into the active engine or resetting dirty worktrees:

```powershell
git -C D:\Dev\Leila-personal-fork fetch origin research/r6-boundary-causality
```

Create a new clean worktree from the fetched branch with a fresh path, e.g. `git -C D:\Dev\Leila-personal-fork worktree add --detach D:\Dev\leila-causal FETCH_HEAD`. Run the script tests there, run the native probe from its README with the game closed, and hand the output to the active R6 agent. The active agent should integrate **one justified vertical slice** against its latest materialized engine, preserve all new work, then use existing warmed benchmark harness. Merge/cherry-pick only the independently useful files after review. Do not run the native probe concurrently with gameplay, RGP capture or other GPU experiments.
