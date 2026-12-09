# Native performance review: publish the data needed to choose substantial work

## Purpose and current scope

The objective is native 3840×2160 internal rendering, genuinely rendered FPS, and preserved visual quality. The immediate job is to make the existing Windows-side evidence usable by independent reviewers. This is an evidence-export assignment, not a new profiling framework, another settings sweep, or authorization to change quality settings.

Start with source/data through fork `c2a763b` and M19 engine `ec9bfa0`, verified tree `dcdb6aba985ea30d9fdc4753205c0ba07776fa6a`. Record newer identities if local work has advanced. The latest transcript parks M10 Part A; this assignment does not reopen it. The existing dependency context pack is useful, but its barrier example is only one part of the frame.

**Deliver actual data files first. Do not delay the first publication until a universal resource-access analyzer, perfect native replay, or complete frame graph exists.** Publish what already exists, with missing fields explicitly unknown, then fill the small gaps below.

The adjacent [published-evidence-index.json](published-evidence-index.json) indexes the currently published results and their limitations. It is an index of existing evidence, not a new measurement or a completed export of the local data.

### Subsequent work checked at 12:04 p.m. MST

The development branch advanced through `8c1db58` while this assignment was prepared. It now publishes `pass-efficiency-f111.md`, `frame_atlas.py`, `pass_efficiency.py`, and a free-roam stutter report. These are useful additions; incorporate them rather than restart their work.

The pass-efficiency table includes graphics and compute and uses existing per-command hardware-counter samples. Publish its actual `counters_merged2.csv` inputs, original counter availability/units and merge procedure. The table alone cannot establish the ordinary native frame's bandwidth limitation: commands were sampled individually, and the parser converts blank metric cells to zero. Missing values must remain distinguishable from measured zero.

The new atlas script exports pipeline aggregate timing, as described in section 2 below. It still lacks the executed-list-to-source-list mapping, discards parsed descriptor view ranges, and uses zero for absent native/1440p program rows. Its `last_report` selection groups rows by timestamp second and a count threshold; publish explicit report/window identity rather than treating that heuristic as completeness. Extend this script and the existing collectors where useful; do not create a competing atlas.

The free-roam report concerns the older M10 shortcut at 1440p internal, 4K output, FG on and RT off. It reports 46 of 51 one-second bins containing a >=300 ms hitch also containing a first pipeline bind. Preserve the underlying event rows and durations so correlation and actual blocking work can be checked. Keep that stutter problem separate from steady native-4K throughput. The reported disabled preload is a concrete delivery issue, not evidence that a whole Xbox OS is being emulated.

## 1. First data drop: existing files, exact identities, no new GPU runs by default

Create one versioned snapshot under `engineering/r6-review-data/snapshots/<snapshot-id>/`. Use the established commit/push workflow. Keep large local binary payloads out of this public repository under the user's standing rule. Publish reviewed derived text/JSON/CSV, runtime source and analysis scripts. A second independent GPT chat should be able to fetch this directory and follow its index without a transcript relay.

| Public artifact | Existing local source | Required content and purpose |
| --- | --- | --- |
| `manifest.json` | Existing run metadata, source/build manifests, runtime output | Fork commit; engine commit/tree; EXE hash; production/diagnostic features; driver/GPU; relevant tool versions; run/capture IDs; actual internal/output size; workload and time window; cache/override identity; effective relevant settings; instrumented/uninstrumented status; file hashes and omissions. Record RT and known shader exclusions separately from the intended quality target. |
| `runs/<id>/frames.csv` and `frame-summary.json` | Real `frames-000.csv`… and existing frame summaries | Individual frame rows for the current native baseline and relevant A/B runs, preserving rotation order, sequence, missing/pending counts, units and measurement scope. Never substitute synthetic test fixtures or another average for the actual rows. First/worst subsets must be identified as subsets, not additional frames. |
| `runs/<id>/launch.json` and `runtime-output.txt` | `metadata.json`, phase/events files and original logs | Relevant effective arguments/settings, activation/refusal messages and workload boundaries. Remove credentials, account/save identifiers and personal paths from the public copy. Preserve local originals and document the extraction/redaction. Do not dump the entire process environment. `.log` is ignored by the current repository; use reviewed `.txt` exports or explicit staging. |
| `captures/<id>/analysis.json` and `coverage.json` | Existing replay reports and coverage records | Loop timings, complete pipeline/category results, full output hashes, exact texel-comparison results, errors, completeness and eligibility. Preserve failures. Label f111 as the older 1440p workload and identify its actual replay build, shader overrides and restoration mode. |
| `captures/<id>/resources.jsonl`, `commands.jsonl`, `descriptor-versions.jsonl` | Field projections of existing `--export-evidence` outputs | Resource IDs/descriptions, dimensions, formats, placements/ranges, command order, pipeline IDs, descriptor updates and binding provenance. Opaque blobs, raw command wire encodings and resource contents stay local. Keep relative offsets and stable IDs needed to establish aliases; unknown physical identity remains unknown. |
| `native-events/` | Existing native RGP/event exports and counter tables, where available | Ordered events with queue/list/submission IDs, timestamp units/frequency, pipeline keys, dimensions, waits/barriers and available counters. Preserve calibration/availability flags. If only an instrumented capture exists, say so; do not relabel replay or a serialized pipeline meter as ordinary native execution. |
| `shaders/index.json` and `shader-stats.csv` | Existing shader-evidence index and compiler/census outputs | All pipeline stages and actual selected source/variant/host identities; translation settings; registers/LDS/scratch/wave width; instruction-class counts; status of every missing/failed measurement. Strip shader code, DXIL, binary blobs and opaque payloads. |
| `experiments.jsonl` | Existing positive and negative run outputs | One record per compared change: exact control/treatment, workload/settings, altered semantics, raw-data paths, timing scope, outcome and limitation. Include failed and neutral results, not only promising results. |

Useful existing local layout is `<install>/diagnostics/session-*/`, with `evidence/shaders/` and `evidence/replay/capture-1/` beneath it. Manual benchmark runs can live elsewhere; resolve their actual paths rather than assuming the GUI directory or AppData contains them. Save payloads are not needed for the public pack; use a nonidentifying workload fingerprint.

Begin with the current native baseline, M19 fold comparison, native legacy-multiply diagnostic, barrier experiments, and existing f111 reports. Existing RGP capture `n015` and n006/p133 meter outputs are useful with their original provenance. No additional capture is required merely to make the first drop.

### Existing automation already does much of this locally

The launcher already collects frame CSVs, bounded logs, shader evidence, a bounded GPU capture and post-run reports. It explicitly sets `network_upload=false`; committing source does not publish those local files.

The current diagnostic archive can contain up to 448 MiB and includes original shader/replay/resource payloads. The older text-only 16 MiB README is stale. **Do not upload that ZIP or the whole structured export wholesale.** `resources.json` includes root-signature/pipeline blobs, and `commands.jsonl` includes `wireHex`. Generate a public field projection.

Use the installed diagnostics helper for both export and replay. The existing CPU-only structured command is `leila-analysis.exe replay <capture> --export-evidence <output>`; it creates no GPU device. The entire replay subcommand is diagnostics-only, so the normal production binary rejects it. Record the helper's build/hash independently of the gameplay binary; use a current qualified helper rather than assuming an older packaged one matches M19.

## 2. Small missing export: ordered timing intervals, not another aggregate table

The current command `--timing detailed --top 4000` does **not** output a per-command frame atlas. It increases a pipeline aggregate table.

In reconstructed M19 `crates/leila-gpu/src/replay/play.rs`:

- `translate`, around line 2605, already emits timestamp queries and records a `Stamp` with query index, category and pipeline/resource identity.
- `detail`, around line 3325, computes intervals but sums them by category/pipeline, takes loop medians and truncates the pipeline table.
- `Report`, around line 156, has no ordered interval table.
- The automatic post-run helper leaves `--top` at the CLI default of 20.

**Extend this existing path to serialize the collected intervals before aggregation.** Preserve raw timestamp ticks and frequency, loop number, variant, command identity, category and pipeline identity. Keep the existing summaries. Do not add another query around every instruction or a separate profiler.

Suggested join fields:

| Field group | Fields |
| --- | --- |
| Measurement identity | `snapshot_id`, `run_id`, `capture_id`, `variant_id`, `loop_index`, `measurement_scope` |
| Execution identity | `queue_id`, `submission_ordinal`, `list_execution_ordinal`, `source_list_id`, `source_command_ordinal`, `emitted_command_ordinal` |
| Timing | `begin_tick`, `end_tick`, `timestamp_frequency_hz`, `clock_domain`, `calibration_status`, `validity`, `interval_boundary_definition` |
| Work | `operation_kind`, `pipeline_id`, `pipeline_variant_key`, draw/dispatch dimensions where known |
| Coverage | original command mapping, inserted/folded/removed work, missing or refused pipeline, truncation/error status |

The mapping must survive replay edits, list folding and repeated execution of one source list. Current `--flow`/`--listing` numbers executed lists; `commands.jsonl` numbers the frame's original list objects. Those numbers are not interchangeable. Carry both identities when commands are selected/edited; do not try to reconstruct the relationship from aggregate table order.

Call the output a **timestamp interval**. Its boundary can include state work and scheduling effects; it is not automatically an isolated shader's exclusive execution time. Keep live native timelines and replay timelines separate. Do not sum overlapping queue intervals as elapsed frame time. Preserve invalid/raw counter values with validity flags rather than converting unavailable values into measured zero.

A pure serialization check plus an existing replay is sufficient to establish that the export corresponds to the already collected stamps. Use the existing testing/build workflow and choose the minimum checks necessary; there is no requirement for another benchmark campaign.

## 3. Expose the large passes across all shader stages

The present compute-only census does not cover the full graphics workload. Export a complete pipeline/event ranking first, with compute, vertex, mesh and pixel stages where used. Join each PSO to the **actual runtime-selected shader variant**, not just a convenient offline retranslation or a short display hash.

For the highest-cost verified native work, start with two or three focused dossiers. Each should describe:

- What the pass computes, its mathematical inputs/outputs and precision/rounding requirements.
- Dispatch/workgroup or rasterization shape, loop structure and data-dependent work.
- Input/output extents, format, mip/layer/sample count, buffer stride and view ranges.
- Producers and all known consumers, including later frames, indirect arguments and CPU reads.
- Neighborhood/global dependencies, atomics, temporal history and synchronization.
- Current compiled registers/LDS/scratch, instruction mix and valid hardware counters.
- Whether the proposed opportunity is translation overhead, redundant work, intermediate traffic, algorithm structure or overlap.

A table saying “GI costs 8.4 ms” does not identify a faster equivalent GI algorithm. A useful dossier must explain what that work does and which state must survive. Do not assume that two 4K intermediates can be fused merely because they have equal dimensions; group/global synchronization and future consumers can prevent it.

For the compiler targets already identified, export derived counts of Boolean selects/loop phis/materialize-recompare operations, indexed-VGPR window size and proved bounds, and legacy-multiply checks retained/elided by sound proofs. Much of the existing shader-evidence index already records identity, user-data/root-view metadata and operation counts. Preserve its 32-entry caps and `truncated` flags.

Keep original shader code, translated DXIL/disassembly and full captures local under the standing public-repository rule. Publish analyst-written algorithm summaries and derived tables. If a concrete replacement cannot be assessed without a selected shader's semantics, identify that exact missing artifact and the decision it blocks. Do not silently publish it or pretend a resource-label graph supplies its algorithm. Any separate private sharing would need the user's authorization.

## 4. Resource access: retain uncertainty and versions

The translator can derive conservative access expressions for supported cases; it cannot generally determine every dispatch's exact read/write set statically.

Current `crates/leila-shader/src/resource.rs` includes two dynamic address components and sources such as phi/select, fetched values and per-lane values. `emit/lower.rs` handles data-dependent descriptor indices. Export fixed/bounded expressions where proved and explicit unknowns elsewhere. Do not wait for universal analysis before publishing useful metadata.

Distinguish these states in the public graph:

| Status | Meaning |
| --- | --- |
| Bound | A descriptor or resource was available in binding state |
| Potential access | Conservative source analysis permits this access |
| Proven access expression | A validated expression/range is established, subject to its stated assumptions |
| Dispatch-resolved candidate | Actual constants and descriptor version resolve an expression to these candidate views |
| Observed | A particular observation saw an access; absence is not a proof of non-use |
| Unknown | Missing bounds, identity, data-dependent index, coverage or unsupported analysis |

`--flow` heuristically treats aligned root words as table bases and scans a bounded number of slots, default 40. It shows candidate bindings, not proof that the shader reads/writes those slots or that unlisted slots are unused. Existing structured export correctly says `descriptorAccessesProven=false`; retain that distinction.

Resource edges need view byte/subresource ranges, descriptor version at execution, and backing identity. Different host resource IDs can refer to aliased title memory. A placed host heap+offset is useful evidence but is not a complete guest allocation-generation ledger. Preserve atomics, copies, indirect arguments, predication, queries, transitions, aliasing and cross-queue/CPU dependencies when known. Unknown accesses do not justify dropping ordering.

## 5. Correct the current context pack before reviewers use its numbers

The following are evidence corrections, not new experiments:

1. **n006 pass costs are intrusive meter attribution.** The consolidation reports a 61.4 ms measured frame versus 43.8 ms unmetered and calls the values shares. Later it explains that waits were charged to the bound pipeline, contrasting 9.5 ms attributed geometry with 2.8 ms replay geometry. Those are different measurements, not interchangeable absolute costs. Keep them alongside the newer native event evidence rather than treating them as a current critical-path breakdown.

2. **The blanket “ALU overhead was neutral, therefore memory/texture bound” conclusion is outdated.** The native plain-multiply diagnostic reports roughly 39.73→36.82 ms of GPU list time. It changes semantics, so it is not an accepted optimization. But it contradicts treating an older 1440p neutral result as a universal native bottleneck diagnosis. Static instruction ratios do not establish the runtime bottleneck.

3. **Include the failed native barrier-removal trials.** They lost the device before the intended gameplay window and did not improve the compared cutscene windows. They are neither a successful native optimization nor a qualified steady-gameplay negative bound. Keep this result beside the older f111 replay's −1.7 ms observation; do not omit either or claim barriers can never matter.

4. **The all-barrier and allocator-skip deltas are configuration-specific diagnostics.** They are not universal native upper bounds, and they cannot simply be added. f111 is 1440p; some replay runs exceed VRAM budget, omit other queues or use different shader overrides. `--no-restore` retains mutated resource contents between loops. Record the actual variant and coverage next to every number.

5. **One short picture hash is not complete correctness evidence.** Existing reports already provide full hashes, exact per-loop texel comparisons including HDR/alpha, repeatability, validation errors and eligibility. Publish those. They still do not prove hidden allocator/history state or correctness in later frames and other schedules.

6. **Do not silently run old hardcoded scripts as current-native evidence.** `emit_bench.sh` targets an older r46 corpus; `counters_only.ps1` contains older M5/rtA/skip settings. Supply the exact scripts and parameters actually used. Check instruction-code bounds before classifying embedded data as instructions.

The detailed source pointers and existing result locators are in the evidence index.

## 6. Architectural question: which console mechanisms should become PC implementations?

The title's ordinary CPU code already executes directly on a Windows host thread. Imports are resolved to HLE, host or title implementations; selected unsupported instructions are patched/handled. This execution path does not boot a whole Xbox OS or interpret every title CPU instruction. PC D3D12 and host-compiled shaders are already used.

The deeper goal is still valid: preserve game-visible behavior while replacing expensive console-specific mechanisms with PC-oriented internals. A thin compatibility interface can remain while its implementation changes substantially.

| Candidate scope | Substantive change | Evidence needed to choose it |
| --- | --- | --- |
| Resource ownership/coherence | Share physical backing and authoritative state, choose CPU/GPU-friendly storage, avoid duplicate mirrors and unnecessary transfers | Actual alias/generation relationships, CPU consumers, copy/landing paths and critical-path cost |
| Command/dependency backend | Translate the workload into resource dependencies and useful host batches/queues rather than reproducing every guest boundary | Ordered native events, dependency expressions with unknowns, guest fence/query/CPU visibility requirements |
| Shader translation | Preserve ranges, control-flow and arithmetic meaning while avoiding expensive low-level representations | Actual selected variants, compiler dataflow/ISA statistics and native pipeline cost |
| Selected rendering-pass replacements | Use an equivalent host-oriented algorithm or work decomposition, remove redundant intermediate traffic where legal | Actual pass semantics, producers/consumers, temporal state and verified cost; labels and sizes are insufficient |

“Time in title lists” is not proof that all that time is irreducible game work. Those lists contain the runtime's translated shaders and chosen host representations. Conversely, removing an API shim or recompiling an already-native CPU executable does not automatically eliminate GPU work. The data pack must expose the physical cost and semantics needed to choose among these backend changes. No single overhead experiment establishes the ceiling of a selective port or the feasibility of native 60 FPS.

## 7. Delivery and review workflow

Publish the first data drop immediately after extracting the existing files. The manifest should list each expected artifact as present, partial, unavailable or not yet collected; absent timings/accesses must not become zeros/empty sets. Keep the first export scoped to one identified native workload plus clearly separate existing diagnostic comparisons. Add other scenes only when they resolve a specific generality question.

The data is usable when a reviewer can trace a cost from **run/capture → ordered timing interval → command instance → pipeline and selected shaders → resource/view relationships → quality/build/coverage**. A second page of prose without those joins is not completion.

Independent reviewers can then divide the work into: compiler representation, large-pass algorithms/dataflow, and memory/scheduling/PC integration. Use one frozen snapshot across reviews. Each recommendation should identify the exact expensive work, a semantics-preserving implementation point, the affected critical-path time without double-counting, and the smallest unresolved fact. Do not require each reviewer to promise five FPS or invent a large task just to meet that number.

This division uses GPT for independent analysis of inspectable evidence and the local agent for source changes, builds and hardware feedback. It does not require more model polling while scripts run. Preserve the current work at provider limits and avoid restarting surveys after compaction.

## Source locations verified in M19

| Area | Source locations |
| --- | --- |
| Automatic evidence and post-run commands | Fork `launcher/src-tauri/src/evidence.rs`, `launch.rs`, `capture_transport.rs`, `diagnostics.rs` |
| Structured replay export and coverage | Engine `crates/leila-gpu/src/replay/evidence.rs` |
| Timestamp collection, aggregate-only detail and parity report | Engine `crates/leila-gpu/src/replay/play.rs`: `translate`, `detail`, `Report`, `write_report_json` |
| Flow heuristic and descriptor versions | Engine `crates/leila-gpu/src/replay/play/look.rs` |
| Selected shader identities/metadata | Engine `crates/leila-gpu/src/shader_evidence.rs`, `shader_cache.rs` |
| Dynamic resource-address categories | Engine `crates/leila-shader/src/resource.rs`, `emit/lower.rs` |
| Published results and later qualifications | Fork `engineering/R6-STATE.json`, `engineering/r6-closure/CONSOLIDATION-2026-12-08.md` |

Engine paths above refer to the reconstructed M19 tree, not the older `engine/base-d` files in isolation. Use the existing source recipe plus `engine/candidates/r6-m19-ec9bfa0/` or the exact newer exported packet.
