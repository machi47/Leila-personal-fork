# Lane 02 — descriptor lifetimes and deferred work

**State: partial.** Production changes and regression fixtures are committed. The full frozen engine has not been reconstructed or compiled. Do not count this packet as ready or promote it into a release without qualification.

## Source identity and ownership

Campaign source baseline: ab1c98144a06a684cceb48fa603e9a0bfddbf852. Frozen engine tree: b0823df7f44df05c771124b520a733542162b979. Parallel anchor: 74ab0c91b52e25231bab61e94c8d36bc3c43999f. Lane branch started at that anchor. All 84 baseline patch paths were inspected; the five descriptor-affecting patches (0006, 0016, 0018, 0046, 0076) were hash-checked against the manifest and strictly applied to the relevant frozen descriptor files. No claim is made that the entire engine tree or all 84 patch hashes were verified.

The packet changes only descriptor.rs, descriptor/host.rs, and the new descriptor/host/deferred.rs. It does not change the shared patch recipe, engine baseline, public caller signatures, other lanes, heap-owner typed-view wiring, or the launcher.

## Production mechanisms

1. The existing unique host heap ID qualifies deferred records. Heap-owned Arc state replaces global raw-address queues; callbacks retain a weak reference and enqueue only while the state is live, under the same mutex as retirement. The delayed key read is gated by lifetime identity before touching a guest handle. Retirement removes the precise heap's diagnostic range and clears owned pending state. Heap::drop unregisters from SHADER_HEAPS before deferred retirement and retains the existing memory::release_heap operation; HostHeap::drop provides direct-owner cleanup.
2. The owner-local ready queue and pending-list lease map remove cross-heap scans. Cancellation, completion, detached bake leases, restore, and successful consumption are serialized. A completion that occurs during a detached bake lease reserves its position with its actual fence; eligible subsequent work cannot overtake it until the lease is resolved.
3. Coalescing is deliberately limited to contiguous identical non-forced NewLater publications with full identity, handle, key, dependency and lateness fields matching. Existing Made stripes and late-table writes are retained. No distinct fences, forced publication or unrelated slots are merged. The narrower rule can increase occupancy for interleaved duplicates; peak occupancy and latency remain unmeasured.
4. Resource detachment and slot release run as one allocator-locked transaction, with actual retire_resource calls outside both the allocator and SHADER_HEAPS locks. Existing release signatures are retained. Duplicate/overlapping ranges, wrong IDs, empty/out-of-bounds ranges, and retire_resources=false remain supported. The old LEILA_KEPT_APART split path is intentionally removed; its flag no longer changes the transaction. The caller must still obey the existing per-allocation ownership contract; the public API does not encode a fresh allocation token for arbitrary stale release requests after reuse.

## Evidence and qualification

- Patch 02: 26/26 strict source preimage/replay checks. Mail-formatted unified diff was generated mechanically through the connector, not from a full-tree git format-patch invocation. Patches 01 and 03 are genuine local git format-patch output, successfully replayed together with git am on an isolated helper-file repository; final helper blob matched.
- Eight Rust helper regression fixtures and seven native test selectors are recorded. None executed: rustc/cargo absent, direct Git DNS unavailable, no Windows adapter. The existing single-release test is preserved unchanged; batch coverage is extended and new reacquisition and direct host-heap retirement tests added. Actual same-address guest mapping reuse and guest MEMORY retirement are not natively demonstrated by this packet.
- The included seeded JavaScript model checks equivalence of eligible-drain order and counts global versus per-heap visits on the same admitted stream, with deterministic cancellation and retirement. It is not the production Rust helper, a concurrent benchmark, a latency/allocation measurement or proof of GPU behavior. The single-heap case is the dense control. The requested real concurrent-producer, hot-slot, cancellation and teardown benchmark on production helpers remains outstanding.
- The old raw-address reuse and split resource-owner retirement sequences are source-level hazards. No native failure reproduction, target-title crash causation, performance improvement or FPS claim is made.

## Integration gate

Apply in listed order only to the frozen engine after full reconstruction. Check all three patches with actual git am, compile the complete engine, execute all required selectors (no zero-selected or skipped-device passes), then run the required production helper workload with measured timings, allocations and peak memory. Review lock order, guest mapping validity for externally managed mappings, lease ordering, and the allocation ownership assumption. No integration attachment is required for the changes written; lane 01 retains the existing public heap boundary. Rollback means removing all three dependent patches as one unit, not re-enabling the unsafe split retirement switch.

See native-tests.json, evidence/source-validation.json and evidence/queue-structure-model.js.
