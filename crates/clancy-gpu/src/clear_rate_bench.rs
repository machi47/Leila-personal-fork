//! A measurement, not a test of behaviour: what one clear of a 3840x2160
//! texture costs the card, by format, the texture's creation (render target
//! alone or with unordered access, an optimized clear value or none,
//! committed or placed in a heap as the alias pool places them) and the call
//! (`ClearRenderTargetView`, `ClearUnorderedAccessViewUint`). The title clears
//! a 3840x2160 R32G32B32A32_UINT target to zero once a frame, and per-call
//! card zones put it at ~0.5 ms where 8-bit RGBA clears to zero take ~0.02 ms
//! (`scripts/clancy/patches/op-zones-probe.patch`, run o1-opprobe): the
//! driver writes every texel there instead of clearing its metadata.
//!
//! Each case records 16 clears into one list (a UAV barrier between unordered
//! access clears) and is timed by its fence against an empty list, the median
//! of several rounds.
//!
//! `cargo test -p clancy-gpu --release clear_rate -- --ignored --nocapture`

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::Interface;

struct Rig {
    device: ID3D12Device,
    queue: ID3D12CommandQueue,
    fence: ID3D12Fence,
    value: u64,
}

impl Rig {
    fn new() -> Self {
        // SAFETY: the default adapter; a direct queue and a fence.
        unsafe {
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device).unwrap();
            let device = device.unwrap();
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                .unwrap();
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            Self { device, queue, fence, value: 0 }
        }
    }

    fn run(&mut self, list: &ID3D12GraphicsCommandList) -> Duration {
        let raw = [Some(list.cast::<ID3D12CommandList>().unwrap())];
        self.value += 1;
        // SAFETY: a closed list of this device; the event waits for the fence.
        unsafe {
            let event = CreateEventW(None, false, false, None).unwrap();
            let began = Instant::now();
            self.queue.ExecuteCommandLists(&raw);
            self.queue.Signal(&self.fence, self.value).unwrap();
            self.fence.SetEventOnCompletion(self.value, event).unwrap();
            assert_eq!(WaitForSingleObject(event, 10_000), WAIT_OBJECT_0);
            let took = began.elapsed();
            let _ = CloseHandle(event);
            took
        }
    }

    fn list(&self) -> (ID3D12CommandAllocator, ID3D12GraphicsCommandList) {
        // SAFETY: an allocator and a list of this device.
        unsafe {
            let alloc: ID3D12CommandAllocator = self.device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
            let list: ID3D12GraphicsCommandList =
                self.device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None).unwrap();
            (alloc, list)
        }
    }
}

fn median(mut v: Vec<Duration>) -> Duration {
    v.sort();
    v[v.len() / 2]
}

const W: u64 = 3840;
const H: u32 = 2160;

fn desc(format: DXGI_FORMAT, uav: bool) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: W,
        Height: H,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
        Flags: if uav {
            D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS
        } else {
            D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET
        },
        ..Default::default()
    }
}

/// A texture of `format`, in the render target state; placed at the start of
/// a heap of its own size when `placed`.
fn texture(device: &ID3D12Device, format: DXGI_FORMAT, uav: bool, clear: bool, placed: bool) -> (ID3D12Resource, Option<ID3D12Heap>) {
    let d = desc(format, uav);
    let value = D3D12_CLEAR_VALUE { Format: format, Anonymous: D3D12_CLEAR_VALUE_0 { Color: [0.0; 4] } };
    let value = clear.then_some(&raw const value);
    let mut out: Option<ID3D12Resource> = None;
    // SAFETY: plain creations on this device; the clear value lives through the call.
    unsafe {
        if placed {
            let info = device.GetResourceAllocationInfo(0, &[d]);
            let heap_desc = D3D12_HEAP_DESC {
                SizeInBytes: info.SizeInBytes,
                Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                Alignment: info.Alignment,
                Flags: D3D12_HEAP_FLAG_NONE,
            };
            let mut heap: Option<ID3D12Heap> = None;
            device.CreateHeap(&heap_desc, &mut heap).unwrap();
            let heap = heap.unwrap();
            device
                .CreatePlacedResource(&heap, 0, &d, D3D12_RESOURCE_STATE_RENDER_TARGET, value, &mut out)
                .unwrap();
            (out.unwrap(), Some(heap))
        } else {
            let props = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            device
                .CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &d, D3D12_RESOURCE_STATE_RENDER_TARGET, value, &mut out)
                .unwrap();
            (out.unwrap(), None)
        }
    }
}

fn transition(t: &ID3D12Resource, from: D3D12_RESOURCE_STATES, to: D3D12_RESOURCE_STATES) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                // SAFETY: a borrowed pointer the barrier never releases.
                pResource: unsafe { std::mem::transmute_copy(t) },
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: from,
                StateAfter: to,
            }),
        },
    }
}

fn uav_barrier(t: &ID3D12Resource) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER {
                // SAFETY: as above.
                pResource: unsafe { std::mem::transmute_copy(t) },
            }),
        },
    }
}

#[test]
#[ignore = "a measurement on the hardware D3D12 adapter"]
fn clear_rate_of_a_full_screen_target() {
    let mut rig = Rig::new();
    const N: usize = 16;
    const ROUNDS: usize = 9;
    // SAFETY: descriptor heaps of this device.
    let (rtvs, cpu_uavs, gpu_uavs) = unsafe {
        let rtvs: ID3D12DescriptorHeap = rig
            .device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV, NumDescriptors: 1, ..Default::default() })
            .unwrap();
        let cpu: ID3D12DescriptorHeap = rig
            .device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, NumDescriptors: 1, ..Default::default() })
            .unwrap();
        let gpu: ID3D12DescriptorHeap = rig
            .device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: 1,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                ..Default::default()
            })
            .unwrap();
        (rtvs, cpu, gpu)
    };
    let empty = {
        let (_a, l) = rig.list();
        // SAFETY: an open list.
        unsafe { l.Close().unwrap() };
        (_a, l)
    };
    rig.run(&empty.1);
    let base = median((0..ROUNDS).map(|_| rig.run(&empty.1)).collect());
    let formats = [
        (DXGI_FORMAT_R32G32B32A32_UINT, "R32G32B32A32_UINT"),
        (DXGI_FORMAT_R32G32B32A32_FLOAT, "R32G32B32A32_FLOAT"),
        (DXGI_FORMAT_R16G16B16A16_FLOAT, "R16G16B16A16_FLOAT"),
        (DXGI_FORMAT_R8G8B8A8_UNORM, "R8G8B8A8_UNORM"),
    ];
    eprintln!("an empty list: {:.3} ms; per clear, 16 a list:", base.as_secs_f64() * 1e3);
    for (format, name) in formats {
        for uav in [false, true] {
            for clear in [false, true] {
                for placed in [false, true] {
                    let (t, _heap) = texture(&rig.device, format, uav, clear, placed);
                    // SAFETY: views of a live texture into our heaps.
                    unsafe {
                        rig.device.CreateRenderTargetView(&t, None, rtvs.GetCPUDescriptorHandleForHeapStart());
                        if uav {
                            rig.device.CreateUnorderedAccessView(&t, None, None, cpu_uavs.GetCPUDescriptorHandleForHeapStart());
                            rig.device.CreateUnorderedAccessView(&t, None, None, gpu_uavs.GetCPUDescriptorHandleForHeapStart());
                        }
                    }
                    let methods: &[&str] = if uav { &["rtv", "uav"] } else { &["rtv"] };
                    for &method in methods {
                        let (_a, l) = rig.list();
                        // SAFETY: an open list, live texture and views.
                        unsafe {
                            if method == "rtv" {
                                for _ in 0..N {
                                    l.ClearRenderTargetView(rtvs.GetCPUDescriptorHandleForHeapStart(), &[0.0; 4], None);
                                }
                            } else {
                                l.SetDescriptorHeaps(&[Some(gpu_uavs.clone())]);
                                l.ResourceBarrier(&[transition(&t, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
                                for _ in 0..N {
                                    l.ClearUnorderedAccessViewUint(
                                        gpu_uavs.GetGPUDescriptorHandleForHeapStart(),
                                        cpu_uavs.GetCPUDescriptorHandleForHeapStart(),
                                        &t,
                                        &[0; 4],
                                        &[],
                                    );
                                    l.ResourceBarrier(&[uav_barrier(&t)]);
                                }
                                l.ResourceBarrier(&[transition(&t, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_RENDER_TARGET)]);
                            }
                            l.Close().unwrap();
                        }
                        rig.run(&l);
                        let took = median((0..ROUNDS).map(|_| rig.run(&l)).collect());
                        let per = (took.as_secs_f64() - base.as_secs_f64()) / N as f64 * 1e3;
                        eprintln!(
                            "  {name:20} {:14} clear value {:4} {:9} {method}: {per:.4} ms",
                            if uav { "target+uav" } else { "target" },
                            if clear { "0" } else { "none" },
                            if placed { "placed" } else { "committed" },
                        );
                    }
                }
            }
        }
    }
}

/// A compute fill of zeros over the same 3840x2160 R32G32B32A32_UINT texture, against the
/// unordered-access clear: whether a shader of ours writes it faster than the driver's clear.
#[test]
#[ignore = "a measurement on the hardware D3D12 adapter"]
fn compute_fill_against_clear() {
    const SOURCE: &str = "RWTexture2D<uint4> t : register(u0);\n\
        [numthreads(8, 8, 1)] void one(uint3 id : SV_DispatchThreadID) { t[id.xy] = uint4(0, 0, 0, 0); }\n\
        [numthreads(64, 1, 1)] void row(uint3 id : SV_DispatchThreadID) {\n\
            uint x = (id.x & ~63u) * 4u + (id.x & 63u);\n\
            [unroll] for (uint k = 0; k < 4; k++) t[uint2(x + k * 64u, id.y)] = uint4(0, 0, 0, 0); }\n";
    let mut rig = Rig::new();
    const N: usize = 16;
    const ROUNDS: usize = 9;
    let range = D3D12_DESCRIPTOR_RANGE {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_UAV,
        NumDescriptors: 1,
        BaseShaderRegister: 0,
        RegisterSpace: 0,
        OffsetInDescriptorsFromTableStart: 0,
    };
    let param = D3D12_ROOT_PARAMETER {
        ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
        Anonymous: D3D12_ROOT_PARAMETER_0 {
            DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: 1, pDescriptorRanges: &range },
        },
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
    };
    let root = crate::host::root_signature_from_params(&rig.device, &[param]).unwrap();
    let pso = |entry: windows::core::PCSTR| -> ID3D12PipelineState {
        let cs = crate::host::compile(SOURCE, entry, windows::core::s!("cs_5_1")).unwrap();
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            // SAFETY: a borrowed pointer the description never releases.
            pRootSignature: unsafe { std::mem::transmute_copy(&root) },
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.as_ptr().cast(), BytecodeLength: cs.len() },
            ..Default::default()
        };
        // SAFETY: a description of live bytes.
        unsafe { rig.device.CreateComputePipelineState(&desc).unwrap() }
    };
    let (one, row) = (pso(windows::core::s!("one")), pso(windows::core::s!("row")));
    // SAFETY: descriptor heaps of this device.
    let (cpu, gpu) = unsafe {
        let cpu: ID3D12DescriptorHeap = rig
            .device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, NumDescriptors: 1, ..Default::default() })
            .unwrap();
        let gpu: ID3D12DescriptorHeap = rig
            .device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: 1,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                ..Default::default()
            })
            .unwrap();
        (cpu, gpu)
    };
    let empty = {
        let (_a, l) = rig.list();
        // SAFETY: an open list.
        unsafe { l.Close().unwrap() };
        (_a, l)
    };
    rig.run(&empty.1);
    let base = median((0..ROUNDS).map(|_| rig.run(&empty.1)).collect());
    for placed in [false, true] {
        let (t, _heap) = texture(&rig.device, DXGI_FORMAT_R32G32B32A32_UINT, true, true, placed);
        // SAFETY: views of a live texture into our heaps.
        unsafe {
            rig.device.CreateUnorderedAccessView(&t, None, None, cpu.GetCPUDescriptorHandleForHeapStart());
            rig.device.CreateUnorderedAccessView(&t, None, None, gpu.GetCPUDescriptorHandleForHeapStart());
        }
        for method in ["clear", "fill 8x8", "fill 4 a thread"] {
            let (_a, l) = rig.list();
            // SAFETY: an open list, live texture, views and pipelines.
            unsafe {
                l.SetDescriptorHeaps(&[Some(gpu.clone())]);
                l.SetComputeRootSignature(&root);
                l.SetComputeRootDescriptorTable(0, gpu.GetGPUDescriptorHandleForHeapStart());
                l.ResourceBarrier(&[transition(&t, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
                for _ in 0..N {
                    match method {
                        "clear" => l.ClearUnorderedAccessViewUint(
                            gpu.GetGPUDescriptorHandleForHeapStart(),
                            cpu.GetCPUDescriptorHandleForHeapStart(),
                            &t,
                            &[0; 4],
                            &[],
                        ),
                        "fill 8x8" => {
                            l.SetPipelineState(&one);
                            l.Dispatch(W as u32 / 8, H / 8, 1);
                        }
                        _ => {
                            l.SetPipelineState(&row);
                            l.Dispatch(W as u32 / 256, H, 1);
                        }
                    }
                    l.ResourceBarrier(&[uav_barrier(&t)]);
                }
                l.ResourceBarrier(&[transition(&t, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_RENDER_TARGET)]);
                l.Close().unwrap();
            }
            rig.run(&l);
            let took = median((0..ROUNDS).map(|_| rig.run(&l)).collect());
            let per = (took.as_secs_f64() - base.as_secs_f64()) / N as f64 * 1e3;
            let gbs = (W as f64 * f64::from(H) * 16.0) / (per / 1e3) / 1e9;
            eprintln!("  R32G32B32A32_UINT {:9} {method:16}: {per:.4} ms ({gbs:.0} GB/s)", if placed { "placed" } else { "committed" });
        }
    }
}

/// What a command-list boundary costs the card: the same small dispatches (a 64x64 fill each, a UAV
/// barrier after each) recorded into one list, or one a list, sent by one ExecuteCommandLists call.
#[test]
#[ignore = "a measurement on the hardware D3D12 adapter"]
fn list_boundary_cost() {
    const SOURCE: &str = "RWTexture2D<uint4> t : register(u0);\n\
        [numthreads(8, 8, 1)] void one(uint3 id : SV_DispatchThreadID) { t[id.xy] = uint4(id.x, id.y, 0, 0); }\n";
    let mut rig = Rig::new();
    const N: usize = 200;
    const ROUNDS: usize = 9;
    let range = D3D12_DESCRIPTOR_RANGE {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_UAV,
        NumDescriptors: 1,
        BaseShaderRegister: 0,
        RegisterSpace: 0,
        OffsetInDescriptorsFromTableStart: 0,
    };
    let param = D3D12_ROOT_PARAMETER {
        ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
        Anonymous: D3D12_ROOT_PARAMETER_0 {
            DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: 1, pDescriptorRanges: &range },
        },
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
    };
    let root = crate::host::root_signature_from_params(&rig.device, &[param]).unwrap();
    let cs = crate::host::compile(SOURCE, windows::core::s!("one"), windows::core::s!("cs_5_1")).unwrap();
    let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
        // SAFETY: a borrowed pointer the description never releases.
        pRootSignature: unsafe { std::mem::transmute_copy(&root) },
        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.as_ptr().cast(), BytecodeLength: cs.len() },
        ..Default::default()
    };
    // SAFETY: a description of live bytes.
    let pso: ID3D12PipelineState = unsafe { rig.device.CreateComputePipelineState(&desc).unwrap() };
    // SAFETY: a shader-visible heap of this device.
    let gpu: ID3D12DescriptorHeap = unsafe {
        rig.device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: 1,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                ..Default::default()
            })
            .unwrap()
    };
    let (t, _heap) = texture(&rig.device, DXGI_FORMAT_R32G32B32A32_UINT, true, true, true);
    // SAFETY: a view of a live texture into our heap.
    unsafe { rig.device.CreateUnorderedAccessView(&t, None, None, gpu.GetCPUDescriptorHandleForHeapStart()) };
    let record = |l: &ID3D12GraphicsCommandList, n: usize, first: bool, last: bool| {
        // SAFETY: an open list; live heap, root signature, pipeline and texture.
        unsafe {
            l.SetDescriptorHeaps(&[Some(gpu.clone())]);
            l.SetComputeRootSignature(&root);
            l.SetComputeRootDescriptorTable(0, gpu.GetGPUDescriptorHandleForHeapStart());
            l.SetPipelineState(&pso);
            if first {
                l.ResourceBarrier(&[transition(&t, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
            }
            for _ in 0..n {
                l.Dispatch(8, 8, 1);
                l.ResourceBarrier(&[uav_barrier(&t)]);
            }
            if last {
                l.ResourceBarrier(&[transition(&t, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_RENDER_TARGET)]);
            }
            l.Close().unwrap();
        }
    };
    let time = |rig: &mut Rig, lists: &[ID3D12GraphicsCommandList]| -> f64 {
        let raw: Vec<Option<ID3D12CommandList>> = lists.iter().map(|l| Some(l.cast::<ID3D12CommandList>().unwrap())).collect();
        let mut one = |rig: &mut Rig| {
            rig.value += 1;
            // SAFETY: closed lists of this device; the event waits for the fence.
            unsafe {
                let event = CreateEventW(None, false, false, None).unwrap();
                let began = Instant::now();
                rig.queue.ExecuteCommandLists(&raw);
                rig.queue.Signal(&rig.fence, rig.value).unwrap();
                rig.fence.SetEventOnCompletion(rig.value, event).unwrap();
                assert_eq!(WaitForSingleObject(event, 10_000), WAIT_OBJECT_0);
                let took = began.elapsed();
                let _ = CloseHandle(event);
                took
            }
        };
        one(rig);
        median((0..ROUNDS).map(|_| one(rig)).collect()).as_secs_f64() * 1e3
    };
    let mut keep = Vec::new();
    let (a, single) = rig.list();
    keep.push(a);
    record(&single, N, true, true);
    let mut many = Vec::new();
    for i in 0..N {
        let (a, l) = rig.list();
        keep.push(a);
        record(&l, 1, i == 0, i == N - 1);
        many.push(l);
    }
    // The same lists, each in an ExecuteCommandLists call of its own with a fence signal behind it (as the layer
    // sends a title's submissions), against all of them in one call; both behind a blocker list of ~7 ms of
    // full-screen fills, so that every call is on the queue before the card reaches it: the card's cost of a
    // submission boundary, not the CPU's of a call.
    let (blocker_alloc, blocker) = rig.list();
    // SAFETY: an open list; live heap, root signature, pipeline and texture.
    unsafe {
        blocker.SetDescriptorHeaps(&[Some(gpu.clone())]);
        blocker.SetComputeRootSignature(&root);
        blocker.SetComputeRootDescriptorTable(0, gpu.GetGPUDescriptorHandleForHeapStart());
        blocker.SetPipelineState(&pso);
        blocker.ResourceBarrier(&[transition(&t, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
        for _ in 0..32 {
            blocker.Dispatch(W as u32 / 8, H / 8, 1);
            blocker.ResourceBarrier(&[uav_barrier(&t)]);
        }
        blocker.ResourceBarrier(&[transition(&t, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_RENDER_TARGET)]);
        blocker.Close().unwrap();
    }
    keep.push(blocker_alloc);
    let calls = |rig: &mut Rig, mode: u8| -> f64 {
        let raw: Vec<ID3D12CommandList> = many.iter().map(|l| l.cast::<ID3D12CommandList>().unwrap()).collect();
        // SAFETY: closed lists of this device; the event waits for the fence.
        unsafe {
            let event = CreateEventW(None, false, false, None).unwrap();
            let began = Instant::now();
            rig.queue.ExecuteCommandLists(&[Some(blocker.cast().unwrap())]);
            rig.value += 1;
            rig.queue.Signal(&rig.fence, rig.value).unwrap();
            if mode > 0 {
                for l in &raw {
                    rig.queue.ExecuteCommandLists(&[Some(l.clone())]);
                    if mode == 2 {
                        rig.value += 1;
                        rig.queue.Signal(&rig.fence, rig.value).unwrap();
                    }
                }
                rig.value += 1;
                rig.queue.Signal(&rig.fence, rig.value).unwrap();
            } else {
                let all: Vec<Option<ID3D12CommandList>> = raw.iter().cloned().map(Some).collect();
                rig.queue.ExecuteCommandLists(&all);
                rig.value += 1;
                rig.queue.Signal(&rig.fence, rig.value).unwrap();
            }
            let queued = began.elapsed();
            rig.fence.SetEventOnCompletion(rig.value, event).unwrap();
            assert_eq!(WaitForSingleObject(event, 10_000), WAIT_OBJECT_0);
            let took = began.elapsed();
            let _ = CloseHandle(event);
            if mode > 0 && queued.as_secs_f64() * 1e3 > 5.0 {
                eprintln!("  (the calls took {:.2} ms to queue: the card may have caught up)", queued.as_secs_f64() * 1e3);
            }
            took.as_secs_f64() * 1e3
        }
    };
    calls(&mut rig, 2);
    for _ in 0..3 {
        let one_list = time(&mut rig, std::slice::from_ref(&single));
        let lists = time(&mut rig, &many);
        let mut med = |mode: u8| {
            let mut v: Vec<f64> = (0..ROUNDS).map(|_| calls(&mut rig, mode)).collect();
            v.sort_by(f64::total_cmp);
            v[ROUNDS / 2]
        };
        let (joined, bare, each) = (med(0), med(1), med(2));
        eprintln!(
            "  behind a blocker: {N} lists in one call {joined:.3} ms, a call each {bare:.3} ms ({:.2} us a call), a call and a fence signal each {each:.3} ms ({:.2} us a call)",
            (bare - joined) * 1e3 / N as f64,
            (each - joined) * 1e3 / N as f64
        );
        eprintln!(
            "  {N} dispatches: one list {one_list:.3} ms, one a list {lists:.3} ms: {:.2} us a boundary",
            (lists - one_list) * 1e3 / (N - 1) as f64
        );
    }
}
