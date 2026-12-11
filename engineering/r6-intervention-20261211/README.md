# R6 intervention — December 11, 2026

This packet supplies a source patch for a concrete allocation-growth defect and a bounded repair specification for the capture gap blocking the measured native-4K movrel result. It is based on fork head `7d83d1f7f2ac4bc2b1559936d4300a8a68db13e2`.

## Deliverables

- `pool-growth-recheck.patch`: production allocator change and two deterministic Rust regression tests.
- `capture-validation-review.md`: the recorder input-coverage defect, exact source entry points and the remaining movrel acceptance condition.
- The active intervention at the top of `engineering/R6-PASSIVE-STEERING.md` and corrected active fields in `engineering/R6-STATE.json`.

## Confirmed source defect and patch behavior

`pool::take_from_with_growth` checks pool capacity under its lock, releases the lock to allocate a block, then previously published that new block unconditionally. Two or more workers can all miss before any publishes; each can then pin a separate 64 MiB block with a small live allocation even when their requests fit into far fewer blocks.

The patch rechecks capacity after a successful out-of-lock block allocation for ordinary allocation paths (`ahead == 0`). If another worker supplied usable space, it takes that space and releases its redundant newly created block **after releasing the pool lock**.

It preserves:

- live allocation addresses, sizes and alignment;
- existing fence/retirement delays and resource ownership;
- the existing ahead/readiness path;
- failed and deferred growth behavior and backoff.

Fullest-first allocation and empty-block reclamation already exist. The change addresses the race that can seed sparsely occupied blocks before those policies can help.

This prevents one demonstrated overgrowth mechanism. It does not drain already pinned blocks, prevent all temporary concurrent allocation peaks, or prove that this race explains all 28 observed staging blocks. No RAM reduction or FPS improvement has been measured for this patch.

## Source provenance and checks actually completed

The published 92-patch export was inspected. Its only change to `pool.rs` is patch 0070's report addition. The reconstructed current pool blob is:

`844f521229617576cb765b7c7dc6ff7a64951708`

The patch applies cleanly to that reconstructed current file, and applying it reproduces the proposed source exactly. The production path and tests were independently read by another reviewer.

**The Rust tests have been prepared, not executed.** This review environment has no Rust/Cargo toolchain or Windows GPU runtime. A clean patch application is not a compilation or runtime correctness result.

## Integration in the existing Windows engine worktree

Preserve unrelated local changes. From the engine worktree that contains `crates/leila-gpu/src/pool.rs`, first check the patch against the actual current tree. The current engine may have local changes newer than the export; resolve any real conflict by reviewing the affected function, not by resetting the tree.

```powershell
$PatchPath = 'D:\Dev\Leila-personal-fork\engineering\r6-intervention-20261211\pool-growth-recheck.patch'
git apply --check $PatchPath
if ($LASTEXITCODE -ne 0) { throw 'Patch needs reconciliation with the current engine tree.' }
git apply $PatchPath
if ($LASTEXITCODE -ne 0) { throw 'Patch application failed.' }
cargo test --release --locked -p leila-gpu --lib pool::tests::racing_host_growth_reuses_capacity_published_by_another_thread -- --exact --test-threads=1
if ($LASTEXITCODE -ne 0) { throw 'Concurrent growth regression failed.' }
cargo test --release --locked -p leila-gpu --lib pool::tests::redundant_host_growth_is_released_outside_the_pool_lock -- --exact --test-threads=1
if ($LASTEXITCODE -ne 0) { throw 'Outside-lock resource release regression failed.' }
```

The concurrency test forces 8 and 16 workers to miss before any can publish, then checks that eight 8 MiB pieces use one 64 MiB block and sixteen use two. It also checks distinct nonoverlapping ranges, alignment and preserved retirement delay. The second test verifies that the discarded speculative block is released outside the pool lock.

Use the existing focused pool regressions for failed/deferred growth and ahead/readiness, then build the normal candidate. Do not rerun unrelated full suites merely to rediscover known baseline failures.

## Native outcome to record

Use the already-existing staging-pool report during the next relevant native run: allocated block bytes, live bytes, free/resting bytes, and process commit/working set at the same point. Record whether this patch reduces the excessive block footprint. Do not equate cumulative bytes retired with bytes returned to Windows.

The existing n152 census already identifies the staging pool at 28 × 64 MiB (1,792 MiB) with a reported live peak of 325 MiB. Repeating that census is not the next task; implementing the source correction and observing its actual effect is.

## Performance priority

Plan127 measured the movrel candidate at 23.26/23.12 FPS versus 21.70/21.94 FPS at native 3840×2160. It remains a candidate because the most important shader lacks a faithful, exercised same-input comparison.

Finish that comparison before spending another full ABBA series on the estimated 0.3 ms uniform-branch opportunity. See `capture-validation-review.md`: disabling page buffers alone does not repair the separate missing-initial-content problem for unrecorded castable textures.

The owner already said “continue” after the identified low-memory stops. Preserve that authorization for the same jobs while honoring any new supervisor stop. Keep expensive compiler concurrency at one; do not disable the memory-pressure supervisor.
