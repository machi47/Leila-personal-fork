//! The host's native 16-bit float operations (DXIL `half`, native 16-bit types) against the
//! translator's exact forms, on the GPU, over every input where there are 2^32 of them:
//! - the conversion `fptrunc float to half` against `Lower::f16_bits` toward zero (the
//!   console's `v_cvt_pkrtz_f16_f32`) and to nearest even (`v_cvt_f16_f32` by default);
//! - `Lower::f16_nearest` (nearest even through an f32 sum) against the form on the bits;
//! - half sums, differences and products against the f32 operation narrowed to nearest even
//!   (what `valu16_op` and `packed16` emit, exact for these three);
//! - half fused multiply-adds (FMad) on 2^32 drawn triples against the f32 FMad narrowed.
//!
//! - the host's FMax/FMin on signed zeros against the hardware's order (-0 below +0, RDNA2
//!   `v_max_f32`/`v_min_f32`/`v_med3_f32`), which `Lower::max_min` and `Lower::med3` add around
//!   them: two variable zeros, a constant zero, and a clamp to constant bounds;
//! - a DX9 product with a finite non-zero constant factor as one f32 FMad, `k × x + 0`, against
//!   the compare and select form `Lower::legacy_mul` keeps, for every f32 `x` (not exact here).
//!
//! Needs DXC (`DXC`, a dxc.exe that signs) and a D3D12 card with native 16-bit operations:
//! `cargo test --release -p clancy-shader --features host --test native_float_forms -- --ignored --nocapture`
//! Each test prints its counts; the first mismatching inputs follow.

use clancy_shader::emit::host::Host;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

/// The form on the bits: `Lower::f16_bits` statement for statement, both roundings (to nearest
/// even the reference for `Lower::f16_nearest`, which the translator emits); `cbuffer` `base` is
/// the first input of a dispatch; each thread takes 64 inputs from `first`.
const COMMON: &str = r#"
#define RS "RootConstants(num32BitConstants=1, b0), UAV(u0)"
cbuffer C : register(b0) { uint base; }
RWByteAddressBuffer result : register(u0);

uint narrow(uint x, bool rtz) {
    uint sign = (x >> 16) & 0x8000;
    uint a = x & 0x7FFFFFFF;
    uint rebased = a - 0x38000000;
    uint normal;
    if (rtz) {
        normal = rebased >> 13;
    } else {
        uint lsb = (rebased >> 13) & 1;
        normal = (rebased + 0xFFF + lsb) >> 13;
    }
    normal = normal >= 0x7C00 ? (rtz ? 0x7BFF : 0x7C00) : normal;
    normal = a == 0x7F800000 ? 0x7C00 : normal;
    uint e = a >> 23;
    uint s = 126 - e;
    s = s > 31 ? 31 : s;
    uint mant = (a & 0x7FFFFF) | 0x800000;
    mant = e == 0 ? 0 : mant;
    uint q = mant >> s;
    uint den = q;
    if (!rtz) {
        uint s1 = s - 1;
        uint halfbit = (mant >> s1) & 1;
        uint below = (1u << s1) - 1;
        uint rest = (mant & below) != 0 ? 1 : 0;
        den = q + (halfbit & (rest | (q & 1)));
    }
    uint r = a < 0x38800000 ? den : normal;
    uint nan = ((a >> 13) & 0x3FF) | 0x7E00;
    r = a > 0x7F800000 ? nan : r;
    return r | sign;
}

// A mismatch of input `x` (a 32-bit pattern), class `k` (0-2: words 1-3 count them).
void miss(uint x, uint native, uint want, uint k) {
    uint at;
    result.InterlockedAdd(0, 1, at);
    result.InterlockedAdd(4 + 4 * k, 1);
    if (at < 16) {
        result.Store3(16 + at * 12, uint3(x, native, want));
    }
}

half h(uint bits) { return asfloat16((uint16_t)bits); }
uint b(half x) { return (uint)asuint16(x); }

// Whether a half is a NaN or an infinity.
bool special(uint x) { return (x & 0x7C00) == 0x7C00; }

// a * c + d of three finite halves, exactly, rounded once to nearest even: the product is exact
// in f64 (22 bits), the sum's rounding error is recovered (TwoSum) and decides a tie it hides.
uint fma_exact(uint a, uint c, uint d) {
    double p = (double)f16tof32(a) * (double)f16tof32(c);
    double q = (double)f16tof32(d);
    double s = p + q;
    double bb = s - p;
    double err = (p - (s - bb)) + (q - bb);
    uint lo, hi;
    asuint(s, lo, hi);
    uint sign = (hi >> 16) & 0x8000;
    uint E = (hi >> 20) & 0x7FF;
    if (E == 0) {
        return sign;
    }
    uint64_t S = (((uint64_t)(hi & 0xFFFFF)) << 32) | (uint64_t)lo | (1ull << 52);
    int e = (int)E - 1023;
    int qx = max(e - 10, -24);
    int k = qx - (e - 52);
    if (k >= 64) {
        return sign;
    }
    uint64_t n = S >> k;
    uint64_t rem = S & ((1ull << k) - 1);
    uint64_t halfv = 1ull << (k - 1);
    bool up = rem > halfv || (rem == halfv && (n & 1) != 0);
    if (rem == halfv && err != 0) {
        up = (err > 0) == (s > 0);
    }
    n += up ? 1 : 0;
    uint bits = e < -14 ? (uint)n : (uint)(((e + 15) << 10) + (int)n - 1024);
    bits = bits >= 0x7C00 ? 0x7C00 : bits;
    return bits | sign;
}

uint mix(uint x) {
    x ^= x >> 16; x *= 0x7feb352d; x ^= x >> 15; x *= 0x846ca68b; x ^= x >> 16;
    return x;
}
"#;

/// Runs `body` (HLSL: `void each(uint x)` and anything it needs, after [`COMMON`]) over the
/// 2^32 inputs; the result buffer's words: mismatches, three classes, then up to 16 of
/// (input, native, wanted).
fn run(body: &str) -> Vec<u32> {
    let source = format!(
        "{COMMON}\n{body}\n[RootSignature(RS)]\n[numthreads(256, 1, 1)]\nvoid main(uint3 g : SV_GroupID, uint t : SV_GroupIndex) {{\n    uint first = base + ((g.y * 1024 + g.x) * 256 + t) * 64;\n    for (uint k = 0; k < 64; k++) {{ each(first + k); }}\n}}\n"
    );
    let dxc = std::env::var("DXC").expect("DXC: a dxc.exe");
    let dir = std::env::temp_dir().join(format!("clancy-f16-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("f16.hlsl");
    let out = dir.join("f16.cso");
    std::fs::write(&src, source).unwrap();
    let made = std::process::Command::new(&dxc)
        .args(["-T", "cs_6_6", "-E", "main", "-enable-16bit-types", "-O3", "-Fo"])
        .arg(&out)
        .arg(&src)
        .output()
        .unwrap();
    assert!(made.status.success(), "dxc: {}", String::from_utf8_lossy(&made.stderr));
    let blob = std::fs::read(&out).unwrap();
    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_dir(&dir);
    let host = Host::new().unwrap();
    let d = &host.device;
    let mut o4 = D3D12_FEATURE_DATA_D3D12_OPTIONS4::default();
    // SAFETY: the structure is the one the feature names, and lives through the call.
    unsafe { d.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS4, (&raw mut o4).cast(), size_of_val(&o4) as u32) }
        .unwrap();
    assert!(o4.Native16BitShaderOpsSupported.as_bool(), "the card has no native 16-bit operations");
    // SAFETY: plain D3D12 object creation from initialized descriptions; every object lives
    // until the fence says the GPU is done with it.
    unsafe {
        let root: ID3D12RootSignature = d.CreateRootSignature(0, &blob).unwrap();
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::ManuallyDrop::new(Some(root.clone())),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: blob.as_ptr().cast(), BytecodeLength: blob.len() },
            ..Default::default()
        };
        let pso: ID3D12PipelineState = d.CreateComputePipelineState(&desc).unwrap();
        let _ = std::mem::ManuallyDrop::into_inner(desc.pRootSignature);
        let buffer = |heap: D3D12_HEAP_TYPE, state: D3D12_RESOURCE_STATES, flags: D3D12_RESOURCE_FLAGS| {
            let props = D3D12_HEAP_PROPERTIES { Type: heap, CreationNodeMask: 1, VisibleNodeMask: 1, ..Default::default() };
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: 4096,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                Flags: flags,
                ..Default::default()
            };
            let mut r: Option<ID3D12Resource> = None;
            d.CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut r).unwrap();
            r.unwrap()
        };
        let uav = buffer(D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
        let readback = buffer(D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_FLAG_NONE);
        let queue: ID3D12CommandQueue = d
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
            .unwrap();
        let allocator: ID3D12CommandAllocator = d.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
        let list: ID3D12GraphicsCommandList = d.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, &pso).unwrap();
        list.SetComputeRootSignature(&root);
        list.SetComputeRootUnorderedAccessView(1, uav.GetGPUVirtualAddress());
        // 2^32 inputs: four dispatches of 2^30 (1024 x 64 groups of 256 threads, 64 inputs each).
        for part in 0u32..4 {
            list.SetComputeRoot32BitConstant(0, part << 30, 0);
            list.Dispatch(1024, 64, 1);
            let barrier = D3D12_RESOURCE_BARRIER {
                Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                Anonymous: D3D12_RESOURCE_BARRIER_0 {
                    UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER {
                        pResource: std::mem::ManuallyDrop::new(Some(uav.clone())),
                    }),
                },
                ..Default::default()
            };
            list.ResourceBarrier(&[barrier]);
        }
        let to_copy = D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                    pResource: std::mem::ManuallyDrop::new(Some(uav.clone())),
                    Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                    StateBefore: D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    StateAfter: D3D12_RESOURCE_STATE_COPY_SOURCE,
                }),
            },
            ..Default::default()
        };
        list.ResourceBarrier(&[to_copy]);
        list.CopyResource(&readback, &uav);
        list.Close().unwrap();
        let fence: ID3D12Fence = d.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        let start = std::time::Instant::now();
        queue.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
        queue.Signal(&fence, 1).unwrap();
        while fence.GetCompletedValue() == 0 {
            assert!(start.elapsed().as_secs() < 120, "the GPU did not finish");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let mut p = std::ptr::null_mut();
        readback.Map(0, None, Some(&mut p)).unwrap();
        std::slice::from_raw_parts(p.cast::<u32>(), 1024).to_vec()
    }
}

fn report(what: &str, w: &[u32], classes: [&str; 3]) {
    println!(
        "{what}: {} of 2^32 differ ({}: {}, {}: {}, {}: {})",
        w[0], classes[0], w[1], classes[1], w[2], classes[2], w[3]
    );
    for i in 0..w[0].min(16) as usize {
        let e = &w[4 + 3 * i..7 + 3 * i];
        println!("  input {:#010x}: native {:#06x}, exact {:#06x}", e[0], e[1], e[2]);
    }
}

/// AMD's native conversion rounds toward zero (D3D lets a conversion do so): it is exactly
/// the console's `v_cvt_pkrtz_f16_f32`, and not its `v_cvt_f16_f32` at nearest even.
#[test]
#[ignore = "needs a D3D12 card with native 16-bit operations and DXC"]
fn native_conversion_is_the_toward_zero_form() {
    let w = run(r#"
void each(uint x) {
    uint native = b((half)asfloat(x));
    uint rtz = narrow(x, true);
    if (native != rtz) {
        miss(x, native, rtz, native == narrow(x, false) ? 0 : (isnan(asfloat(x)) ? 1 : 2));
    }
}
"#);
    report("conversion against the toward-zero form", &w, ["is nearest even", "NaN", "other"]);
    assert_eq!(w[0], 0, "the native conversion is not the toward-zero form");
}

#[test]
#[ignore = "needs a D3D12 card with native 16-bit operations and DXC"]
fn native_conversion_against_nearest_even() {
    let w = run(r#"
void each(uint x) {
    uint native = b((half)asfloat(x));
    uint rne = narrow(x, false);
    if (native != rne) {
        miss(x, native, rne, native == narrow(x, true) ? 0 : 2);
    }
}
"#);
    report("conversion against the nearest-even form", &w, ["is toward zero", "-", "other"]);
}

/// `Lower::f16_nearest`, statement for statement (the f32 sum `precise`, as the translator's
/// `fadd` carries no fast-math flags), against the form on the bits (`narrow(x, false)`) for
/// every f32: normal halves rebased and rounded on the bits, denormal halves as `|x| + 0.5`
/// rounded by the host's f32 sum.
#[test]
#[ignore = "needs a D3D12 card with native 16-bit operations and DXC"]
fn nearest_even_through_an_f32_sum_is_the_form_on_the_bits() {
    let w = run(r#"
uint nearest(uint x) {
    uint sign = (x >> 16) & 0x8000;
    uint a = x & 0x7FFFFFFF;
    uint kept = a >> 13;
    uint normal = (a + 0xC8000FFF + (kept & 1)) >> 13;
    precise float sum = asfloat(a) + 0.5f;
    uint den = asuint(sum) - 0x3F000000;
    uint r = a < 0x38800000 ? den : normal;
    uint past = a > 0x7F800000 ? ((kept & 0x3FF) | 0x7E00) : 0x7C00;
    r = a >= 0x47800000 ? past : r;
    return r | sign;
}
void each(uint x) {
    uint got = nearest(x);
    uint want = narrow(x, false);
    if (got != want) {
        uint a = x & 0x7FFFFFFF;
        miss(x, got, want, a < 0x38800000 ? 0 : (a < 0x47800000 ? 1 : 2));
    }
}
"#);
    report("nearest even through an f32 sum against the form on the bits", &w, ["denormal half", "normal half", "past 65536 or NaN"]);
    assert_eq!(w[0], 0, "the short nearest-even form is not the form on the bits");
}

/// Every pair of halves: sum, difference and product, native against f32 narrowed. Exact for
/// every result of two non-NaN halves; with a NaN in, the native operation keeps a signalling
/// NaN as it is where the f32 form quiets it (counted apart, not asserted).
#[test]
#[ignore = "needs a D3D12 card with native 16-bit operations and DXC"]
fn native_half_arithmetic_is_the_exact_form() {
    let w = run(r#"
void each(uint x) {
    uint a = x & 0xFFFF, c = x >> 16;
    precise float fa = f16tof32(a), fc = f16tof32(c);
    precise float s = fa + fc, d = fa - fc, p = fa * fc;
    uint ns = b(h(a) + h(c)), nd = b(h(a) - h(c)), np = b(h(a) * h(c));
    uint es = narrow(asuint(s), false), ed = narrow(asuint(d), false), ep = narrow(asuint(p), false);
    bool nan_in = isnan(fa) || isnan(fc);
    bool quiet_only = nan_in && (ns | 0x200) == (es | 0x200) && (nd | 0x200) == (ed | 0x200) && (np | 0x200) == (ep | 0x200);
    if (ns != es || nd != ed || np != ep) {
        miss(x, ns != es ? ns : (nd != ed ? nd : np), ns != es ? es : (nd != ed ? ed : ep), !nan_in ? 2 : (quiet_only ? 0 : 1));
    }
}
"#);
    report("half arithmetic against f32 narrowed", &w, ["a NaN in, quiet bit only", "a NaN in, other", "no NaN in"]);
    assert_eq!(w[3], 0, "native half arithmetic differs on non-NaN inputs");
}

/// 2^32 drawn triples of finite halves: the half FMad against the exact fused result rounded
/// once ([`fma_exact`] in the HLSL), and the translator's f32 FMad narrowed against both.
#[test]
#[ignore = "needs a D3D12 card with native 16-bit operations and DXC"]
fn native_half_fma_is_the_single_rounding() {
    let w = run(r#"
void each(uint x) {
    uint r1 = mix(x), r2 = mix(x ^ 0x9e3779b9);
    uint a = r1 & 0xFFFF, c = r1 >> 16, d = r2 & 0xFFFF;
    if (special(a) || special(c) || special(d)) {
        return;
    }
    uint native = b(mad(h(a), h(c), h(d)));
    uint exact = fma_exact(a, c, d);
    uint f32form = narrow(asuint(mad(f16tof32(a), f16tof32(c), f16tof32(d))), false);
    if (native != exact) {
        miss(r1, native, exact, 2);
    } else if (f32form != exact) {
        result.InterlockedAdd(4, 1);
    }
}
"#);
    report("half FMad against the exact single rounding", &w, ["(f32 form off, native right)", "-", "native off"]);
    assert_eq!(w[0], 0, "the native half FMad is not the single rounding");
}

/// Signed zeros through the host's FMax and FMin: the hardware orders -0 below +0, so a
/// maximum is +0 unless both are -0 and a minimum -0 unless both are +0; a clamp to [0, 1]
/// (the median of three with constant bounds) gives +0 for -0.
#[test]
#[ignore = "needs a D3D12 card with native 16-bit operations and DXC"]
fn host_max_min_order_signed_zeros_as_the_hardware() {
    let w = run(r#"
void each(uint x) {
    if (x >= 4) {
        return;
    }
    // Zeros the compiler cannot see: read back from the result buffer's untouched tail.
    uint pad = result.Load(4092);
    float a = asfloat(((x & 1) << 31) | pad), b = asfloat(((x & 2) << 30) | pad);
    uint ia = asuint(a), ib = asuint(b);
    uint want_max = ia & ib, want_min = ia | ib;
    uint m = asuint(max(a, b)), n = asuint(min(a, b));
    if (m != want_max) { miss(x, m, want_max, 0); }
    if (n != want_min) { miss(x | 0x10, n, want_min, 0); }
    uint mp = asuint(max(a, 0.0f)), mn = asuint(max(a, -0.0f)), np = asuint(min(a, 0.0f)), nn = asuint(min(a, -0.0f));
    if (mp != (ia & 0)) { miss(x | 0x20, mp, ia & 0, 1); }
    if (mn != ia) { miss(x | 0x30, mn, ia, 1); }
    if (np != ia) { miss(x | 0x40, np, ia, 1); }
    if (nn != (ia | 0x80000000)) { miss(x | 0x50, nn, ia | 0x80000000, 1); }
    uint clamped = asuint(min(max(a, 0.0f), 1.0f));
    if (clamped != 0) { miss(x | 0x60, clamped, 0, 2); }
}
"#);
    report("signed zeros through FMax/FMin", &w, ["two variables", "a constant zero", "clamp to [0, 1]"]);
    assert_eq!(w[0], 0, "the host's FMax/FMin do not order signed zeros as the hardware");
}

/// Why `Lower::legacy_mul` keeps a compare and a select for a DX9 product (`0 × anything = +0`)
/// with a finite non-zero constant factor `k`: one FMad `k × x + 0` is that product in IEEE
/// arithmetic, but not on an RX 7900 XT, against `x == 0 ? 0 : k × x`, over every f32 `x` and
/// constants whose products round to denormals, to zero and past the largest float. Measured
/// 2026-12-12: 16,777,215 denormal `x` (the compare reads them as 0, the FMad keeps them:
/// -1 × 0x000f0000 gives 0x800f0000) and 1,176,256,512 products that flush to -0 in the multiply
/// and give +0 through the FMad; no NaN differs. Reports the counts; asserts that they differ, so
/// a host where the form becomes exact shows up here.
#[test]
#[ignore = "needs a D3D12 card with native 16-bit operations and DXC"]
fn constant_dx9_product_as_one_multiply_add_is_not_exact_on_the_host() {
    let w = run(r#"
static const float K[8] = { 0.5f, 2.0f, -1.0f, 3.0f, -0.0001f, 1.17549435e-38f, 3.0e38f, -65504.0f };
void each(uint x) {
    float v = asfloat(x);
    [unroll] for (uint i = 0; i < 8; i++) {
        precise float fused = mad(K[i], v, 0.0f);
        precise float p = K[i] * v;
        precise float picked = v == 0.0f ? 0.0f : p;
        uint n = asuint(fused), e = asuint(picked);
        if (n != e) {
            miss(x, n, e, isnan(v) ? 1 : (v == 0.0f ? 0 : 2));
        }
    }
}
"#);
    report("constant DX9 product as one FMad", &w, ["a zero x (denormal)", "a NaN x", "other"]);
    assert_ne!(w[1] + w[3], 0, "k × x + 0 is the DX9 product on this host: Lower::legacy_mul could use it");
}
