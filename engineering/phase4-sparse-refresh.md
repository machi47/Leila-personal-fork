# Preserve sparse shadow reads through submission preparation

## Removed work

The prior pending-refresh, batch, refresh-ahead and refresh-front planners joined
all reads of one shadow into a minimum/maximum envelope. For two 4 KiB reads
256 MiB apart, that asks the shadow layer to process **268,439,552 bytes** instead
of the requested **8,192 bytes**. Dirty/write-watch filtering may reduce the
actual copy, but the envelope still expands lookup, scanning and possible
merge-under-flight dependencies into an unread gap. No target-game incidence or
FPS benefit is assumed here.

`host/sparse_refresh.rs` now keeps an ordered union of actual half-open ranges.
The production host paths use these intervals for stale-under-flight checks,
write-watch requests and CPU refreshes. Refreshes before GPU writes retain their
existing per-part/first-write eligibility. Ordinary `Batch::add` retains its
single owner/index entry, then expands only fragmented owners at the refresh
boundary. Single contiguous owners retain their existing vector without a
second buffer traversal or interval allocation. A selective flush consumes only
its owners' intervals; owners held for a later flush retain theirs.

## Bounds and correctness

The first contiguous interval is inline. At most 64 disjoint intervals are kept
per shadow per batch; encountering a 65th disjoint interval conservatively
returns to the original whole envelope. Empty/reversed intervals are omitted;
checked/saturating endpoint formation prevents a wrapped pending read.

This does not remove required fences, drop any declared read, alter GPU writes,
or declare a pending write complete. It avoids a wait only when the preserved
read union does not intersect that pending write. Existing shadow mapping,
write-watch epochs, partial-page stamps, copy locks, and GPU ownership checks
remain the authority for each requested interval. Overlapping intervals are
joined, so the same owner's fragmented refresh jobs have disjoint byte ranges.
The upstream `Shadow::copy_stale` only stamps a full page when the refresh covers
that page; partial refreshes do not silently consume another interval's epoch.

The ahead-of-write cache now retains up to 64 proven intervals per owner, so
alternating reads of already-refreshed sparse regions do not repeat the work.
Its overflow rule deliberately differs from the request planner: it forgets old
proofs and retains only the newest interval. It never labels a hole initialized.
A cached last interval is only a fast positive lookup; a miss checks the other
proven intervals instead of immediately scheduling another refresh. Existing
title-write and alias invalidation still removes affected owners' proofs.
General GPU version forwarding and deferred CPU visibility remain separate work.

## Validation

Executed portable production-module fixture: **10 passed**. This covers 512 × 64
randomized union steps against a byte bitmap, adjacent/overlap/bridge shapes,
address limits, fragmentation fallback, part/write ordering, and the sparse
read/pending-write-gap case. Command:

```powershell
rustc --edition=2024 --test tests/fixtures/sparse-refresh.rs -o sparse-refresh-tests.exe
./sparse-refresh-tests.exe
```

Three native CPU integration regressions are added under `host::refresh_tests`,
selected by `phase_four_sparse_refresh`. They exercise the actual Batch path,
write-watch partial-page behavior retention of a real pending gap write, and repeated alternating reads from the
actual ahead cache.
They require Windows and are **not run on the Linux editing host**. These tests
do not require a physical GPU. Windows compilation, native execution and target
Radeon/game parity remain necessary gates; no measured game speedup is claimed.
