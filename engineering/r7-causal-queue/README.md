# R7 independent handoff: compile execution dependencies, not compatibility waits

## Status and scope

This packet is deliberately separate from the active R6 development branch and the other parallel investigations. It is based on fork commit `9ef5f984402a2646852dd59c77ee61fd45156b66`, whose canonical exported candidate is r6-m1d, engine tree `6d51a29e6130eea2eba23d992533f16fc91144a1`. Its 106-patch R5 base plus R6 improvements must be preserved. Later active head observed during this work: `ed4656699b4eafeb106f16312f0dcac2d461f287`, which adds game-map codec evidence. The native experiment and portable modules have no dependency on the precise current engine recipe; integrate only against the current materialized engine after verifying affected call sites. The source links below identify the vendored baseline and known patch overlays, not a claim that line numbers remain unchanged after all patches.

**Delivered:** actual executable portable analysis functions, tested cut-certificate and max-plus dependency models, standalone native Windows D3D12 factorial program with exact CPU output oracle, automated MSVC build/run wrapper, paired-result analysis, production-language bounded cut compiler with tests, independently recomputed historical session summary, and the implementation sequence below. **Not delivered:** a newly compiled Leila runtime or native Windows/Radeon measurement. The Rust integration attachment and native C++ program require local compilation and validation. Do not enable any runtime cut based on a synthetic result.

This is not another general research agenda. The point is to establish which synchronization is actually necessary, with the same discipline as timing closure: exact source endpoints, explicit dependency identities, controlled counterfactuals, and a conservative implementation that actually removes edges.

## 1. Source-grounded causal findings

1. **Title compute concurrency is not implemented on a native compute queue.** At the vendored baseline, [queue.rs:594–617](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/base-d/crates/leila-gpu/src/queue.rs#L594-L617) describes the title's queues mapped to one direct queue. [host/two_queues.rs:146–163](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/base-d/crates/leila-gpu/src/host/two_queues.rs#L146-L163) says explicitly that even LEILA_ASYNC_QUEUE=1 is a planner, not execution. [list.rs:606–656](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/base-d/crates/leila-gpu/src/list.rs#L606-L656) creates a native HostList independent of requested title kind; [host.rs:6631–6686](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/base-d/crates/leila-gpu/src/host.rs#L6631-L6686) creates DIRECT command allocators and command lists. The separate relay copy queue enabled in R6 is not the missing title compute queue. The plan-only tracker is not a complete hazard/ownership proof: it records textures and a handful of other dependencies, with bounded recent history, and uses a global finished number. Do not mechanically turn its decisions into native submissions.
2. **CPU preparation batching does not remove native execution-scope boundaries.** [queue/behind.rs:570–718](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/base-d/crates/leila-gpu/src/queue/behind.rs#L570-L718) joins jobs with parts/signals; [host.rs:5331–5348](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/base-d/crates/leila-gpu/src/host.rs#L5331-L5348) joinable checks deferred copies and writes against later preparation reads. That is not complete GPU RAW/WAR/WAW, alias, or state-decay analysis. [host.rs:8495–8575](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/base-d/crates/leila-gpu/src/host.rs#L8495-L8575) and [host.rs:9250–9325](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/base-d/crates/leila-gpu/src/host.rs#L9250-L9325) both reconstruct native cuts from parts/firsts and execute each range separately. Patch 0030 changes the calls to cardmeter::execute, not the basic boundary structure. Microsoft specifies that separate ExecuteCommandLists calls have completion ordering between them; lists submitted together can overlap where legal. The same Execute scope also changes COMMON promotion/decay semantics. Removing cuts without proof is not safe.
3. **The observer is in the workload.** [cardmeter.rs:150–157](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/base-d/crates/leila-gpu/src/cardmeter.rs#L150-L157) defaults its meter on; [patch 0030](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/patches/0030-retire-gpu-queries-by-producer-fences-and-sample-hot-pipelines-automatically.patch) records beginning/end timestamps and ResolveQueryData for each measured span and wraps Execute/Signal/Reset under a global meter lock. Patch 0038 improves reporting lock lifetime; that is not proof per-list queries or execution wrappers are free. D3D12 timestamps are bottom-of-pipe events. At r62 the R6 state reports 268 timestamp-stall barriers and 268 query-resolve copies in a profiled frame; this is a striking attribution hypothesis, not proof that all were generated by the meter. r86 detailed metering also overlapped compilation, so it is not an acceptance timing. Queue-level envelope, hardware busy, frame cadence and sums of list spans are different observables.
4. **GPU completion and CPU visibility are collapsed into a landing watermark.** [host.rs:4886–4910](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/base-d/crates/leila-gpu/src/host.rs#L4886-L4910) defines Flight/Late; [late_signal](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/base-d/crates/leila-gpu/src/host.rs#L5408-L5422) enqueues guest signal behind landing. [relay_land](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/base-d/crates/leila-gpu/src/host.rs#L8020-L8130) fetches/merges and calls copy_back_done, read_backs, releases tables/scratch, executes Late::Write and Late::Signal, then advances FINISHED. This explains why native GPU completion alone cannot currently free many dependencies. It does not justify moving all releases/signal operations before landing: data and side-effect lifetime must be detached first.
5. **Existing causal report is heuristic.** [timeline/report.rs:219–435](https://github.com/machi47/Leila-personal-fork/blob/9ef5f984402a2646852dd59c77ee61fd45156b66/engine/base-d/crates/leila-gpu/src/timeline/report.rs#L219-L435) attributes waits via the last matching wake and sorts stamped submissions by fence. Copy-queue waits are special-cased. Missing stamps, shared host fence numbering, overlapping or independent queues, and wake-before-condition-satisfied mean this is not an exact dependency DAG. Keep the existing tool for diagnosis, but never use its chain or an aggregate wait as an exclusive saving. The R6 state explicitly says its earlier RGP CPU/GPU clock mapping was wrong. The latest game-map claims r94 is much busier; that does not establish how much GPU work is required versus caused by the runtime.

Historical evidence was recomputed from the owner's uploaded report, not published raw: [evidence/historical-session.json](evidence/historical-session.json). In its final 60.005 s there were 985 host intervals, 984 title presents, 257 zero-title rows, 4,399 draws and 1,816 dispatches per title present, 221 metered lists/present, no pipeline waits/drops. The last async-submit report was 38 submissions/present, 21.2 prepared together with prior submissions. This directly motivates testing native execution boundaries after the existing CPU batching. It is historical 8db2921 with FG requested, not a current matched NOFG baseline. The current canonical R6 reported 26.7–26.8 NOFG FPS, M1 off; do not roll it back.

## 2. Immediate executable work

The local agent already has MSVC, Node, Rust, Radeon tools and an isolated harness. Fetch this branch without touching the working runtime:

    git -C D:\Dev\Leila-personal-fork fetch origin research/r7-causal-queue-lab
    git -C D:\Dev\Leila-personal-fork worktree add --detach D:\Dev\leila-r7-causal FETCH_HEAD

Use a different unused path if that worktree exists. No reset or forced rebase.

Run in PowerShell from the new worktree's engineering/r7-causal-queue directory:

    node .\queue_lab.cjs --self-test
    node .\factorial.cjs --self-test
    node .\queue_lab.cjs batch .\fixtures\cut-contract.json
    node .\queue_lab.cjs dag .\fixtures\dependency-dag.json
    rustc --edition=2021 --test .\integration\queue_scope.rs -o "$env:TEMP\r7-queue-scope-tests.exe"
    if ($LASTEXITCODE -ne 0) { throw 'Rust attachment compile failed' }
    & "$env:TEMP\r7-queue-scope-tests.exe"
    if ($LASTEXITCODE -ne 0) { throw 'Rust attachment tests failed' }

The exact JavaScript algorithm bodies were executed here: 25 queue/trace/model checks + 8 factorial-result checks passed. The Rust attachment is deliberately standalone and has 13 authored tests; execute them locally before integration. The synthetic DAG removes a suspect landing edge and reduces 32 ms to 26 ms rather than subtracting the whole landing duration. It illustrates alternate paths and nonadditivity, not observed title savings.

Next, when no GPU benchmark/game is running:

    & .\run-native.ps1 -Lists 64 -Words 4096 -Iterations 32 -Trials 4 -DebugLayer
    $native = & .\run-native.ps1 -Lists 128 -Words 4096 -Iterations 32 -Trials 12
    node .\factorial.cjs (Join-Path $native 'results.csv')

If the optional debug layer is missing, record that fact and do not install system changes silently. Run standard native exact-output checks and arrange debug validation before runtime promotion. The wrapper detects existing common runtime/game process names and refuses to kill them. Confirm there is no differently named benchmark process or competing graphics workload. Record driver/clock settings; repeat at lists=64/256, lower work and higher work (e.g. words=1024/16384), and in another independent session. The tool is a native D3D12 compute workload, not a reproduction of the title's shaders, texture layouts, resource barriers or driver submission policy.

Four modes, same number of lists and same integer computation, distinct committed VRAM buffers, unique nonce per trial, full CPU oracle of every output word after GPU fence. All warmups validated but excluded.

| Mode | Native Execute calls for workload | Per-list timestamps and resolves |
|---|---|---|
| 0 | N | No |
| 1 | 1 | No |
| 2 | N | Yes |
| 3 | 1 | Yes |

Common outer timestamp pair and completion fence are retained in every mode. Compare paired median CPU submission, GPU envelope, and wall time; interaction = (metered batch saving) - (unmetered batch saving). Native exact output is mandatory. Use factorial.cjs; incomplete, duplicate, inconsistent, or WARP/debug performance evidence is rejected. The interval is an envelope, not wave occupancy. Do not multiply its saving by 221 title lists and call it FPS.

## 3. Concrete runtime intervention sequence

These are actionable edits with clear fail-closed implementation and promotion boundaries. Do not redo game-map analysis or spend a day collecting more aggregate timing. Preserve the current R6 tree and run independent experiments on isolated builds.

### A. Establish an observer-independent acceptance path and remove unnecessary measurement work

On the current conservative R6 executable, create matched NOFG harness runs with the same exact effective play args, driver, save/checkpoint, warm cache and benchmark window. Use the existing harness plan line format documented in R6-STATE.json. Supply overrides through verified play --set transport, not merely inherited environment (play.rs scrubs stale LEILA_* variables). Confirm effective flags in the play log.

- Meter control: LEILA_CARD_METER=1;LEILA_CARD_METER_PIPELINES=0;LEILA_CARD_METER_SAMPLED=0.
- Observer-free control: LEILA_CARD_METER=0;LEILA_CARD_METER_PIPELINES=0;LEILA_CARD_METER_SAMPLED=0.
- Compare paired windows, repeat in balanced order, verify actual title cadence and equivalent work; require no compilation overlap, no device loss, no unexpected dropped work. Use the same independent RGP/ETW settings only in separate diagnostic captures. Do not compare a profiled run to an unprofiled baseline as if it were an engine improvement.

If observer cost is significant in the native lab AND title A/B, separate production cadence from invasive timing. Preserve precise fence-backed meter retirement when explicitly enabled. Do not remove title query commands. Implement a distinct lightweight default telemetry policy that uses title/host cadence, real native submission/fence counters and selective diagnostic windows; invasive per-list meter belongs only in those windows/processes. Label timing unavailable when disabled; do not report zeros as GPU work. Existing meter=0 is the falsification intervention, not the finished architecture. No new default policy until this A/B proves it and normal automatic reports retain useful cadence/crash evidence.

### B. Native execution-cut compiler (the primary delivered integration attachment)

Replace **only** the native Execute cut selection after full existing preparation. It is not a generic reorderer.

Copy integration/queue_scope.rs into the current engine's leila-gpu/src module tree after compiling it independently. Use the current reconstructed source, not the vendored baseline paths blindly.

1. In queue/behind.rs, preserve the boundary reason at every original Job::Run separation: explicit wait/signal/value, present, query dependency, tile/alias mapping, descriptor publication, or opaque work => hard boundary. Do not infer this later just from a vector of indices. In the first production slice, treat every absorbed Wait/Value/Signal and unknown case as hard even if it appears already met. Keep current CPU joining semantics unchanged.
2. In Host::submit and Handoff/send_published, construct original native exclusive ends from parts, firsts and final list count exactly as today, after optional preludes and meter lists are inserted. Track a Scope per original Execute call; include all prep/check/probe/resolve work in that scope, even host-owned work. Carry metadata through the published sender; verify list order, object identity/recording generation and lifetime in both code paths. Never merge across before_send residency dependencies or a queue Wait/Signal unless a stronger proof explicitly represents that boundary.
3. Build certificates from actual native resource access data, not guest virtual ranges alone. The existing HostList states, deferred references, physical mapping identities and declarations are starting inputs, not full proof. First eligible class: completely known independent buffer/compute scopes with stable generation-qualified backing, no shared native writer, no alias activation, no implicit state-decay reliance, no unknown indirect/descriptor/resource access, no split barriers, no CPU publication or provider callback, no interposed native mapping/residency/signal. Set complete/scope_independent only after validating all native work. Everything else is opaque. If no real workloads satisfy this, report zero coverage and extend the certificate producer instead of weakening it.
4. Run queue_scope::plan(scopes, lists.len(), 128, 65536) in both submission paths. On Err use original cuts. On success use returned ends, including final end. Record original/retained cut counts and rejection reasons, independent of meter mode. Never split a pre-existing larger scope to enforce the bound. Keep one existing final producer Signal and existing visibility/retirement logic unchanged for this slice. Preserve actual execution order, not just output hashes.
5. Initially compare planning-only retained cuts to actual RGP submissions. Then opt in for the proven class; test debug, native buffer/texture cases, alias/generation reuse, deferred publication, indirect/opaque inputs, mapping changes, failure and negative fallback. Verify actual fewer Execute calls and equivalent output. Accept only with native coverage and reproducible rendered improvement, not merely a smaller theoretical number of calls.

The attached Rust module is the actual bounded cut-selection algorithm. It intentionally does not claim that the current HostList metadata is a certificate. Node's batch mode provides an independent readable contract and fixtures for reviewing the producer.

### C. Split producer-completed and CPU-published epochs; retain guest fence semantics

This is the next runtime structural change if cut/observer tests and actual traces still expose CPU gating:

- In Flight, define a producer completion identity (native queue generation + monotonic fence value) independent from the landed/guest publication number. Preserve FINISHED as the legacy publication watermark. Do not redefine FINISHED to mean native completion globally.
- Extract the exact owned data needed by read_backs, card_done, own.landed, shadow publication and Late::Write into a LandingRecord before recycling anything. Recycle only resources whose last GPU use is completed and whose CPU landing references are detached/owned; keep descriptor/shadow/maps/allocations that still participate in pending publication. Use generation-qualified ownership and two explicit counters/credit limits, rather than a single lists-in-air count.
- For Job::Wait and value dependencies, maintain explicit producer tickets only for already-submitted proven GPU producers. On same native queue the earlier producer is ordered; on another queue enqueue a GPU wait on its exact private fence value. The consumer must be certified not to need CPU-side refresh/publication for this dependency, and preserve visibility, layout and alias transitions. An unknown producer, ambiguous fence rewrite, CPU-written wait, unavailable mapping identity or future producer falls back to existing wait/landing handling. Never insert a GPU wait on a producer behind it on the same queue.
- Keep guest completed(), SetEventOnCompletion and Late::Signal publication unchanged until their full CPU-visible contract is established. Do not signal the emulated public guest fence merely because a GPU fence completed. Record whether an internal consumer waited on GPU completion or CPU publication. CPU fence signals/rewinds and events must retain original semantics; private native timelines never rewind. Device removal (UINT64_MAX) is not successful completion. Failure must abort/poison affected work rather than recycle.
- Validate independent negative fixtures: GPU writer→GPU consumer without CPU touch; writer→CPU read; CPU overwrite between producer and consumer; multiple queues and out-of-order completion; mapping retire/reuse; guest CPU fence signal/rewind; late publication while GPU-only allocator slots become available. Then run actual title coverage and compare against old path.

This removes a whole dependency, not just the cost of copying 1 MB. Coordinate with other physical-memory agents; do not build a second competing ownership authority.

### D. Implement real title compute routing, not the existing planner switch

After C establishes safe per-queue producer completion and ownership, complete one narrow native COMPUTE path. There is currently a planner, not a running compute backend.

- Create a native COMPUTE queue and private monotonic fence, allocator/list pools segregated by native type. In list::new_list and host::new_list/make_list, preserve title kind and native recording eligibility; a DIRECT-recorded list cannot be submitted to a COMPUTE queue. Do not just change the execution destination. Use the existing thin/recorded command representation to classify or re-record a narrow eligible compute packet with actual COMPUTE list/allocator. Fallback to a fully retained original DIRECT representation for unsupported calls; no lost work if an unexpected opcode is encountered.
- Track all native accesses with generation-qualified physical identity, compatible resource layout/access and producer/consumer visibility. Restrict initial class to complete compute-only independent buffer operations, no graphics/mesh commands, provider calls, opaque indirect argument/descriptor access, incompatible texture state, depth twins, split barriers, pending tiled mappings, or CPU-visible waits. Root/PSO/descriptor ownership must survive actual execution. Do not route based solely on title queue kind or the existing Plan::place verdict.
- Build native waits only from proven already-issued producer fence points and required logical title ordering. Keep independent queue completion ledgers; one global FINISHED number cannot establish completion of both engines. Retain unknown work on the established direct path behind required synchronization; no speculative release of shared resources. For per-queue timestamp calibration, use each queue's actual frequency and QPC samples; do not apply the direct clock blindly.
- Demonstrate a native two-queue correctness microfixture with both dependent and independent workloads and observed overlap, then activate a proven title class. Measure actual queue activity and critical-path savings, not merely planned compute counts. If no real eligible title work or useful overlap, retain correct direct behavior. Scheduling compute on the same CU array may not increase throughput when graphics is already shader/memory bound.

### E. Apply exact causal tracing and barrier precision to next bottleneck

Use title allocation IDs, native resource IDs/generations, submission scope IDs, actual fence signal/wait identities, producer/consumer operations, and frame identity. Export local compact events with calibrated monotonic clocks and bounded loss counters. No raw proprietary payload uploads. Existing timeline is sufficient for envelopes and exact-ID observations; queue_lab.cjs timeline explicitly refuses to infer busy time from missing stamps, or causality from last wake. Use the RGP hardware trace for actual occupancy, event and barrier overlap. Export an explicit r7.dependency-dag.v1 graph only for edges supported by source/actual trace; tag candidate edges with exact evidence. The max-plus solver calculates optimistic edge sensitivity, not guaranteed FPS.

For barrier lowering, bind title Sync/Access masks to actual native operations, including our own copies/compute/metadata. Preserve layout/alias/CPU-visibility scopes and state transitions. Use narrowed native access flags only where equivalent; unknown or translated operation mismatch keeps broad barrier. See existing list.rs replay_narrow_barrier_groups and barstat::Track. barstat's statistical redundancy estimate is not proof of removable barriers. Measure application vs driver-inserted barriers, exclusive drain time, resource layout transitions and hardware cache effects; no count-only success claim. Coordinate with other lane owners, avoid duplicate barrier compiler implementations.

## 4. Decision gates, not another endless profiling cycle

The owner wants rendered FPS, not an increasingly elaborate benchmark. On the current ~37.4 ms result, 60 FPS requires ~20.7 ms actual critical-path reduction. Latest structural map at ed46566 reports 647 graphics submissions and ~2,050 barrier calls in r94, but those labels/counts must be reconciled with actual API Execute calls, hardware command buffers and different capture clocks. Do not equate them. The older r62 capture had 62 graphics submissions, 829 command buffers, 268 timestamp/resolve operations; 49% idle in that captured frame. The latest map reports ~91% busy from a queue-gap tracker, not proof of useful shader occupancy. Re-measure only the narrow ambiguity that controls an implementation decision.

- Native lab: compare exact-output modes and paired effects. If removing cuts or meter has no material native effect across multiple loads, deprioritize that specific mechanism rather than tuning the probe. If positive, implement the eligible slice and verify actual title activation.
- Counterfactual DAG: remove only a hypothesized compatibility edge from a complete explicit model. A saving of zero means this edge is not on the modeled critical path. An optimistic nonzero is an upper opportunity under the modeled durations; validate causation through native code and equivalent-work title run.
- For every accepted candidate preserve exact commit/tree/executable hash, effective arguments/settings, NOFG rendered/title cadence, verified workload markers, cache warmth, crash/dropped-work status, frame interval distribution and activation. Compare repeated matched windows. Do not sum GPU spans, CPU blocked times and overlapping barriers. Do not claim stable 60 from menus, frame generation or skipped work.
- No time/turn limit imposed by the owner. Use included allowance; no API charges, no overwriting installation, no game-file modifications, no protected-data extraction. The new game map uses read-only accessible structures; use it to select source and hardware probes, not infer undocumented engine layouts from names alone.

## 5. Primary references and exact tools

- [Microsoft ExecuteCommandLists semantics](https://learn.microsoft.com/en-us/windows/win32/api/d3d12/nf-d3d12-id3d12commandqueue-executecommandlists)
- [Microsoft resource state promotion/decay](https://learn.microsoft.com/en-us/windows/win32/direct3d12/using-resource-barriers-to-synchronize-resource-states-in-direct3d-12)
- [Microsoft multi-engine synchronization](https://learn.microsoft.com/en-us/windows/win32/direct3d12/user-mode-heap-synchronization)
- [Microsoft D3D12 timestamps and calibration](https://learn.microsoft.com/en-us/windows/win32/direct3d12/timing)
- [Microsoft enhanced barrier access scopes](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/d3d12umddi/ne-d3d12umddi-d3d12ddi_barrier_access)
- [AMD RGP frame and barrier semantics](https://gpuopen.com/manuals/rgp_manual/overview_windows/)
- [Microsoft PIX usage warnings](https://learn.microsoft.com/en-us/windows/win32/direct3d12/using-resource-barriers-to-synchronize-resource-states-in-direct3d-12)

Audit existing trace, explicitly choose a representative interval in trace microseconds:

    node .\queue_lab.cjs timeline D:\path\capture.json 100000 150000

Audit raw recent-ring CSV segments with explicit elapsed-ms window:

    node .\queue_lab.cjs frames 179315.409 239315.409 D:\path\frames-000.csv D:\path\frames-001.csv D:\path\frames-002.csv D:\path\frames-003.csv

Do not supply first/worst sampled rows or infer world state from row count. A selected scene/window remains an explicit experimental input. Node tool supports current numeric CSV schema only, rejects partial/duplicate/lost selected rows. It reports host-interval percentiles separately from title-present cadence. Compare workload counts and actual scene markers before assigning performance meaning.

The original title's resource semantics and hardware's actual capabilities are the specification, not the existing compatibility runtime. The complete vertical slice must be implemented and validated against actual gameplay.
