//! What the slot-table read in front of each heap descriptor costs the card: a program that reads
//! eight raw buffers through `ResourceDescriptorHeap`, the heap indices either root constants (what
//! a bind-time resolution would give) or read from a raw buffer of slots first, as the translation
//! reads them (`Lower::heap_slot`, `SLOT_TABLES`): a dependent scalar load before each descriptor.
//! Light and heavy arithmetic after the reads; timed by two timestamps over many dispatches.
//!
//! Needs DXC (`DXC`) and a D3D12 card with shader model 6.6:
//! `cargo test --release -p clancy-shader --features host --test slot_table_reads -- --ignored --nocapture`
#![cfg(all(windows, feature = "host"))]

use clancy_shader::emit::host::Host;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

const SOURCE: &str = r#"
#ifdef TABLE
#define RS "RootFlags(CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED), RootConstants(num32BitConstants=12, b0), UAV(u0), SRV(t0), DescriptorTable(SRV(t1, numDescriptors=8))"
ByteAddressBuffer tb[8] : register(t1);
#else
#define RS "RootFlags(CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED), RootConstants(num32BitConstants=12, b0), UAV(u0), SRV(t0)"
#endif
cbuffer C : register(b0) { uint iters; uint base; uint2 pad; uint4 idx[2]; }
RWByteAddressBuffer result : register(u0);
ByteAddressBuffer slots : register(t0);
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void main(uint id : SV_DispatchThreadID) {
    float x = 0;
    [unroll] for (uint k = 0; k < 8; k++) {
#if defined(TABLE)
        x += asfloat(tb[k].Load((id & 0xFFFF) * 4));
#else
#ifdef SLOTS
        uint h = slots.Load(base + 4 * k);
#else
        uint h = idx[k / 4][k % 4];
#endif
        ByteAddressBuffer b = ResourceDescriptorHeap[h];
        x += asfloat(b.Load((id & 0xFFFF) * 4));
#endif
    }
    for (uint i = 0; i < iters; i++) {
        x = mad(x, 0.999f, 0.5f);
    }
    result.Store((id & 0xFFFF) * 4, asuint(x));
}
"#;

const DISPATCHES: u32 = 512;
const GROUPS: u32 = 2048;

fn compile(form: &str) -> Vec<u8> {
    let dxc = std::env::var("DXC").expect("DXC: a dxc.exe");
    let dir = std::env::temp_dir().join(format!("clancy-slots-{}-{form}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (src, out) = (dir.join("s.hlsl"), dir.join("s.cso"));
    std::fs::write(&src, SOURCE).unwrap();
    let mut cmd = std::process::Command::new(&dxc);
    cmd.args(["-T", "cs_6_6", "-E", "main", "-O3"]);
    if !form.is_empty() {
        cmd.args(["-D", form]);
    }
    let made = cmd.arg("-Fo").arg(&out).arg(&src).output().unwrap();
    assert!(made.status.success(), "dxc: {}", String::from_utf8_lossy(&made.stderr));
    let blob = std::fs::read(&out).unwrap();
    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_dir(&dir);
    blob
}

fn buffer(d: &ID3D12Device, heap: D3D12_HEAP_TYPE, size: u64, state: D3D12_RESOURCE_STATES, flags: D3D12_RESOURCE_FLAGS) -> ID3D12Resource {
    let props = D3D12_HEAP_PROPERTIES { Type: heap, CreationNodeMask: 1, VisibleNodeMask: 1, ..Default::default() };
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
    // SAFETY: an initialized description and a valid out pointer.
    unsafe { d.CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut r).unwrap() };
    r.unwrap()
}

/// Reports the card's time per dispatch for both forms; asserts nothing (a measurement).
#[test]
#[ignore = "needs a D3D12 card with shader model 6.6 and DXC"]
fn slot_table_reads_cost() {
    let host = Host::new().unwrap();
    let d = host.device.clone();
    let blobs = [compile(""), compile("SLOTS"), compile("TABLE")];
    let barriers = std::env::var("BARRIERS").is_ok_and(|v| v == "1");
    // SAFETY: plain D3D12 object creation and recording; every object outlives the fence wait.
    unsafe {
        let queue: ID3D12CommandQueue =
            d.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() }).unwrap();
        let uav = buffer(&d, D3D12_HEAP_TYPE_DEFAULT, 1 << 18, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
        // Eight data buffers and a slot table (the heap indices 1..8 at bytes 256..288), in one upload heap.
        let data = buffer(&d, D3D12_HEAP_TYPE_UPLOAD, 9 << 18, D3D12_RESOURCE_STATE_GENERIC_READ, D3D12_RESOURCE_FLAG_NONE);
        let mut p = std::ptr::null_mut();
        data.Map(0, None, Some(&mut p)).unwrap();
        let words = std::slice::from_raw_parts_mut(p.cast::<u32>(), 9 << 16);
        for (i, w) in words.iter_mut().enumerate() {
            *w = (1.0f32 + (i % 977) as f32 / 977.0).to_bits();
        }
        for k in 0..8u32 {
            words[(8 << 16) + 64 + k as usize] = k + 1;
        }
        data.Unmap(0, None);
        let heap: ID3D12DescriptorHeap = d
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: 9,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
            .unwrap();
        let step = d.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
        let cpu = heap.GetCPUDescriptorHandleForHeapStart();
        for k in 0..8u64 {
            let srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R32_TYPELESS,
                ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                Shader4ComponentMapping: 0x1688,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_SRV { FirstElement: k << 16, NumElements: 1 << 16, StructureByteStride: 0, Flags: D3D12_BUFFER_SRV_FLAG_RAW },
                },
            };
            d.CreateShaderResourceView(&data, Some(&srv), D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + (k as usize + 1) * step });
        }
        let fence: ID3D12Fence = d.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        let mut fenced = 0u64;
        let readback = buffer(&d, D3D12_HEAP_TYPE_READBACK, 16, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_FLAG_NONE);
        let mut stamps: Option<ID3D12QueryHeap> = None;
        d.CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 }, &mut stamps).unwrap();
        let stamps = stamps.unwrap();
        let frequency = queue.GetTimestampFrequency().unwrap() as f64;
        for iters in [0u32, 64, 512] {
            let mut line = format!("arithmetic {iters:3}:");
            for (form, blob) in ["root constants", "slot table", "descriptor table", "root constants", "slot table", "descriptor table"].iter().zip(blobs.iter().chain(&blobs)) {
                let root: ID3D12RootSignature = d.CreateRootSignature(0, blob).unwrap();
                let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::ManuallyDrop::new(Some(root.clone())),
                    CS: D3D12_SHADER_BYTECODE { pShaderBytecode: blob.as_ptr().cast(), BytecodeLength: blob.len() },
                    ..Default::default()
                };
                let pso: ID3D12PipelineState = d.CreateComputePipelineState(&desc).unwrap();
                let _ = std::mem::ManuallyDrop::into_inner(desc.pRootSignature);
                let allocator: ID3D12CommandAllocator = d.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
                let list: ID3D12GraphicsCommandList = d.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, &pso).unwrap();
                list.SetDescriptorHeaps(&[Some(heap.clone())]);
                list.SetComputeRootSignature(&root);
                let consts: [u32; 12] = [iters, 256, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
                list.SetComputeRoot32BitConstants(0, 12, consts.as_ptr().cast(), 0);
                list.SetComputeRootUnorderedAccessView(1, uav.GetGPUVirtualAddress());
                list.SetComputeRootShaderResourceView(2, data.GetGPUVirtualAddress() + (8u64 << 18));
                if form == &"descriptor table" {
                    let mut gpu = heap.GetGPUDescriptorHandleForHeapStart();
                    gpu.ptr += step as u64;
                    list.SetComputeRootDescriptorTable(3, gpu);
                }
                list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0);
                for _ in 0..DISPATCHES {
                    list.Dispatch(GROUPS, 1, 1);
                    if barriers {
                        let b = D3D12_RESOURCE_BARRIER {
                            Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                                UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: std::mem::ManuallyDrop::new(None) }),
                            },
                            ..Default::default()
                        };
                        list.ResourceBarrier(&[b]);
                    }
                }
                list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 1);
                list.ResolveQueryData(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &readback, 0);
                list.Close().unwrap();
                let lists = [Some(list.cast::<ID3D12CommandList>().unwrap())];
                let mut times = Vec::new();
                for _ in 0..7 {
                    queue.ExecuteCommandLists(&lists);
                    fenced += 1;
                    queue.Signal(&fence, fenced).unwrap();
                    let start = std::time::Instant::now();
                    while fence.GetCompletedValue() < fenced {
                        assert!(start.elapsed().as_secs() < 60, "the GPU did not finish");
                        std::thread::yield_now();
                    }
                    let mut q = std::ptr::null_mut();
                    readback.Map(0, None, Some(&mut q)).unwrap();
                    let t = std::slice::from_raw_parts(q.cast::<u64>(), 2);
                    times.push((t[1].wrapping_sub(t[0])) as f64 * 1e6 / frequency / f64::from(DISPATCHES));
                    readback.Unmap(0, None);
                }
                times.sort_by(|a, b| a.partial_cmp(b).unwrap());
                line += &format!("  {form} {:7.2} us a dispatch", times[3]);
            }
            println!("{line}  ({GROUPS} groups of 64, 8 descriptors, barriers {barriers})");
        }
    }
}
