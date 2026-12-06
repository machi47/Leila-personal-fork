# What the supplied screenshots already tell us

These observations prioritize source work without requiring the user to change
their Series X / 4K quality target. They do not establish an achieved speedup.
The screenshot build label is `C8DA8A65`; its executable hash has not yet been
matched to this fork. Counter definitions below come from the audited source.
Automatic diagnostics now needs to make that identity match routine.

## Recorded observations

| Counter | Intro screenshot A | Intro screenshot B |
|---|---:|---:|
| FPS | 9.8 | 14.2 |
| Frame interval | 102.3 ms | 70.2 ms |
| Longest displayed interval | 173 ms | 115 ms |
| GPU BUSY | 91.6 ms | 65.8 ms |
| WAITS FOR GPU | 38.9 ms | 35.5 ms |
| Draws | 1,493 | 3,640 |
| Local DXGI usage / budget | 16.2 / 17.9 GB | 16.3 / 17.8 GB |
| Non-local DXGI usage | 5.6 GB | 6.1 GB |
| Process private commit | 31.9 GB | 33.0 GB |
| Game / system CPU | 42% / 61% | 39% / 58% |
| Pipeline work outstanding | 6 | 8 |

Both show Series X, 3840x2160 output, Software RT and an FSR frame-generation
target of 2x. They show different moments, so this is not a controlled A/B pair.

## Source-backed priorities

1. **GPU dependency handling, readback and retirement.** `Host::submit()` and
   `send_late()` contain the flight waits, `relay_wait()` and `settle()` paths
   identified by the dominant FLW/AFT bands. Follow actual consumers: preserve
   GPU-owned versions across GPU consumers, avoid a detect-then-fetch round trip
   when a correct direct path exists, narrow dependency ranges, and retire by
   last-use fences. Do not delete a required wait or merely relocate it and count
   that as saved frame time. Continue MEM-01/MEM-02 and TEX-02/TEX-03.
2. **Faithful RT and expensive translated shader operations.** Software RT
   expands console `image_bvh32/64_intersect_ray` operations into shader-side
   node reads, representation conversion, box/triangle intersection and child
   sorting in `leila-shader/src/emit/intersect.rs`. This is a credible larger
   architectural target than the already implemented small integer reductions.
   Measure build and traversal separately, retain correct fallbacks, and finish
   native coverage before promoting the DXR path. Existing hardware flags can
   suppress the console builder or substitute misses; that is not equivalent
   rendering. Continue RT-01, SHADER-01/02 and MOD-02.
3. **Resource duplication, staging and full-resource updates.** Audit CPU title
   windows, texture shadows, render resources, upload/readback heaps and alias
   generations separately. The optional dirty-mip implementation saves CPU
   detiling only; full source reads and GPU uploads remain. Reusing GPU storage
   and restricting proven dirty copies is a more substantial next step than
   extending only the arithmetic in the detiler.
4. **Critical CPU preparation and residual shader misses.** Aggregate CPU usage
   does not rule out a hot thread. The screenshots do not show time per draw or
   time blocked by compilation. Measure preparation, ownership/locks, PSO wait
   duration and cache misses before distributing work. Preserve ordering and
   complete-key deduplication. Continue PSO-01/02 and HLE-01 where measured.
5. **Confirm render dimensions and work completeness.** Output size alone does
   not establish the dimensions of individual passes. A wrongly oversized
   intermediate is a plausible source bug to test, not a finding established
   by these images. Preserve rendering, correct lighting and real-frame counts.

The older PERFORMANCE-AUDIT ranking explicitly considered RT disabled. It must
not demote traversal/shader work in the user's Software-RT workload.

## Counter meanings that affect the diagnosis

`GPU BUSY` is frame duration minus an observed-empty host-queue interval. It is
an estimate of outstanding queue work, not shader execution time or arithmetic
unit occupancy. `WAITS FOR GPU` accumulates instrumented CPU waits; it overlaps
the frame/queue interval. Never add these numbers to estimate total frame cost.
The frame CSV also contains existing asynchronous timestamp-based card-meter
list/sync/check totals; those are a different measurement with delayed results.

The lower colored band is allocation accounting: **RT means render targets**,
WIN means title memory windows, and DRV means usage not covered by the allocation
ledger. It is not a ray-tracing timing breakdown. The separate Software RT label
is the evidence for examining traversal. FLW/AFT above that band are host stage
timings, but their smoothed visual widths do not give exact per-stage milliseconds.

The shared-memory figure is DXGI non-local allocation usage, which can include
deliberate staging/readback allocations. It does not prove 6 GB of textures was
evicted, or that 6 GB crosses PCIe every frame. Red VRAM text begins above 85% of
the displayed budget; it is not an eviction event. GAME RAM is private committed
bytes, not resident working-set size.

`SHADERS N COMPILING` includes queued and active pipeline jobs. `DRAWS` excludes
the separately counted compute dispatches. `TARGET 2X` is requested frame
generation, not measured display cadence. The title-upscales label does not
establish actual internal resolution or a particular FSR quality setting.

## Milliseconds first

From a 70.2 ms baseline, removing 10 ms of critical-path work would yield about
16.6 FPS; removing 30 ms would yield about 24.9 FPS. An additional 30 FPS from
14.2 to 44.2 would require about 47.6 ms saved. Reaching 60 real FPS requires
about 53.5 ms saved, roughly 76% of that frame interval. These are arithmetic
scenarios, not projected results from the current patches. Overlapping savings
cannot be added twice.

## Source map

- `engine/base-d/crates/leila-gpu/src/host/panel.rs`: overlay labels, smoothing,
  queue-derived busy time, memory categories, CPU normalization and output labels.
- `engine/base-d/crates/leila-gpu/src/host.rs`: queue observation, instrumented
  waits, flight handling, readback and DXGI queries.
- `engine/base-d/crates/leila-gpu/src/cardmeter.rs`: delayed timestamp results,
  list categories and optional detailed pipeline measurement.
- `engine/base-d/crates/leila-shader/src/emit/intersect.rs`: software intersection
  expansion; `leila-gpu/src/hwrt.rs`: current hardware-path selection/coverage.

Use resolved source after applying the complete manifest for implementation;
the base paths above are navigational references, not an instruction to omit
the patch series. Exact run identity and bounded automatic evidence are the
purpose of the diagnostics work documented in AUTOMATIC-DIAGNOSTICS.md.
