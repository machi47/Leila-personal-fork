# Implementation round 3: remove repeated rendering and preparation work

This round implements work elimination in shader lowering, texture preparation,
shadow refreshes and compiler identity handling. It preserves the Series X,
3840×2160 output, FSR Quality and Software RT workload. It adds no title-specific
asset downgrade, replacement gameplay logic or assumed FPS gain. The code acts
on eligible resources and emitted shader operations already handled by Leila.

The target remains a Ryzen 7 7800X3D, RX 7900 XT 20 GB and 64 GB RAM. These changes
are source improvements; their presence in GitHub does not update an installed
executable or demonstrate 60 rendered / 120 displayed FPS.

## Source and release checkpoint

The round is prepared as the **63-patch candidate recipe**: the original 20
baseline patches plus 43 candidate patches. Build the complete ordered recipe
from [performance-provenance.json](../performance-provenance.json), on branch
`performance/7900xt-4k`. The current manifest supplies the final resolved commit,
tree and patch hashes; this report does not invent a final integration SHA.
The phase-four source reports named below are included in the resolved engine's
`docs/` directory.

The preceding **50-patch** fork checkpoint
[`f52be2923a4c191474ccfda69c392f976e6d4c00`](https://github.com/machi47/Leila-personal-fork/commit/f52be2923a4c191474ccfda69c392f976e6d4c00)
completed its native Windows release workflow successfully:
[run 47702772386](https://github.com/machi47/Leila-personal-fork/actions/runs/47702772386),
[artifact 16011706001](https://github.com/machi47/Leila-personal-fork/actions/runs/47702772386/artifacts/16011706001).
That result supersedes the old pending-build description for the 50-patch
follow-up. It does **not** validate the new phase-four shader, texture or transfer
changes. Exact 63-patch reconstruction and integrated Windows MSVC-target
engine/GPU/HLE test compilation passed. Native release linking and execution
remain pending at this checkpoint. Read
[VALIDATION.md](../VALIDATION.md) for subsequently completed gates and exact
executable identity. Radeon output, cutscene transitions and target-game pacing
remain separate acceptance work for both versions.

## Implemented mechanisms and activation

| Mechanism | Work removed | Activation and limit |
| --- | --- | --- |
| Shared Software RT node-bound reads | Three identical raw-buffer reads are emitted once before wide/packed-half format divergence. Mixed-format waves can share these instructions instead of issuing each branch's duplicate loads. | Enabled by default; `LEILA_BVH_SHARED_BOUNDS=0` restores the earlier lowering. The arithmetic, second-half loads, address/page guards and sorting remain. This does not complete N01 coordinate live-range shortening. |
| Exact word multiply/add and normalized shift selection | `v_mad_u64_u32` obtains the exact 32×32 high/low product through `UMul`, adds explicit carries and preserves the 65th bit. Normalized 11/12-bit formats use one bounded leading-bit scan instead of seven threshold comparisons/selections/additions. | Enabled by default, with `LEILA_WIDE_MAD_U32=0` and `LEILA_EXACT_NORM_SCAN=0` restoring the prior paths. No native-half or wave-width promotion. All three shader switches participate in cache identity. |
| Retained shader source facts | Pending pipeline identity reuses the full immutable source digest. Masked variants share source bytes and once-initialized exact classification instead of copying and rescanning them. | Ordinary source path; stage, masks, graphics fields, float bit patterns and settings remain independent key components. This is source ownership and identity reuse, not name-based equivalence or a new eviction policy. |
| Narrower compiler membership locks | Per-key construction initializes outside the shader registry mutex. At saturated weak/single-flight caches, a rotating sweep checks at most 32 entries per miss instead of every entry. | Ordinary source path. Equal live keys still share; exhausted admission bypasses sharing and executes the requested work. No live compilation is discarded. |
| Sparse shadow refresh and dependency ranges | Ordered read intervals survive pending, front, ahead and batch preparation instead of expanding every shadow's reads to one large envelope. Unread gap bytes do not create refresh work or gap-only dependencies. | Ordinary source path. Each owner keeps up to 64 intervals; request overflow restores the complete envelope. Proven-ahead coverage instead forgets old proofs on overflow and never certifies an unread hole. Required writes and fences remain. |
| Immutable texture geometry and row bands | Validated layout/source geometry is constructed once per owned staging layout. Eligible changes select bounded rows for CPU source copy/detile, immutable snapshot storage and GPU upload. Large single-mip textures can qualify. | Existing default-off Incremental texture updates bundle, now including `LEILA_TEXTURE_ROW_BANDS`. Whole-subresource/full refresh remains on first use, uncertain ownership or geometry, remap and unsupported formats. |
| Reused readback copy-plan storage | Card and relay settlement reuse validated coalescing scratch in their existing exclusive owners, avoiding repeated region-vector allocation. | Existing default-off `LEILA_READBACK_JOIN=1`. Same-owner adjacent copies can join; original landing pieces, source lifetimes, torn checks and completion waits remain unchanged. |

The main launcher and capture kit enable row refinement through the existing
texture control; there is no separate row-band checkbox. That bundle supplies
`LEILA_TEXTURE_DIRTY_MIPS`, `LEILA_TEXTURE_DIRTY_PARTS`,
`LEILA_TEXTURE_SOURCE_SPANS`, `LEILA_TEXTURE_LOCAL_MAPPING`,
`LEILA_TEXTURE_SELECTIVE_UPLOADS` and `LEILA_TEXTURE_ROW_BANDS`, plus
`LEILA_RANGE_LOCK=1` and `LEILA_PRELUDE_UPLOADS=1`. All six texture feature flags
are explicitly zero when the bundle is off. Readback joining and asynchronous
FSR remain independent default-off controls.

## Texture coverage and ownership

`RefreshGeometry` is owned by the exact immutable `Staging` layout, first level,
output order and resource serial, with a maximum of 16,384 subresources. Its
cached layout facts do not retain a mapping-validity proof. Write generations,
local mapping history, initialization and ownership remain authoritative.

Linear layouts select complete element/block rows. Regular non-XOR tiled layouts
select complete macro-tile rows, conservatively covering every address required
by the detiler. Configured XOR and packed tails retain whole-subresource coverage.
Multiple disjoint changes in a mip become one bounding row band, limiting plan
fragmentation. The source-copy policy still falls back to full copying above
75% coverage or 32 source runs; a mapping race recopies the complete source
before full detile. Unchanged output rows and padding remain intact.

The upload ledger accumulates pending row changes without consuming a failed
snapshot claim. Full writes dominate partial bands. Successful claims freeze
the selected contents under the ledger lock into command-list-owned storage
retained through completion. GPU copies preserve actual row pitch, 512-byte
offset alignment, checked last-row bytes and the corresponding destination Y.
Only compatible single-sample 2D footprints with full block edges qualify.
Depth/stencil, volumes, partial BC edges and ambiguous footprint/ownership cases
retain whole subresources. GPU-detile and on-demand paths remain unchanged.

This reduces the amount reread from write-combined staging for eligible frozen
snapshots; it does **not** implement N10's direct detile into frozen storage or
eliminate the remaining staging read. For the 2048×2048 RGBA 64 KiB tiled sparse
case, the initialized copy plan selects 1 MiB instead of 16 MiB for both frozen
storage and GPU source bytes. That is a computed byte reduction, not a GPU-time
measurement.

## Executed evidence and costs

All timings below are isolated CPU work on the Linux development host. They
exclude Windows write-watch, D3D12 execution, driver scheduling and the user's
7800X3D/7900 XT. Shader IR counts come from the real decoder/lowering/optimizer;
they are not Radeon machine instructions. Do not combine these isolated ratios
into a frame-rate estimate.

### Shader representation

| Decoded console kernel | Live IR before → after | DXIL bytes before → after |
| --- | ---: | ---: |
| BVH32 node test, shared bounds only | 715 → 697 | 7,600 → 7,496 |
| BVH64 node test, shared bounds only | 719 → 701 | 7,620 → 7,512 |
| 11-bit normalized packed-buffer load | 94 → 76 | 2,980 → 2,896 |
| Wide MAD, independent addend, low result | 42 → 35 | 2,544 → 2,612 |
| Wide MAD, independent addend, high result | 43 → 41 | 2,548 → 2,636 |
| Wide MAD, independent addend, carry result | 51 → 45 | 2,600 → 2,656 |

The BVH kernels reduce static raw-buffer load calls from 25 to 22. Wide MAD can
produce a larger serialized container because the intrinsic adds a declaration;
that does not establish better or worse driver execution. Emitted-IR oracles
checked 213,122 wide-MAD and 224,898 normalized-shift cases before and after
optimization. The shader suite passed **361 tests**, with **6 ignored** and the
unchanged full-u32-domain legacy-multiply test explicitly filtered out.

### Sparse and dense texture preparation

The benchmark initializes a 2048×2048 RGBA texture, alternates old/new run order,
uses seven samples of twelve refreshes, and checks complete output checksums.
Sparse rows below change 4 KiB within the first mip. Dense rows change the whole
mip chain; they expose the overhead when row refinement saves no work.

| Shape | Source and detile work | Median CPU time before → after |
| --- | --- | ---: |
| Linear, sparse first mip | 16 MiB → 8 KiB | 3.011251 → 0.000610 ms |
| 4 KiB tiled, sparse first mip | 16 MiB → 256 KiB | 4.089807 → 0.027999 ms |
| 64 KiB tiled, sparse first mip | 16 MiB → 1 MiB | 3.917378 → 0.136090 ms |
| Linear, all dirty | Same complete source/output coverage | 4.696136 → 4.979081 ms |
| 4 KiB tiled, all dirty | Same complete source/output coverage | 5.758434 → 5.965660 ms |
| 64 KiB tiled, all dirty | Same complete source/output coverage | 6.000127 → 6.008618 ms |
| 4 KiB tiled, distant rows | Same whole first-mip coverage | 3.864235 → 4.126059 ms |

The large sparse ratios come from doing much less work on eligible changes.
Dense and distant changes can be slower, as retained in the results. This makes
actual resource eligibility and dirty patterns material to the game's benefit.
Reproduce with the resolved engine's `row_refresh_bench` example; keep every
shape and sample when comparing a subsequent change.

### CPU ownership, identity and planning

- **Repeated source identity:** 10,000 lookups of a 256 KiB owned container took
  417.613068 ms with repeated full hashing versus 8.162 microseconds reading the
  retained digest. Rehashed source bytes fall from 2,621,440,000 to zero; 320,000
  digest bytes are read instead. Initial hashing and all other PSO work are
  excluded.
- **Saturated cache membership:** 16,384 live keys and 10,000 unrelated misses
  took 244.614962 → 7.979462 ms. Weak-reference inspections fall from
  163,840,000 to at most 320,000. This measures admission overhead, not shader
  compilation.
- **Readback planning:** for 4,096 disjoint pieces, median planning/consumption
  took 20,301 → 13,490 ns. Across 512 warmed trials, allocations/reallocations
  fell from 5,632 to zero. A fully contiguous 4,096-piece case took
  6,730 → 6,780 ns, with 512 → zero allocations. This is not PCIe or GPU transfer
  time; an earlier two-pass approach was rejected for its contiguous-case cost.
- **Sparse refresh amplification:** two 4 KiB reads 256 MiB apart now request
  8,192 bytes rather than a 268,439,552-byte envelope. This is exact plan coverage,
  not a measured copied-byte or timing improvement: existing write-watch filters
  can already avoid some copies inside the old envelope.

## Validation boundaries and next acceptance

The formats suite passed **110 tests with 7 existing ignores**; the pipeline
suite passed **25 with 1 benchmark ignored**. Current exact-production portable
fixtures passed **27 texture/journal/upload/readback tests** and **10 sparse-range
tests**. The updated capture kit passed **864 synthetic analysis/quoting/syntax
checks**. The source-identity tests cover all 2,048 classifier-name combinations,
immutable byte ownership, shared variants and concurrent classification. These
results are scoped to the source fixtures and do not claim native execution.

Current native gates are explicit:

1. Compile and link the manifest's complete current candidate, then record its
   executable and provider hashes. The previous 50-patch release artifact is a
   valid older build, not a substitute for this candidate.
2. Execute native CPU fixtures for retained digests/classification/interning and
   sparse Batch/write-watch behavior, including a later read of an untouched
   same-page gap and a pending GPU write confined to an unread gap.
3. Execute `immutable_row_uploads_match_full_gpu_readback_for_rgba_and_bc7` with
   its ignored-test opt-in. It covers actual R32/BC7, mip/array rows, source
   overwrites before recording, empty updates and owner replacement. Both GPU
   readbacks must match saved per-version CPU texel/block bytes, so two erased
   recordings cannot pass by matching each other; undefined row padding is not
   compared. Engine WARP selection requires the diagnostics feature and
   `LEILA_D3D12_WARP=1`, separately from the shader harness's `LEILA_WARP=1`.
   Run native alias/remap/queued-version stress before expanding eligibility.
4. Validate DXIL and run the native shader replays for mixed wide/half bounds,
   all normalized 11-bit codes and low/high/carry MAD outputs. WARP preflight
   must prove an actual SM 6.6 device and validator; a missing device is not a
   passing GPU test. WARP does not replace Radeon output or timing acceptance.
5. Compare the same scene/save and unchanged quality with caches warmed per
   variant. Check complete output and the cutscene skip transition, then inspect
   driver instructions/registers, relevant CPU/GPU durations and real/displayed
   pacing separately. Keep dense regressions and failed/dropped work visible.

Detailed source reports: `docs/phase4-shader.md`, `docs/phase4-texture-rows.md`,
`docs/phase4-sparse-refresh.md`, `docs/phase4-readback-plan.md`,
`docs/phase4-shader-source.md`, and `docs/phase4-compiler-membership.md` in the
resolved engine. Current evidence and subsequent acceptance are indexed by
[VALIDATION.md](../VALIDATION.md).

The [109-item historical crosswalk](SPACE-CHECKLIST-CROSSWALK.md),
[original formal matrix](IMPLEMENTATION-ROUND-2.md) and
[32-item next-work queue](NEXT-OPTIMIZATIONS.md) remain intact. N09 and N16 now
have implemented mechanisms pending native acceptance; N14 and N25 have the
specific implemented subsets recorded there. N01 live-range shortening, N10
direct frozen detile, broader sampled-view ownership, GPU detile, general
readback deferral and faithful complete hardware traversal remain open.
