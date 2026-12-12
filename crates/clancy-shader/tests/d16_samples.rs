//! What the host's texture unit returns for a sample read as halves (DXIL `sampleLevel.f16`, AMD
//! `image_sample ... d16`), against the f32 sample of the same texel narrowed on the bits to
//! nearest even and toward zero (`Lower::f16_bits`): the console's d16 samples are lowered as an
//! f32 sample narrowed to nearest even ("rounded to nearest even by the memory unit", untested);
//! a native half sample keeps that only where the two agree for every value.
//!
//! Also image loads (`textureLoad.f16`, `image_load ... d16`) and typed buffer loads
//! (`bufferLoad.f16`, `buffer_load_format_d16_x`) of the same values.
//!
//! An R32_FLOAT texture of 2048x2048 values drawn over the half range and past it (|x| from 2^-30
//! to 2^20, with zeros, infinities, NaNs and values about 65504), sampled at texel centres
//! (point filter) and between texels (bilinear), each sample read through two views of the
//! texture: one declared `float`, one `half`.
//!
//! Needs DXC (`DXC`) and a D3D12 card with native 16-bit operations:
//! `cargo test --release -p clancy-shader --features host --test d16_samples -- --ignored --nocapture`
#![cfg(all(windows, feature = "host"))]

use clancy_shader::emit::host::Host;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

const SIZE: u32 = 2048;

const SOURCE: &str = r#"
#define RS "RootConstants(num32BitConstants=1, b0), UAV(u0), DescriptorTable(SRV(t0, numDescriptors=4)), StaticSampler(s0, filter=FILTER_MIN_MAG_MIP_POINT, addressU=TEXTURE_ADDRESS_CLAMP, addressV=TEXTURE_ADDRESS_CLAMP, addressW=TEXTURE_ADDRESS_CLAMP), StaticSampler(s1, filter=FILTER_MIN_MAG_MIP_LINEAR, addressU=TEXTURE_ADDRESS_CLAMP, addressV=TEXTURE_ADDRESS_CLAMP, addressW=TEXTURE_ADDRESS_CLAMP)"
cbuffer C : register(b0) { uint mode; }
RWByteAddressBuffer result : register(u0);
Texture2D<float> tf : register(t0);
Texture2D<half> th : register(t1);
Buffer<float> bf : register(t2);
Buffer<half> bh : register(t3);
SamplerState sp : register(s0);
SamplerState sl : register(s1);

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

uint mix(uint x) {
    x ^= x >> 16; x *= 0x7feb352d; x ^= x >> 15; x *= 0x846ca68b; x ^= x >> 16;
    return x;
}

[RootSignature(RS)]
[numthreads(16, 16, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    float2 uv = (float2(id.xy) + 0.5) / 2048.0;
    float f;
    half h;
    if (mode == 0) {
        f = tf.SampleLevel(sp, uv, 0);
        h = th.SampleLevel(sp, uv, 0);
    } else if (mode == 2) {
        f = tf.Load(int3(id.xy, 0));
        h = th.Load(int3(id.xy, 0));
    } else if (mode == 3) {
        f = bf[id.y * 2048 + id.x];
        h = bh[id.y * 2048 + id.x];
    } else {
        uint k = mix(id.y * 2048 + id.x);
        uv += float2(k & 0xFFFF, k >> 16) / (65536.0 * 2048.0);
        f = tf.SampleLevel(sl, uv, 0);
        h = th.SampleLevel(sl, uv, 0);
    }
    uint x = asuint(f);
    uint got = (uint)asuint16(h);
    uint rne = narrow(x, false);
    result.InterlockedAdd(1012, 1);
    if (got != rne) {
        uint k = got == narrow(x, true) ? 0 : (isnan(f) ? 1 : 2);
        uint at;
        result.InterlockedAdd(0, 1, at);
        result.InterlockedAdd(4 + 4 * k, 1);
        if (at < 16) {
            result.Store3(16 + at * 12, uint3(x, got, rne));
        }
    }
}
"#;

/// One texel's f32 bits: drawn over the half range and past it, with specials mixed in.
fn texel(k: u32) -> u32 {
    let mut z = u64::from(k).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    let sign = ((z >> 63) as u32) << 31;
    match (z >> 40) % 64 {
        0 => sign,
        1 => sign | 0x7F80_0000,
        2 => sign | 0x7FC0_0000 | (z as u32 & 0x3F_FFFF),
        3 => sign | (z as u32 & 0x7F_FFFF),
        4 => sign | (0x477F_E000 + (z as u32 & 0x3FFF)),
        _ => sign | ((97 + ((z >> 32) as u32 % 51)) << 23) | (z as u32 & 0x7F_FFFF),
    }
}

fn run(mode: u32) -> Vec<u32> {
    let source = SOURCE;
    let dxc = std::env::var("DXC").expect("DXC: a dxc.exe");
    let dir = std::env::temp_dir().join(format!("clancy-d16-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (src, out) = (dir.join("d16.hlsl"), dir.join("d16.cso"));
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
        let props = |t: D3D12_HEAP_TYPE| D3D12_HEAP_PROPERTIES { Type: t, CreationNodeMask: 1, VisibleNodeMask: 1, ..Default::default() };
        let buffer = |heap: D3D12_HEAP_TYPE, size: u64, state: D3D12_RESOURCE_STATES, flags: D3D12_RESOURCE_FLAGS| {
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: size,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                Flags: flags,
                ..Default::default()
            };
            let mut r: Option<ID3D12Resource> = None;
            d.CreateCommittedResource(&props(heap), D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut r).unwrap();
            r.unwrap()
        };
        let uav = buffer(D3D12_HEAP_TYPE_DEFAULT, 4096, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
        let readback = buffer(D3D12_HEAP_TYPE_READBACK, 4096, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_FLAG_NONE);
        let bytes = u64::from(SIZE) * u64::from(SIZE) * 4;
        let upload = buffer(D3D12_HEAP_TYPE_UPLOAD, bytes, D3D12_RESOURCE_STATE_GENERIC_READ, D3D12_RESOURCE_FLAG_NONE);
        let mut p = std::ptr::null_mut();
        upload.Map(0, None, Some(&mut p)).unwrap();
        let texels = std::slice::from_raw_parts_mut(p.cast::<u32>(), (SIZE * SIZE) as usize);
        for (k, t) in texels.iter_mut().enumerate() {
            *t = texel(k as u32);
        }
        upload.Unmap(0, None);
        let tdesc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(SIZE),
            Height: SIZE,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R32_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        let mut texture: Option<ID3D12Resource> = None;
        d.CreateCommittedResource(&props(D3D12_HEAP_TYPE_DEFAULT), D3D12_HEAP_FLAG_NONE, &tdesc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut texture)
            .unwrap();
        let texture = texture.unwrap();
        let heap: ID3D12DescriptorHeap = d
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: 4,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
            .unwrap();
        let step = d.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
        let srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R32_FLOAT,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: 0x1688, // D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
        };
        let cpu = heap.GetCPUDescriptorHandleForHeapStart();
        for k in 0..2 {
            d.CreateShaderResourceView(&texture, Some(&srv), D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + k * step });
        }
        let bsrv = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R32_FLOAT,
            ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
            Shader4ComponentMapping: 0x1688,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: D3D12_BUFFER_SRV { FirstElement: 0, NumElements: SIZE * SIZE, ..Default::default() } },
        };
        for k in 2..4 {
            d.CreateShaderResourceView(&upload, Some(&bsrv), D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + k * step });
        }
        let queue: ID3D12CommandQueue = d
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
            .unwrap();
        let allocator: ID3D12CommandAllocator = d.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
        let list: ID3D12GraphicsCommandList = d.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, &pso).unwrap();
        let to = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(&texture),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(&upload),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: DXGI_FORMAT_R32_FLOAT, Width: SIZE, Height: SIZE, Depth: 1, RowPitch: SIZE * 4 },
                },
            },
        };
        list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
        let transition = |r: &ID3D12Resource, before: D3D12_RESOURCE_STATES, after: D3D12_RESOURCE_STATES| D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                    pResource: std::mem::ManuallyDrop::new(Some(r.clone())),
                    Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                    StateBefore: before,
                    StateAfter: after,
                }),
            },
            ..Default::default()
        };
        list.ResourceBarrier(&[transition(&texture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
        list.SetDescriptorHeaps(&[Some(heap.clone())]);
        list.SetComputeRootSignature(&root);
        list.SetComputeRoot32BitConstant(0, mode, 0);
        list.SetComputeRootUnorderedAccessView(1, uav.GetGPUVirtualAddress());
        list.SetComputeRootDescriptorTable(2, heap.GetGPUDescriptorHandleForHeapStart());
        list.Dispatch(SIZE / 16, SIZE / 16, 1);
        list.ResourceBarrier(&[transition(&uav, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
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

fn report(what: &str, w: &[u32]) {
    println!(
        "{what}: {} of {} samples differ from nearest even (toward zero: {}, NaN: {}, other: {})",
        w[0], w[253], w[1], w[2], w[3]
    );
    for i in 0..w[0].min(16) as usize {
        let e = &w[4 + 3 * i..7 + 3 * i];
        println!("  f32 sample {:#010x}: half sample {:#06x}, nearest even {:#06x}", e[0], e[1], e[2]);
    }
}

/// Reports how the host's half samples round; asserts nothing (a finding, not a check).
#[test]
#[ignore = "needs a D3D12 card with native 16-bit operations and DXC"]
fn half_samples_against_nearest_even() {
    let point = run(0);
    report("point samples at texel centres", &point);
    let linear = run(1);
    report("bilinear samples between texels", &linear);
    let load = run(2);
    report("image loads", &load);
    let typed = run(3);
    report("typed buffer loads", &typed);
}
