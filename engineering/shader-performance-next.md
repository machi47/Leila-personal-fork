# Native integer shader patch and next implementation tasks

> Integration update, December 6: the full Windows-target engine type-check passed. Windows-specific shader tests also type-check. Target GPU execution and title validation remain open. See [current validation](../VALIDATION.md) for the integrated results.

Target: Ryzen 7 7800X3D, Radeon RX 7900 XT 20 GB, 64 GB RAM; 3840x2160
output. The 60 rendered FPS target requires the limiting frame path to finish
in 16.67 ms. The changes here remove specific shader translation expansions;
they do not establish a title frame rate. No game files were modified.

This work extends `shader-performance-audit.md`. The comparison baseline for
the two additions below is the restored commit
`89e5b4b037f255ac3e7ea5215cec8ef66eef7627`, which already contains the prior
known-bit optimizer and native high-word multiply changes.

## Implemented: native signed and unsigned bitfield extraction

`crates/leila-shader/src/emit/lower.rs::Lower::bfe` emits DXIL IBFE/UBFE
(`dx.op.tertiary.i32`, opcodes 51/52) instead of a multi-operation expansion.
The argument order is width, offset, value. DXIL masks width and offset to
five bits. Vector console instructions have that width contract already;
scalar console instructions carry a seven-bit width. Scalar width >= 32
therefore retains the logical/arithmetic right shift by offset & 31 instead
of being accidentally reduced modulo 32. Zero width returns zero. Known
constant widths avoid an unnecessary intrinsic or full-word select.

The former lowering remains in `Lower::bfe_expanded`, selected with
`LEILA_NATIVE_BITFIELD_EXTRACT=0`; the new path is the default. Scalar/vector
instruction dispatch preserves the constant width before calling `bfe`, so
constant fast paths work before the later optimizer runs.

| Actual console-ISA test kernel | Original IR instructions | New IR instructions | Original DXIL bytes | New DXIL bytes |
|---|---:|---:|---:|---:|
| s_bfe_u32 | 41 | 38 | 2548 | 2608 |
| s_bfe_i32 | 48 | 38 | 2584 | 2608 |
| v_bfe_u32 | 38 | 34 | 2524 | 2576 |
| v_bfe_i32 | 44 | 34 | 2552 | 2576 |

These are complete synthetic kernel counts after the real decoder, resource
analysis, lowering and optimization. The intrinsic declaration has a fixed
serialized cost, so this change can increase the size of a one-operation DXIL
module while reducing IR instructions. The AMD driver may already recognize
the original shift/mask idiom. GPU instruction count and time remain unmeasured.

The contracts are described in the [Microsoft DXIL specification](https://github.com/microsoft/DirectXShaderCompiler/blob/main/docs/DXIL.rst)
and the [AMD RDNA 2 ISA reference](https://docs.amd.com/v/u/en-US/rdna2-shader-instruction-set-architecture).
Scalar and vector field widths must be checked separately; they differ.

## Implemented: remove unnecessary packed signed-i16 extensions

`Lower::packed16` formerly sign-extended both halves of every input to signed
packed arithmetic. For `v_pk_add_i16`, `v_pk_sub_i16` and `v_pk_mad_i16`, only
the low 16 result bits are observable. Addition, subtraction and multiplication
modulo 2^16 give identical bits whether the input was sign-extended or
zero-extended. The new path keeps the existing half selectors, result masks
and packing, and removes those unnecessary sign extensions.

Signed min/max and arithmetic right shift keep the original sign handling.
No floating-point arithmetic changes. `LEILA_PACKED_INTEGER_WRAP=0` restores
the old path; the new path is the default.

| Actual console-ISA test kernel | Original IR instructions | New IR instructions | Original DXIL bytes | New DXIL bytes |
|---|---:|---:|---:|---:|
| v_pk_mad_i16 | 55 | 46 | 2628 | 2572 |
| v_pk_add_i16 | 47 | 41 | 2588 | 2548 |
| v_pk_sub_i16 | 47 | 41 | 2588 | 2548 |
| v_pk_ashrrev_i16, unchanged control | 53 | 53 | 2620 | 2620 |
| v_pk_max_i16, unchanged control | 49 | 49 | 2600 | 2600 |
| v_pk_min_i16, unchanged control | 49 | 49 | 2600 | 2600 |

The existing shader-source digest and automatically discovered `LEILA_*`
switches put both source changes and A/B choices into the translation cache
identity. Warm each variant separately before timing; do not compare one cold
compilation run with another variant's warm run.

## Validation completed here

The CPU differential tests decode real instruction words and evaluate their
lowered IR. They compare both original and new paths with independently
written integer references:

- BFE: all 128 scalar width encodings, 64 offsets, seven source patterns, and
  4,096 seeded random cases for each of four signed/unsigned scalar/vector
  kernels. The reference copies bits individually; the test IR evaluator uses
  Microsoft's shift-pair DXIL pseudocode. Dirty reserved scalar bits and
  full-width vector operands are included.
- Constant BFE: widths 0, 1, 16, 31, 32, 33 and 127 on all four instruction
  variants, boundary values, and checks for when an intrinsic must be absent.
- Packed integers: all 64 combinations of low/high input selectors for six
  opcodes, boundary triples and seeded random cases. Each changed opcode also
  runs all 65,536 half encodings with complementary upper halves and varied
  other inputs in the canonical selector configuration. Signed i64 arithmetic
  supplies the reference result before truncation to 16 bits.

The portable library suite completed with **350 passed, 0 failed, 6 ignored,
1 filtered out** in 4.74 seconds. The only filtered test was the unchanged
`oracle64::legacy_mul_forms_are_exact`, whose source performs several complete
u32-domain floating-point sweeps. An earlier unfiltered run was stopped while
that test was still running; it is not reported as a full-suite pass. The six
ignored tests retain their pre-existing ignore status.

The exact command and output are represented by
`shader-native-integer-validation.txt`:

```sh
cargo test --locked -p leila-shader --lib --jobs 2 -- --skip oracle64::legacy_mul_forms_are_exact --nocapture
```

The new Windows tests and DXIL validator paths have not been executed on a
Windows GPU here. They are required before claiming the changed representation
works on the target driver, and separate timing is required before claiming
it is faster.

## Ordered next work

### 1. Run the Windows semantic gates and compare the driver output

From the engine root on Windows, with the supported Rust toolchain and the
DXIL validator available, run:

```powershell
cargo test --locked -p leila-shader --lib emit::lower::tests -- --nocapture --test-threads=1
cargo test --locked -p leila-shader --lib native_bitfield_intrinsics_match_boundary_cases -- --nocapture --test-threads=1
cargo test --locked -p leila-shader --lib packed_integer_wrapping_matches_signed_reference -- --nocapture --test-threads=1
cargo test --locked -p leila-shader --lib mul_hi_intrinsics_match_integer_products -- --nocapture --test-threads=1
```

The BFE and packed tests use the existing hardware/WARP dispatch harness and
print completed backends. A WARP-only pass does not establish Radeon driver
correctness. Require hardware completion on the RX 7900 XT; a zero-test run
on Linux is not a GPU pass. The lower tests require DXIL validation on Windows.

Compare the before/after DXIL in Radeon GPU Analyzer using the same GPU target,
pipeline configuration and driver. Record emitted instructions, VGPR/SGPR
allocation, scratch spills, LDS, wave size and the actual GPU time in the title.
No new wave-size or precision flags are part of these integer changes.

### 2. Identify and retain the expensive shader inputs

The source already provides the necessary capture entry points:

| Entry point | Existing output | Work to retain |
|---|---|---|
| `leila-gpu/src/cardmeter.rs::begin_named`, `end_pipeline`, `pipelines` | Per-pipeline timestamp spans | Rank actual critical-path GPU time and binding frequency by shader/pipeline hash. |
| `cardmeter.rs::pixels` | Pixel invocation/primitive statistics | Distinguish high per-invocation cost from overdraw or excessive invocation count. |
| `leila-gpu/src/pipeline.rs::Shader::translated` | `<hash>.<stage>.cdxil` and `.dxil` | Preserve original console container and emitted shader together. |
| `leila-shader/src/emit/bitcode/census.rs::note` | Emitted operation census | Relate expansions to the hot shaders rather than all shaders equally. |

For one diagnostic run, set these variables in the same PowerShell session
from which the verified release launcher is started:

```powershell
$env:LEILA_SHADER_SAVE = Join-Path $PWD 'shader-captures'
$env:LEILA_SHADER_CENSUS = '1'
$env:LEILA_CARD_METER = '1'
$env:LEILA_CARD_METER_PIPELINES = '1'
$env:LEILA_CARD_METER_PIXELS = '1'
```

Keep the top expensive hashes, their resource layouts, dispatch dimensions,
constant values, camera/save state, and the A/B executable identity. GPU queue
spans overlap; do not add every reported span and call the sum recoverable
frame time. Diagnostic counters can also perturb timing. Final comparisons
need the same instrumentation in both variants and an uninstrumented check.

The new integer paths can be toggled independently with
`LEILA_NATIVE_BITFIELD_EXTRACT` and `LEILA_PACKED_INTEGER_WRAP`. Change only
one between paired runs, use the same scene and equal cache warmup, and record
rendered-frame median/p95/p99, GPU time and any image or crash difference.

### 3. Introduce guarded native FP16, beginning with the type contract

This is a larger implementation, with a precise starting point:

1. Extend `emit/bitcode.rs::TypeDef` and its LLVM bitcode serialization with a
   half type and the necessary typed casts/constants. Extend the shader type
   table and feature metadata in `emit/shader.rs`. Validate a minimal half
   arithmetic shader before changing the title lowering.
2. Gate native 16-bit operations on the actual host feature and the supported
   DXIL/shader-model declarations. SM 6.2 introduces native 16-bit support;
   declaring a half operation alone is not sufficient.
3. Feed an explicit floating-point contract into `Lower::packed16`,
   `round_half`, `f16_nearest` and `f16_toward_zero`. Existing
   `emit/lower/round16.rs::block_entries` tracks known/unknown rounding state
   through the CFG; `Mode::Unknown` must retain the old path. Do not assume
   this already controls packed operations: `packed16` currently calls the
   legacy conversion intrinsic directly.
4. Prove per-operation rules for half denormals, infinities, NaN payload/quieting,
   signed zero, rounding direction, `op_sel`, high/low negation, clamp order
   and FMA contraction. DXIL's FP32 denormal flag does not establish the FP16
   denormal contract. A half FMA must not be substituted for an intermediate
   rounding sequence without proof.
5. Lower only eligible operations/chains to native half, retain a per-operation
   fallback for unsupported modes, and count accepted/refused sites by reason.
   Keep values in half across a proven chain; converting at every operation
   boundary may surrender most of the benefit.

Validation must compare with the AMD instruction contract as well as the old
translator. Exhaust all 65,536 encodings for unary conversion, test binary
boundary pairs and stratified random pairs, and include tie cases, overflow,
subnormal transitions, exceptional values, selector combinations and CFG mode
joins. Run both DXIL validation and real Radeon dispatch/readback. Then compare
the captured hot shaders' ISA, registers, occupancy and time, plus temporal
image output. The existing `valu_tests.rs` packed-half tests are useful fixtures;
they are not a complete precision proof by themselves.

Primary contracts: [Shader Model 6.2](https://github.com/microsoft/DirectXShaderCompiler/wiki/Shader-Model-6.2),
[16-bit scalar types](https://github.com/microsoft/DirectXShaderCompiler/wiki/16-Bit-Scalar-Types),
[DXIL denormal mode](https://github.com/microsoft/DirectXShaderCompiler/wiki/Denorm-Mode),
and the AMD ISA reference linked above.

### 4. Complete native RT coverage before using it as a performance result

Start in `emit/rayquery.rs::analyze`, `analyze_bvh32_structure`,
`analyze_bvh64_structure`, `finalize_candidate` and `classify_live_outs`.
The corresponding emission point is `Lower::emit_ray_query`. The existing
`Plan::counts` and `leila-gpu/src/hwrt.rs::lift_class` distinguish full, partial
and absent lifting. Capture the top expensive missed traversal shapes and their
`LEILA_HW_RT_WHY=2` refusal reasons; implement one demonstrated shape at a time.

The critical architecture constraint is already visible in source:
`hwrt.rs::requested` suppresses the console builder in hardware mode, while
`intersect.rs::bvh_miss` substitutes misses for unlifted traversals. Its shadow
case can synthesize an occluder. Removing that shortcut alone leaves no valid
console structure to traverse. Choose either complete coverage for a proven
workload or a dual representation that builds, updates and synchronizes both
native and software structures until a faithful fallback is unnecessary.

For each lifted shape, validate hit/miss, distance, primitive/instance IDs,
barycentrics, transforms, visibility masks, face culling, opaque/non-opaque
handling, alpha-test callbacks, dynamic geometry, refits and resource lifetime.
Verify ordering between geometry upload, BLAS build/refit, TLAS build and query.
The `rayquery_tests.rs` and `intersect_tests.rs` fixtures cover pieces of this;
extend them with the captured failing shape, then compare software/native
readback for identical inputs. Match effects across several frames, including
scene transitions. Record missing host TLAS and unlifted dispatch counts beside
any RT timing; missing geometry or skipped rays cannot be counted as equal-work
optimization.

### 5. Add complete per-shader replacements where the capture justifies them

`pipeline.rs::Shader::translated` is the selection boundary, and
`emit/mod.rs::translate`/`emit_program_plain` provide the general translation
fallback. There is not a general-purpose, contract-checked replacement registry
at that boundary yet. Implement an explicit registry keyed by the complete
console shader digest, stage, pipeline specialization and replacement version.
Reject unknown inputs; use the original translator for every unmatched case.

Each entry must carry the full root/resource binding layout, thread-group
dimensions, outputs, atomics, barriers, wave assumptions and precision contract.
Cache the replacement identity with the translation. First replace an expensive
pure compute kernel with captured input/output buffers. Compare complete output
buffers and guard regions, including aliasing and exceptional inputs, before
timing the driver-compiled kernel. Only then consider passes involving derivatives,
discard, blending, temporal history or inter-dispatch side effects. RAGE knowledge
can guide which algorithm to recognize; the captured interface establishes what
the replacement must actually preserve.

### 6. Relax wave64 only for shaders whose lane contract is proven

Inspect `emit/mod.rs::emit_strict`, `shares_lanes`, `safe_single_wave_widen`,
`loops_wave` and `lower.rs::host_max_wave`, `wave_wide`, `exchange_storage`.
The existing path already leaves wave size unspecified when allowed. Forcing
the wave32-only-host emulation path onto RDNA3 can add split-wave LDS traffic
and synchronization. A native relaxation needs proof that lane indices, mask
values, ballots, shuffle/reduction operations and LDS dependencies do not
require communication across the two 32-lane halves.

Add negative fixtures for cross-half exchange and divergent masks; positive
fixtures must produce identical full outputs in both wave sizes. Compare the
compiled register allocation and GPU duration, not wave size alone. AMD's
[occupancy guide](https://gpuopen.com/learn/occupancy-explained/) and
[RDNA performance guide](https://gpuopen.com/learn/rdna-performance-guide/)
explain why occupancy and wave choice must be measured with the workload.

## Acceptance for a claimed game improvement

Retain the same save/camera route, Series X game profile, resolution/upscaling,
rendered-frame interpretation, cache state and driver. Require matching effects,
successful cutscene transitions, no new GPU validation/device-removal errors,
and repeatable rendered-frame improvement. Report both median frame time and
long-frame percentiles. Integer IR reductions above are completed work; native
FP16, complete native RT and shader replacements are specified next tasks with
their required inputs and correctness gates, not completed speedups.
