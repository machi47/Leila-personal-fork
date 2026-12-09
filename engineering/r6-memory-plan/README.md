# R6 memory and scheduling: implementation handoff

Reviewed 9 December 2026 against fork **686987fa690be7ac7ac0c46eec78ac48346cdbaf** and reconstructed M19 engine tree **dcdb6aba985ea30d9fdc4753205c0ba07776fa6a**. This is an implementation recommendation based on source inspection and the published record. It contains no new Windows/gameplay measurements. Exact source hashes and evidence limits are in [evidence.json](evidence.json); the hardware/API references are in [RESEARCH.md](RESEARCH.md).

## Resume here

**Continue M10. Make the first production slice share the backing of exact-match registered buffers, with a separate binding for each title address.** Do not make the first alias's address the lifetime of shared physical storage. Keep the existing Shadow implementation behind the new boundary initially; this does not require replacing the entire memory manager.

The published continuation proposes a shared Arc, eight alias addresses, scalar address canonicalization, and clearing sibling entries when the original entry disappears. Three source findings require a stronger boundary:

1. In the exported engine, `watch::lost` only logs; it does not mark a Shadow invalid. Removing a table entry does not revoke outstanding references or preserve GPU-newest bytes for a surviving alias.
2. Bulk helpers such as `nothing_new_all` and the `ahead` ranges in `nothing_new_with` bypass the proposed scalar canonicalization. An alias range can be clamped to empty and reported unchanged.
3. Mapped GPU_UPLOAD windows use the same pointer for GPU storage and some CPU snapshots/comparisons. That needs a separate CPU access policy, not another alias address in the same structure.

Implement workstream 1 first, then workstream 2. Extend the resulting ownership contract into workstreams 3 and 4. Complete one working slice before expanding its scope. Existing counters and a matched native comparison are sufficient to assess each candidate; a new profiling framework is not a prerequisite.

Preserve the current local engine and the defragmenter fix. Export the already completed early-compute change (`776c86c`) and physical-run helper (`981c083`) with their actual parent/patch order when resuming. They are described on GitHub but their source is not in the reviewed packet. Use the current working engine, not an older reconstruction that would discard those changes.

## 1. Share physical storage while keeping title views independent

### Scope of the first candidate

Admit **exact full-run matches of registered ordinary copied buffers**. Exclude loose windows, direct/placed mappings, heap twins, partial overlaps, textures and demand landing from this first slice. Preserve their current behavior. Insert eligible first-view backings too: the second mapping may appear after the first resource was created.

The physical identity comprises section identity, allocation generation, section offset and byte length. Resource capabilities such as `allow_uav` determine representation compatibility; they do not make the same physical bytes different memory. Initially share only compatible capabilities. If an incompatible or partially overlapping alias appears later, preserve its existing coherence with the shared backing or safely return the whole affected group to the legacy path; silently creating an independent unsynchronized copy is not a fallback.

### Representation and live integration

| Object | Responsibilities |
|---|---|
| Title-view binding | Title VA range, mapping generation/lifetime, resource association, physical offset, shared-backing reference. Its lookup extent stays in title coordinates. |
| Physical backing | One D3D12 resource, one CPU mirror/baseline where required, copied/dirty/pending state, GPU writer/readback dependencies, and residency accounting. No dependence on the first title VA remaining mapped. |
| Resolved span | A retained view/backing reference and checked backing-relative offset/length. The result of resolving a title range, not an unqualified integer address. |

Start at `shadow.rs::Entry`, `Buffers`, `lookup_buffer`, `found`/`remember`, and `inplace.rs::current_cover`/view indexing. Reuse the new local `shared_run` helper after reading its implementation. Obtain generation and coverage in one consistent snapshot; retain/revalidate the actual mapping/section ownership before publishing a backing. A raw recycled section handle cannot be treated as a lifetime lease.

The registry may hold weak backing references. Resource admission, accounting and initialization happen once per backing; racing lookups must not publish two independently authoritative backings. Retain the current allocation-failure path. Invalidation should publish affected keys after releasing the physical-view lock, or follow a documented lock order consistent with lookup; do not introduce a view-table-to-buffer-table inversion.

### Separate byte access from write-watch identity

An owned `inplace::SectionView` is a possible stable mapping for the physical bytes. Keep it alive through outstanding work. It is **not** a replacement address for calls into the title's write watch.

Read/write the bytes through a retained physical mapping or another valid owned storage path; query existing watch epochs using tracked title views. Reuse the existing alias propagation in `inplace::visit_other_views`, `pages_of` and `watch`. Normalize its results into backing-relative dirty/copy state. An upload or landing through one alias updates that shared state once. Do not create a universal new dirty-page subsystem before the first slice works.

The earlier own-mapping experiment failed because replacing `Shadow.start` redirected watch queries to an unwatched address. Separating these two responsibilities addresses that failure. If a stable mapping cannot be acquired, use a proven legacy path; do not retain a naked first-alias pointer.

### Audit the actual boundary, including collections

Use separate types or explicit helpers for title addresses, backing byte ranges and page indices. Convert whole start/length pairs and every range in a batch. Check bounds and overflow before publication. Private backing helpers should receive backing-relative inputs; view adapters should retain title coordinates for watch/range-lock calls.

Cover the named span users in the existing M10 document (`host/card_steps.rs`, `host/place.rs`, `host/upcheck.rs`, `host/lazy.rs`, `host/send/onepass.rs`, `host.rs`) **and** `nothing_new_all` → `new_look`, `nothing_new_with`'s `ahead` ranges, quick lookup caches, pending ranges, descriptor offsets, copy/landing callbacks and direct field consumers. A grep for methods beginning with `at` or `from` is not a completeness proof. Keeping these address domains explicit makes compiler errors useful during the migration.

### Retirement behavior that must exist

When A is unmapped while B still refers to the same physical allocation, revoke A's binding and cached lookup, but keep the backing and GPU-newest state for B. Work already submitted retains the old allocation generation. Reusing A's numeric address or the section's handle must not redirect that work. Retire the backing only after its view/CPU references and all relevant GPU work have finished.

Clearing sibling table entries and allocating fresh shadows does not satisfy this rule. If a canonical title address is retained instead of an owned mapping, implement a real drain/reanchor/state-transfer protocol before it can disappear; that is more than a cache invalidation.

**Candidate completion:** live exact-match aliases bind one resource/coherence state, removal of either alias preserves the other, each physical CPU update is consumed once, and residency counts the backing once. Qualify this before broadening eligibility.

## 2. Give CPU bookkeeping cached RAM, keep mapped VRAM write-only

### Confirmed path, with important limits

`host.rs::mapped_card_buffer` allocates GPU_UPLOAD; `shadow.rs::window_mapped_for` → `made_window` stores its mapping as `Shadow.data`, with `mapped=true` and no separate Card mirror. GPU-written windows can reach `writing`, `relay_merge`/`differing` and `land_back`, which read that pointer on the CPU. This is a source-confirmed path, not a measurement of how much native frame time those reads consume.

Ordinary Card mirrors already use cached L0/private RAM through `buffer_sides`/`CardCpu`. They are not all VRAM reads. Sized write-combined mapped buffers also have exclusions in `gpu_writes`/`shader_writes` that differ from mapped windows; do not generalize the problem to every mapped allocation.

### Production change

Give mapped windows explicit roles: CPU-readable mirror/baseline in write-back RAM, write-only mapped GPU_UPLOAD destination where advantageous, and fence-qualified readback storage for actual GPU-produced results. Reuse the existing Card/mirror/readback machinery; do not add a second parallel coherence implementation.

All CPU comparisons, before-images, merging and partial-update construction use cached RAM. CPU uploads write contiguous changed ranges to the mapped VRAM destination, or use the existing upload/copy path where that is cheaper. GPU-written bytes become CPU-visible through the correct producer fence and readback; a stale RAM copy is not a substitute for reading a new GPU result. Preserve the byte/range merge rules that protect later CPU writes.

Use pooled/range-limited baseline and readback storage, or the established mirror allocation policy. Do not add an unconditional full-sized RAM duplicate for every mapped window: that can exchange one bottleneck for system-memory pressure. Keep CPU storage lazy where the ownership contract permits it.

Keep GPU_UPLOAD for CPU-write/GPU-read uses that benefit from it. For heavily GPU-written resources requiring frequent CPU merge/readback, ordinary device-local backing plus cached CPU state may be the better representation. Select per backing's access contract, not via one global "all in VRAM" or "all in RAM" switch. Both DEFAULT and GPU_UPLOAD consume local-memory budget.

**Candidate completion:** no CPU read of a GPU_UPLOAD mapping in the covered snapshot/compare/landing paths; GPU updates and concurrent CPU edits are still merged correctly; the mapping's write lifetime cannot overwrite bytes used by outstanding GPU work. Use existing submission/landing statistics and the same native scene to establish the net result.

## 3. Extend demand landing and scheduling using physical-range dependencies

This follows workstream 1. The engine already contains `gpu_owned.rs`, `gpu_owned/lazy_back.rs`, a readback engine and adaptive eager fallback. These are opt-in paths, not proof they were active in n077. Extend them rather than introducing another fault handler.

### Remove alias-induced materialization

`gpu_owned::ensure_for_shadow` currently materializes when a requesting shadow ID differs from the recorded owner. Represent ownership by the qualified physical backing and covered range; an equivalent GPU consumer should use the existing GPU-authoritative version. An actual title CPU access still requires a coherent CPU-visible result. Carry this identity through `free_gaps`, `all_owned_by`, landing and invalidation.

### Wait for the relevant version

`materialize_block` currently combines the block's producer fence with `LATEST_SUBMITTED_FENCE`. Replace that conservative dependency only after tracking the last relevant writer/readback and ordering later overlapping writes. A wait token must identify its queue and fence timeline; numeric values on different queues are not comparable.

For each requested CPU-visible version: order producer completion, copy to retained readback storage, readback completion, merge and visibility publication. A later overlapping writer cannot race the copy; retain a version or introduce the required range dependency. Unrelated later submissions should not extend the wait. Device removal, canceled publication and allocation failure must not be reported as successfully materialized stale bytes.

Audit `gpu_owned::drop_range` at the same time: removing one alias currently removes the shared entry's alias records. Surviving mappings must retain valid ownership/protection or be safely materialized and have protections restored. Do not assume ordinary cache removal performs that work.

### Shorten submission serialization with a defined commit boundary

Deduplicate refresh/watch work by physical range and required write epoch within a submission. An already-current backing should not repeat a full refresh for each alias reference; invalidate that conclusion on a real CPU/GPU write or mapping/version change.

Treat the following submission-lock change as a separate candidate after physical ownership and versioned demand landing work correctly. It is not required to finish the first workstream 3 candidate.

`Host::submit` takes `submitted` before watch, landing/refresh and preparation work. Move independently preparable work outside the global submission lock using retained immutable submission inputs and qualified range dependencies. Revalidate versions before ordered publication. Keep queue submission order, fence publication, deferred resource ownership and actual CPU-visible completion semantics intact.

The existing relay copy queue is already real. `host/two_queues.rs` is only a planner; its compute option still records/runs direct lists. After the range dependency layer is working, implement real compute recording/submission only for eligible lists with independent work. Keep RAW, WAR, WAW, atomic, indirect-argument, texture-subresource and alias dependencies. Unknown shader access stays conservative. Do not replace a global UAV barrier with byte-range reasoning unless the API representation and full producer/consumer history make that transformation legal.

**First candidate completion:** a GPU-only alias consumer causes no CPU materialization; a CPU read waits for the required version without unrelated later work; surviving-alias ownership and failure handling remain correct. **Follow-on candidate:** independent preparation proceeds without corrupting ordered submission. A second queue is a later application of these contracts, not the initial deliverable.

## 4. Reclaim proven duplication and place hot resources deliberately

The new placement note reports 2.4–2.9 GB of mapped windows and persistent system-memory textures. That makes placement worth revisiting. The earlier neutral park-dose comparison does not prove placement never matters, and parked bytes alone do not prove a bottleneck.

First reclaim duplicate registered-buffer backings through workstream 1. Next address loose-window capacity only where the full accessed range is known. `named_window`/`tail_of`/`grown` already support alternative coverage and takeover; preserve unknown shader reach, valid descriptor bounds, existing contents and in-flight references. Historical asked spans alone cannot prove that future shader reads stay within them. Prefer bounded regular suballocation/growth before a wholesale sparse-UAV scheme.

Reuse `resource/park.rs`'s migration lifecycle, protection period, bounded movement and `descriptor::slot_use`. Rank eligible resources using actual use/reuse, size and migration cost, not creation time alone. Bound VRAM and system-memory budgets together. Promote a hot system-memory resource only after the copy/descriptor transition is safe and expected reuse can repay the move; prevent oscillation and preserve texture resolution/content.

The 8000 MB render-target knob changes the title's heap-size table (`apps/leila/src/heap_budget.rs`). It is not proof of an 8 GB resident host allocation. Reclaim identified host allocations and duplication; do not subtract displayed live targets from that knob and promise the difference as free VRAM.

**Candidate completion:** fewer actual resident duplicate/slack bytes, stable residency under the same quality settings, and a measured effect for the chosen hot working set. Keep a memory-saving change even if useful for stability, but label a neutral FPS result accurately.

## Focused validation and budget discipline

The key correctness cases are: A/B aliases with A unmapped/reused while a GPU write is pending; recycled section generation; a CPU write through B during landing; batch refresh through B; a late-created alias; partial unmap; incompatible capabilities/overlap fallback; concurrent lookup/remap. For demand landing add surviving protected aliases, failure/cancellation, and an unrelated later submission alongside an overlapping later writer. Reuse existing tests, adding only missing cases that exercise these new ownership risks.

Build the completed slice and use the existing native workload at confirmed 3840×2160 internal resolution, with rendered frames counted and frame generation excluded. Control and treatment must use the same restored defragmenter and other rendering settings. RT/heat-haze omissions in current defaults remain a separate quality limitation; do not call that baseline the highest-quality implementation. Preserve the user's Play settings rather than silently applying benchmark settings to them.

Use existing counters for sharing/bytes, copied/landed ranges, preparation, GPU execution/idle and frame interval. Reuse a short warm comparison, extending it only when noise, correctness or a real difference needs resolution. No switch sweep, no repeated literature search, no new instrumentation platform. The existing ignored `host::bus::shader_reads_and_stores_by_where_a_buffer_lies` test can supply machine-specific throughput if a placement decision needs it; it is not a cache-line latency measurement or a prerequisite for workstream 1.

## What performance is established

The newest M10 note reports n077 landing-off at 46.11 → 44.36 ms: 1.75 ms, approximately 21.69 → 22.54 rendered FPS. The raw phase data and effective settings were not published. Omitting landing is a diagnostic that can change required visibility; it is not a safe optimization or a universal upper bound.

The claimed 8–10 ms combines native idle, older 1440p replay copies and barrier-drain attribution. These are not a demonstrated nonoverlapping native savings budget. Conversely, the older 3.3 ms idle figure cannot cap improvements to busy GPU work, backing representation or residency.

At the reported 46.11 ms baseline, five extra rendered FPS requires about 8.64 ms off the critical frame interval; ten requires about 14.55 ms. This packet identifies production work that removes avoidable mechanisms. It does not claim those frame-time gains before implementation and a matched native result.
