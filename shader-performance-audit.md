# Shader changes and measured limits

Target: Ryzen 7 7800X3D, Radeon RX 7900 XT 20 GB, 64 GB system RAM, Windows 11.
Display goal: 3840x2160 output, approximately 2560x1440 internal rendering with
FSR Quality, 60 rendered frames/s and 2x frame generation.

The changes below improve the emitted shader representation. The measurements
are synthetic IR and translation measurements, not game FPS, driver ISA, GPU
execution time, or image-quality measurements. No title shaders, game capture,
Windows DXIL validator, or Radeon GPU were available in the build environment.

## Implemented: exact integer bitfield simplification

`crates/leila-shader/src/emit/bitcode/opt.rs` now propagates bits known to be zero
or one through integer masks, shifts, extensions, truncations and selects.
It removes redundant masks, drops packed fields that an extraction cannot
observe, replaces opposite equal-distance logical shifts with one mask, and
folds integer comparisons only when every possible value has the same outcome.

The query has a shared 32-node budget and performs no allocation. Unsupported
operations, floating-point values, memory reads, calls, phi nodes and exhausted
queries return unknown facts. Out-of-range shifts cannot establish a fact. This
bounds compilation work and prevents cyclic IR from proving its own properties.
It uses the existing FOLD pass and does not add a floating-point approximation,
fast-math flag, effect skip, wave-size change, or global mutable cache.

The same deterministic fixture was run against the `leila-v2-baseline` tag and
the modified optimizer, with all existing passes enabled in both. The baseline
worktree received only the test fixture and the platform guard needed to compile
the tests on Linux.

| Fixture | Baseline emitted IR instructions | Modified emitted IR instructions | Baseline LLVM bitcode bytes | Modified LLVM bitcode bytes |
|---|---:|---:|---:|---:|
| Packed integer i8 | 81 | 45 | 1400 | 1216 |
| Packed integer i16 | 81 | 45 | 1404 | 1220 |
| Packed integer i32 | 79 | 43 | 1388 | 1200 |
| Packed integer i64 | 89 | 49 | 1472 | 1268 |

These instruction reductions are attributable to this patch on these deliberately
targeted fixtures. They are not a claim that arbitrary title shaders shrink by
the same percentage. A driver compiler can already implement some equivalent
optimizations, so less DXIL need not mean fewer hardware instructions.

Validation: all 30 tests in `emit::bitcode::opt::tests` passed. The new test
executes the original and optimized IR for all 65,536 pairs of 8-bit input values,
plus 300 boundary combinations and 4,096 seeded random input vectors for each
of i16, i32 and i64. It compares complete output traces. Existing random-program
differential, control-flow, memory, barrier, lane-operation and NaN tests also
passed. Separate negative controls cover invalid shifts, cyclic phis, repeated
operand graphs and floating-point bitcasts.

## Implemented: direct high-word multiplication

`crates/leila-shader/src/emit/lower.rs::mul_hi` now emits the standard DXIL
`IMul`/`UMul` operation and extracts the high 32-bit result. The prior lowering
extended two operands to i64, multiplied in i64, shifted by 32 and truncated.
The replacement uses `dx.op.binaryWithTwoOuts.i32` with the required named
`dx.types.twoi32` return type; element zero is the high word. Signed and unsigned
24-bit callers retain their existing input normalization.

This is the interface provided by the
[Microsoft DXIL specification](https://github.com/microsoft/DirectXShaderCompiler/blob/main/docs/DXIL.rst)
and the [LLVM DirectX lowering test](https://github.com/llvm/llvm-project/blob/main/llvm/test/CodeGen/DirectX/imul_umul.ll).
It replaces five IR operations with two and avoids requesting Int64Ops solely
for a 32-bit high multiply. The census now classifies this intrinsic as arithmetic.

Measurements use six synthetic console-ISA kernels, each translated through the
real decoder, structure/resource analysis and lowering path. The intermediate
column isolates the bitfield optimizer from the multiply change.

| Kernel | Baseline IR instructions | Bitfield patch only | Both patches | Baseline / both DXIL bytes |
|---|---:|---:|---:|---:|
| s_mul_hi_u32 | 39 | 36 | 33 | 2532 / 2608 |
| s_mul_hi_i32 | 39 | 36 | 33 | 2532 / 2608 |
| v_mul_hi_u32 | 39 | 36 | 33 | 2532 / 2608 |
| v_mul_hi_i32 | 39 | 36 | 33 | 2532 / 2608 |
| v_mul_hi_u32_u24 | 43 | 38 | 35 | 2556 / 2628 |
| v_mul_hi_i32_i24 | 43 | 40 | 37 | 2556 / 2632 |

All baseline kernels request Int64Ops in SFI0; none of the modified kernels do.
The single-operation kernels grow in serialized size because the named result
type and intrinsic declaration have a fixed cost. Fewer IR operations and removal
of unnecessary i64 arithmetic are the demonstrated changes, not smaller bytes
for every shader. Native AMD ISA and register use remain to be measured; a driver
may recognize the old multiply idiom already.

Validation: the lowering suite passed 31 tests with one pre-existing ignored test.
The new lowering test checks all six kernels, intrinsic presence and SFI0 flags.
On Windows it requires successful DXIL validation. A new Windows GPU test,
`mul_hi_intrinsics_match_integer_products`, compares the six kernels against
64-bit CPU arithmetic on hardware and WARP, with 121 boundary pairs and 128
seeded random pairs per kernel, including dirty upper bits in 24-bit inputs.
That GPU test is included but has not been executed here.

## Reproduce the gates

Run from the engine root with Rust 1.98.1:

```text
cargo +1.98.1 test -p leila-shader --lib emit::bitcode::opt::tests -- --nocapture
cargo +1.98.1 test -p leila-shader --lib emit::lower::tests -- --nocapture
cargo +1.98.1 test -p leila-shader --lib mul_hi_intrinsics_match_integer_products -- --nocapture
```

The last command is a Windows GPU gate. On a non-Windows host the module is
compiled out and the test is not run; a zero-test result is not validation.
The first two gates exercise CPU-side translation on Linux. A small cfg guard
was added to `card_cost_tests.rs` because its pre-existing unguarded reference
to the Windows-only validator prevented any Linux unit-test build. The guard
does not report validation success when that validator is unavailable.

The existing shader build script hashes the Rust shader sources into the
translation fingerprint. Rebuilding therefore invalidates the relevant shader
cache identity without requiring a hand-edited cache-version constant.

## Larger GPU opportunities found in the source

### Complete, faithful native ray tracing

The software BVH implementation in `emit/intersect.rs` expands node intersection
into shader arithmetic. Its box path evaluates four boxes across three axes and
sorts surviving children with five compare-exchange pairs; its triangle path
emits the triangle-intersection algorithm. Moving those traversals to native RT
has substantial algorithmic potential when they dominate GPU time.

However, `LEILA_HW_RT=1` is not a complete fidelity-preserving optimization in
this baseline. `emit/rayquery.rs` lifts recognized compute traversal loops only.
`leila-gpu/src/hwrt.rs::requested` disables the title's console BVH builder in
hardware mode. `emit/intersect.rs::bvh_miss` then treats unlifted operations as
misses; the shadow special case can synthesize an occluder. The runtime explicitly
logs that console structures are not written. Removing the miss shortcut alone
would attempt to traverse absent console structures.

A correct next implementation needs complete traversal coverage or a valid dual
representation with an actual software fallback, plus correct native BLAS/TLAS
reconstruction. The existing HWRT report already counts fully lifted, partly
lifted and unlifted shaders/dispatches, build activity and missing host TLASes.
Use those counters and GPU timestamps to identify remaining work. Existing
RT-disabled performance numbers do not demonstrate performance at full RT fidelity.

### Native packed FP16

`emit/bitcode.rs::TypeDef` currently has no half-precision floating type.
`lower.rs::packed16` extracts the two half values, converts them to f32,
executes separate f32 arithmetic, converts them back and repacks the words.
The explicit round-to-nearest path in `f16_nearest` also expands rounding into
multiple arithmetic, comparison and selection operations.

A native half path could reduce conversion traffic, register pressure and
arithmetic in shaders with substantial packed-half work. It requires a DXIL
half type, correct 16-bit metadata, and tests for rounding mode, denormals,
NaNs, signed zero, operand selection and fused-operation rounding. Enabling
unrestricted fast math is not a substitute for this work. It is not implemented
in this patch.

### Wave32 only where the semantics allow it

The translator already leaves wave size unspecified when the shader has no
console-lane or relevant one-wave LDS requirements, allowing the driver to
choose. It explicitly preserves wave64 for other shaders. Reusing the
wave32-only-host path on a Radeon can introduce split-wave LDS exchanges and
barriers. A native Radeon relaxation path needs proof that lane operations,
mask-as-data, memory ordering and LDS communication do not cross the two
32-lane halves. No blanket wave-size change is made here.

AMD's [occupancy explanation](https://gpuopen.com/learn/occupancy-explained/)
describes why wave size, VGPR/LDS pressure and occupancy interact, and why higher
occupancy does not itself prove higher throughput. Its
[RDNA performance guide](https://gpuopen.com/learn/rdna-performance-guide/)
also prioritizes PSO work off the frame path and appropriate synchronization.
Measure actual hot shaders with RGP/RGA before choosing a native-wave experiment.

## Frame-time interpretation

At 30 rendered FPS, the frame budget is 33.33 ms. Reaching 40 requires recovering
8.33 ms from the limiting frame path; reaching 50 requires 13.33 ms; reaching 60
requires 16.67 ms. These are arithmetic requirements, not estimated savings.
Removing 8 ms of GPU work cannot produce that gain while a 33 ms CPU submission
path remains limiting. Likewise, generated frames do not raise simulation or
input-update frequency to 120 Hz. Record CPU submission, GPU work, waits and
rendered-frame percentiles before attributing a gain to shader changes.
