# Texture work reduction: immutable geometry and row bands

This implements N09 and the CPU/source-copy/eligible-upload portions of N14. It removes repeated
layout work and the whole-mip amplification of sparse source writes. It does not
claim a Radeon frame-rate result, nor change resolution, filtering, mip quality,
or rendered work.

## Actual runtime changes

`Staging` now owns a bounded `RefreshGeometry` for its immutable layout, first
level, output order and resource serial. Dirty selection and source-span merging
reuse its validated spans rather than recomputing them from every mip/slice.
There is no global address-keyed cache and no mapping-validity state in geometry.
The existing write-generation, initialization, remap and ownership checks remain
authoritative. At most 16,384 subresources are cached; refusal uses the old path.

`LEILA_TEXTURE_ROW_BANDS=1`, with the existing dirty-mip parent switch, refines
eligible CPU refreshes to one bounding row band per dirty subresource. Linear
textures select complete element/block rows. Regular non-XOR tiled textures
select complete macro-tile rows, preserving every address that the detiler may
read. Packed tails and configured XOR layouts retain whole-subresource coverage.
Arrays, first-level rebasing, and BC block rows use the existing layout geometry.
Single-mip textures can now benefit; the old incremental gate required two mips.
The switch is opt-in and does not widen sampled/alias/GPU-detile eligibility.

With `LEILA_TEXTURE_SOURCE_SPANS=1`, source copying uses the corresponding row
bands. The existing >75% coverage and >32-run fallback still copies the whole
source. A mapping race recopies the entire source before full detile. Disjoint
write bands within one mip deliberately form a bounding band, so worst-case
fragmentation does not produce one copy per row. Padding-only changes do no
pixel work. CPU detile modifies selected output rows and preserves all other
pixels and destination padding.

The second source checkpoint carries row coverage through the initialized
upload ledger into command-list-owned snapshots and reduced-height GPU copies.
Changes accumulate until a successful immutable claim. Overlapping/disjoint
bands form a bounding band; a whole-subresource write dominates earlier or later
partial bands. First use, failed refresh, a changed resource serial, unknown
coverage and out-of-order submission retain full initialization. Failed snapshot
allocation does not consume pending changes. Snapshot data is frozen under the
existing ledger lock and held through the existing command-list lifetime.

Eligible uploads pack only the chosen rows at 512-byte-aligned offsets, preserve
row pitch, and use a smaller source footprint with the matching destination Y.
The last row's actual allocated byte count remains checked. The runtime verifies
actual footprint dimensions against the console layout, compatible element/block
format, single-sample 2D storage and full block edges. Depth/stencil, volumes,
partial BC edges, uncertain/mismatched planes and ineligible ownership keep whole
subresources. GPU-detile, on-demand, uncertain mapping, and initial refreshes
remain full paths. The existing selective-upload opt-in and row-band opt-in must
both be active for the new GPU copy path; ordinary uploads remain unchanged.

For the 2048×2048 RGBA, 64 KiB tiled sparse-write case, the copy plan reduces both
frozen snapshot and GPU source bytes from 16 MiB to 1 MiB after initialization.
This also reduces the CPU read of write-combined staging required to create that
snapshot. It is a byte-count reduction, not a measured GPU transfer time.

## Verification and reproducible benchmark

Run `cargo test --locked -p leila-formats --lib`. The checkpoint passed 110 tests,
with seven existing ignored tests. Added differential coverage compares complete
outputs, including padding, over repeated randomized, boundary, exact, 4 KiB and
64 KiB writes; arrays and rebased views; packed tails; configured XOR on both
console pipe layouts; invalid geometry; and whole-image/dense writes. Poisoned
scratch outside selected source spans detects missing byte coverage.

Run `cargo run --locked --release -p leila-formats --example row_refresh_bench`.
It compares the prior whole-mip selection/source-copy/detile with row-band
planning/copy/detile for a fully initialized 2048×2048 RGBA texture. It alternates
run order, uses seven samples of twelve refreshes, checks complete-output
checksums and reports source/detile bytes plus all timing samples. Dense and
distant-row cases are retained, even when they are slower. This is a Linux CPU
microbenchmark; Windows write-watch, write-combined staging, GPU copies, title
execution and the user's hardware are excluded.

The 4 KiB sparse-write case reduces a 16,777,216-byte first-mip conversion/copy
to 8,192 bytes for linear layout, 262,144 bytes for 4 KiB tiled layout, or
1,048,576 bytes for 64 KiB tiled layout. Whole-image and distant-row cases retain
the same bytes as before. Savings depend on how often the actual title changes
small regions of eligible CPU-staged textures; they do not predict an FPS gain.

Native Windows type checking, title remap/alias stress and GPU readback acceptance
remain separate integration gates. This source checkpoint does not establish
that the new opt-in path has passed those gates.

## Immutable upload checks

`rustc --edition=2024 --test tests/fixtures/texture-incremental.rs` runs the exact
production helpers. This checkpoint passes 23 tests, including new row-band
accumulation/full-write dominance, immutable earlier selections, initialization
and failed-claim behavior, 512-byte packing, last-row truncation, rejected invalid
geometry, and replay of ten frozen versions after mutable staging is overwritten.
The complete destination bytes match their full-upload references at each turn.

The native fixture `immutable_row_uploads_match_full_gpu_readback_for_rgba_and_bc7`
adds real D3D12 readback parity for R32 and aligned BC7 rows, array/mip subresources,
empty updates, source overwrites before recording and changed resource ownership.
It uses the same footprint-construction helper as runtime. It is deliberately
ignored by default and **has not been run on a Windows D3D12 device here**:

```powershell
cargo test -p leila-gpu --features diagnostics immutable_row_uploads_match_full_gpu_readback_for_rgba_and_bc7 -- --ignored --test-threads=1 --nocapture
```

D3D12 copy contracts followed here:
[CopyTextureRegion](https://learn.microsoft.com/en-us/windows/win32/api/d3d12/nf-d3d12-id3d12graphicscommandlist-copytextureregion),
[placed footprints](https://learn.microsoft.com/en-us/windows/win32/api/d3d12/ns-d3d12-d3d12_placed_subresource_footprint),
and [upload/readback layout](https://learn.microsoft.com/en-us/windows/win32/direct3d12/upload-and-readback-of-texture-data).
The implementation does not relax pitch/alignment constraints based on optional
newer device features.
