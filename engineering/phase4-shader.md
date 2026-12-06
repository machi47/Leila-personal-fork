# Phase 4: remove duplicated BVH loads and expanded integer shader work

This round changes emitted GPU work for the existing Software RT/rendering
path. It adds no profiling counters, changes no title assets, and does not
reduce rays, geometry, precision, effects, or output resolution. The expected
benefit depends on which operations occur in the actual shaders; no game FPS,
Radeon ISA, register allocation, or GPU-duration improvement is claimed here.

## Shared bounds reads before node-format divergence

`Lower::bvh_boxes` previously emitted the same three 16-byte raw-buffer reads
inside each of the wide and packed-half branches. Both branches consume the
same node bytes at offsets 16..63. Those reads now dominate the format branch;
the wide path retains its additional second-half reads, and the half path
retains the same half conversions. The existing page-crossing lookup, missing
page mask, per-view bounds checks, arithmetic order, child IDs and sorting are
unchanged. In a wave with both formats, the shared read instructions no longer
have to issue separately for each branch's active lanes.

`LEILA_BVH_SHARED_BOUNDS=0` restores the earlier lowering. This is narrower than
rewriting the entire intersection algorithm, and it does not claim the separate
proposal to shorten all 24 coordinate live ranges is complete. Duplicating the
intersection arithmetic into each format branch was deliberately avoided because
mixed-format waves could execute both copies.

## Exact 32-bit-word multiply/add

`v_mad_u64_u32` now uses DXIL `UMul` to obtain both words of the exact 32×32
product, then performs low/high 32-bit additions with explicit carries. The
65th overflow bit remains observable through the original destination mask.
A shared `src64_pair` decoder preserves scalar/vector pairs, inline signed
integer extension, inline floating bit patterns, literal rules and rejection of
unsupported modifiers. The prior generic i64 multiply/add remains available
with `LEILA_WIDE_MAD_U32=0`.

The new path does not request the Int64Ops feature merely to represent this
word operation. Where only one result word is live, ordinary dead-code removal
can discard the other parts. A tiny shader may have a larger serialized DXIL
container because the native intrinsic has a declaration, even while its live
instruction count falls.

## Constant-cost normalized-format shift selection

`exact_norm` for 11/12-bit normalized formats counted seven powers-of-two
thresholds using seven comparisons, seven selections and seven additions.
The replacement scans `quotient | (1 << 24)` and subtracts its leading-bit
position from eight. The forced bit bounds the scan result to 0..7, so the
result is exactly one below 2^25 and k−23 for a highest set bit k in 25..31.
The original quotient, remainder, rounding/tie logic, sign and endpoints are
untouched. `LEILA_EXACT_NORM_SCAN=0` restores the threshold chain.

The [Microsoft DXIL specification](https://github.com/microsoft/DirectXShaderCompiler/blob/main/docs/DXIL.rst)
specifies `FirstbitHi` as counting from the most-significant end and `UMul` as
returning the exact high/low product. The bit-scan argument here is always
nonzero. This uses the existing shader model; native FP16 or a new wave width is
not required.

## Executed portable evidence

| Complete decoded-console kernel | Before / after live IR | Before / after DXIL bytes |
| --- | ---: | ---: |
| BVH32 node test, shared bounds only | 715 / 697 | 7,600 / 7,496 |
| BVH64 node test, shared bounds only | 719 / 701 | 7,620 / 7,512 |
| 11-bit normalized packed-buffer load | 94 / 76 | 2,980 / 2,896 |
| Wide MAD, independent addend, low result | 42 / 35 | 2,544 / 2,612 |
| Wide MAD, independent addend, high result | 43 / 41 | 2,548 / 2,636 |
| Wide MAD, independent addend, carry result | 51 / 45 | 2,600 / 2,656 |

The BVH kernels have three fewer static raw-buffer load calls (25→22).
Counts are produced after the real console decoder, resource analysis, lowering
and optimizer. They are not driver instructions or estimates of frame time.

- 213,122 emitted-IR wide-MAD cases compare all three output words to an
  independent u128 product/add reference, before and after optimization.
- 224,898 emitted-IR shift cases cover exponent boundaries, every possible
  11/12-bit input code, both quotient representations and seeded random words,
  before and after optimization.
- Decoder-to-IR MAD checks cover low/high/carry outputs and overlapping versus
  independent vector addends with all combinations of eight boundary patterns.
- The portable shader suite passes: **361 passed, 0 failed, 6 ignored,
  1 filtered out**. The filtered test is the unchanged full-u32-domain
  `oracle64::legacy_mul_forms_are_exact`, not a new failure.

Command:

```sh
cargo test --locked -p leila-shader --lib -- --skip oracle64::legacy_mul_forms_are_exact
```

## Native acceptance still required

The compiler gates require DXIL validation when run on Windows. New native
fixtures compare old/new shared-bound paths against mixed wide/half reference
scenes and every 11-bit normalized input code; the existing wide-MAD native
fixture checks the new default implementation's low, high and carry outputs.
These hardware/WARP fixtures are supplied but were not executed in this Linux
session. The CPU/compiler filters are `emit::lower::integer_paths::tests`,
`emit::lower::tests::phase_four_`, and
`console_bvh32_and_bvh64_kernels_keep_fallback_and_drop_address_int64`.
A broad `phase_four` filter on Windows also selects GPU fixtures.

For a separate Windows WARP acceptance job, set `LEILA_WARP=1` and `LEILA_DXIL`
to the provisioned x64 `dxil.dll`, then select each of the following with
`cargo test --locked -p leila-shader --lib <selector> -- --exact --nocapture --test-threads=1`:

- `emit::host::adapter_tests::phase_four_warp_sm66_and_dxil_validator_are_available`
- `emit::intersect_tests::phase_four_shared_bounds_keep_mixed_node_intersections_exact`
- `emit::valu_tests::phase_four_normalized_11_bit_loads_keep_every_exact_code`
- `emit::valu_tests::v_mad_u64_u32_matches_its_definition`

The preflight fails explicitly when the software adapter, SM 6.6, or validator
is unavailable. Every listed arithmetic replay asserts that a device actually
ran it. Forced-WARP replay runs once with the correct backend label. These
fixtures need the system D3D12/DXGI runtime and a WARP adapter supporting feature
level 12.0 and shader model 6.6; SDK/DXC installation alone does not establish
that runtime capability. The existing host does not provision an Agility SDK or
an app-local WARP build. A `windows-2022` runner can attempt the preflight, but
its compiler/validator availability must not be reported as successful native
shader execution. The fixtures emit their own DXIL and do not call DXC.

The manual GPU shader-cache key list must contain all three new switches in
addition to the build-discovered shader fingerprint. Warm the chosen variants
separately. Measure the resulting Radeon shaders and matched game route before
calling a smaller IR representation a faster frame.
