# Reuse validated readback plans in their existing owners

The opt-in adjacent-readback join path previously allocated a fresh output vector
for every card-back and relay fetch. It now uses scratch owned by `CardWork` or
`RelayFetch`, the same objects that already serialize the corresponding command
allocator, buffer and checked completion. No shared global cache or new lock is
introduced. The first fill may allocate; a warmed plan at the same scale reuses
its capacity.

The production planner validates the whole batch before exposing a copy command.
It merges only consecutive contiguous source/destination regions from the same
retained owner. Original source-reference indices, CPU landing order, captured
payloads, torn checks, queue submission, and completion waits are unchanged.
The plan's RAII destructor clears indices on normal or early exit; capacity over
16,384 regions (640 KiB for the current 40-byte Region) is released rather than
retained after an outlier. Invalid input selects the original individual-copy
path before any joined command is recorded. This is scoped to the existing
`LEILA_READBACK_JOIN=1` experiment; it does not enable that experiment by default.

## Validation

Seven exact production-planner tests pass, including randomized byte comparison,
owner changes, overlapping destinations, source/destination overflow, failure
at the final input, early drop, capacity reuse, and outlier release. The other
texture/journal fixture tests are unchanged.

`tests/fixtures/readback-plan-bench.rs` compares the previous fresh-vector
implementation with the production reusable planner, including consuming every
planned copy. It alternates old/new ordering for 512 timed trials per shape after
warmup. On this Linux editing host, all warmed new shapes allocated **zero**
times, versus **512–5,632** old allocations/reallocations per 512 trials. The
4,096-disjoint-piece shape reduced median CPU planning/consumption time by about
one third; heavily contiguous shapes were approximately unchanged. Exact sample
results are in `docs/evidence/phase4-transfers/readback-plan-bench.txt`.

An earlier two-pass streaming prototype was rejected because it regressed
contiguous batches. The committed implementation retains a single validation/
coalescing pass. These microseconds are CPU planner measurements, not PCIe/GPU
transfer timings or game FPS. Windows engine integration still needs compiling
and actual readback/driver execution; no gameplay result is implied.

```powershell
rustc --edition=2024 --test tests/fixtures/texture-incremental.rs -o texture-incremental-tests.exe
./texture-incremental-tests.exe readback_copies
rustc --edition=2024 -O tests/fixtures/readback-plan-bench.rs -o readback-plan-bench.exe
./readback-plan-bench.exe
```
