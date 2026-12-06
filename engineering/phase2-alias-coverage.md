# Exact placed-view overlap coverage

The old `resource::placed_texture_over` considered only view starts within
256 MiB before the queried range. A larger overlapping texture could begin
outside that window. Each query could also allocate a temporary vector of up to
4,096 resource pointers and recompute footprints after releasing the registry lock.

The registry now maintains merged immutable address coverage alongside its
existing descriptor-to-resource map, under the same mutex. An overlap query is
one ordered-map lookup, with no temporary vector or resource dereference. Unknown,
zero or overflowing footprint sizes conservatively cover the remaining address
range. Half-open bounds preserve adjacent non-overlap. `LEILA_PLACED_INTERVALS=0`
selects a complete descriptor-metadata scan for comparison, never the incomplete
lookback rule.

This is intentionally an index of the **existing retained placed-view registry**.
That registry retains its initial resource references and currently has no erase
operation. It does not make new assumptions about free/remap visibility or extend
resource lifetimes. If registry reclamation is added later, coverage must become
counted or rebuilt when entries are removed; a plain union cannot subtract an
individual overlapping view. Old retained views remain conservative exclusions
for GPU-only copies. Other raw resource lookup APIs are unchanged.

Four production-helper tests pass: a 512 MiB view beyond the former lookback,
nested/adjacent/duplicate views and gaps, unknown/overflow sizes, and 32,768 queries
against an independent exhaustive u128 interval oracle after 2,048 insertions.
The complete Windows engine/test type-check passes. Native alias/copy stress,
target timing and game image parity remain open; this is not an FPS measurement.

The same batch adds ordinary-release `close_failures` and `empty_recoveries`
counters to automatic CSVs. Empty recovery erased a complete command list; it
must disqualify an equivalent-rendering speedup even when per-draw drops are zero.
The counters do not pretend to know how many GPU invocations were erased.
