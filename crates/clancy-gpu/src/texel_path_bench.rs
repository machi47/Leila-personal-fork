//! A measurement, not a test of behaviour: how fast the card moves texels
//! through its texture path (image loads, gathers and stores of a typed
//! texture) against its plain buffer path (raw loads and stores, the texels
//! laid out by the program: rows, or 8x8 blocks), at 3840x2160 with the
//! formats of the title's full-size targets.
//!
//! The title's heavy per-pixel passes keep the texture units ~90 % busy
//! (`CLANCY_GPA` runs g2/g3) while reading far below the card's memory
//! bandwidth; their texture lanes run at 2-3.5 a clock a compute unit by the
//! census of their programs. If the buffer path moves the same texels at a
//! higher rate, targets that only compute programs read and write can be laid
//! out by us and reached through it.
//!
//! Each case: 20 dispatches of 480x270 groups of 8x8 in one list (no barriers
//! between: a rate, not a latency), timed by its fence against an empty list,
//! the median of several rounds. Kernels: `texel_path_bench.hlsl`.
//!
//! `cargo test -p clancy-gpu --release texel_path -- --ignored --nocapture`
//! (DXC: the compiler, as for the build).

use std::path::PathBuf;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::Interface;

pub(crate) struct Rig {
    pub(crate) device: ID3D12Device,
    pub(crate) queue: ID3D12CommandQueue,
    fence: ID3D12Fence,
    value: u64,
}

impl Rig {
    pub(crate) fn new() -> Self {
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

    pub(crate) fn run(&mut self, list: &ID3D12GraphicsCommandList) -> Duration {
        let raw = [Some(list.cast::<ID3D12CommandList>().unwrap())];
        self.value += 1;
        // SAFETY: a closed list of this device; the event waits for the fence.
        unsafe {
            let event = CreateEventW(None, false, false, None).unwrap();
            let began = Instant::now();
            self.queue.ExecuteCommandLists(&raw);
            self.queue.Signal(&self.fence, self.value).unwrap();
            self.fence.SetEventOnCompletion(self.value, event).unwrap();
            assert_eq!(WaitForSingleObject(event, 20_000), WAIT_OBJECT_0);
            let took = began.elapsed();
            let _ = CloseHandle(event);
            took
        }
    }

    pub(crate) fn list(&self) -> (ID3D12CommandAllocator, ID3D12GraphicsCommandList) {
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

const W: u32 = 3840;
const H: u32 = 2160;

/// The kernel of `fmt` and `kind`, compiled by DXC.
pub(crate) fn kernel(fmt: u32, kind: u32) -> Vec<u8> {
    let dxc = std::env::var_os("DXC").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("dxc.exe"));
    let src = concat!(env!("CARGO_MANIFEST_DIR"), "/src/texel_path_bench.hlsl");
    let out = std::env::temp_dir().join(format!("clancy-texel-path-{fmt}-{kind}.cso"));
    let status = std::process::Command::new(dxc)
        .args(["-T", "cs_6_6", "-E", "main", "-O3"])
        .arg("-D")
        .arg(format!("FMT={fmt}"))
        .arg("-D")
        .arg(format!("KIND={kind}"))
        .arg("-Fo")
        .arg(&out)
        .arg(src)
        .status()
        .expect("DXC runs");
    assert!(status.success(), "DXC compiles FMT={fmt} KIND={kind}");
    let bytes = std::fs::read(&out).unwrap();
    let _ = std::fs::remove_file(&out);
    bytes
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

pub(crate) fn uav_barrier() -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: std::mem::ManuallyDrop::new(None) }),
        },
    }
}

pub(crate) fn committed(device: &ID3D12Device, desc: &D3D12_RESOURCE_DESC) -> ID3D12Resource {
    let props = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let mut out: Option<ID3D12Resource> = None;
    // SAFETY: a plain creation on this device.
    unsafe {
        device
            .CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, desc, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, None, &mut out)
            .unwrap();
    }
    out.unwrap()
}

pub(crate) fn buffer_desc(bytes: u64) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: bytes,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_UNKNOWN,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    }
}

pub(crate) fn raw_uav(bytes: u64) -> D3D12_UNORDERED_ACCESS_VIEW_DESC {
    D3D12_UNORDERED_ACCESS_VIEW_DESC {
        Format: DXGI_FORMAT_R32_TYPELESS,
        ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
        Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
            Buffer: D3D12_BUFFER_UAV {
                FirstElement: 0,
                NumElements: (bytes / 4) as u32,
                StructureByteStride: 0,
                CounterOffsetInBytes: 0,
                Flags: D3D12_BUFFER_UAV_FLAG_RAW,
            },
        },
    }
}

#[test]
#[ignore = "a measurement on the hardware D3D12 adapter"]
fn texel_path_rates_at_full_screen() {
    let mut rig = Rig::new();
    const N: u32 = 20;
    const ROUNDS: usize = 7;
    let formats = [
        (0u32, DXGI_FORMAT_R32_UINT, 4u64, "R32_UINT"),
        (1, DXGI_FORMAT_R16G16B16A16_FLOAT, 8, "R16G16B16A16_FLOAT"),
        (2, DXGI_FORMAT_R32G32B32A32_UINT, 16, "R32G32B32A32_UINT"),
        (3, DXGI_FORMAT_R8G8B8A8_UNORM, 4, "R8G8B8A8_UNORM"),
    ];
    let names = [
        (0u32, "texture load (SRV)"),
        (1, "texture load (UAV)"),
        (2, "gather4 red x4"),
        (3, "buffer load, rows"),
        (4, "buffer load, 8x8 blocks"),
        (10, "texture store"),
        (11, "buffer store, rows"),
        (12, "buffer store, 8x8 blocks"),
    ];
    // SAFETY: descriptor heap of this device.
    let heap: ID3D12DescriptorHeap = unsafe {
        rig.device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: 5,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                ..Default::default()
            })
            .unwrap()
    };
    // SAFETY: plain queries of this device and heap.
    let (step, start) = unsafe {
        (
            rig.device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize,
            heap.GetCPUDescriptorHandleForHeapStart(),
        )
    };
    let slot = |i: usize| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: start.ptr + i * step };
    let empty = {
        let (a, l) = rig.list();
        // SAFETY: an open list.
        unsafe { l.Close().unwrap() };
        (a, l)
    };
    rig.run(&empty.1);
    let base = median((0..ROUNDS).map(|_| rig.run(&empty.1)).collect());
    let out = committed(&rig.device, &buffer_desc(256));
    // SAFETY: a view of a live buffer into our heap.
    unsafe { rig.device.CreateUnorderedAccessView(&out, None, Some(&raw_uav(256)), slot(2)) };
    eprintln!("an empty list: {:.3} ms; per dispatch of 3840x2160 threads, {N} a list:", base.as_secs_f64() * 1e3);
    for (fmt, format, bytes, fname) in formats {
        let tex = committed(
            &rig.device,
            &D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: W as u64,
                Height: H,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
                Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                ..Default::default()
            },
        );
        let size = W as u64 * H as u64 * bytes;
        let buf = committed(&rig.device, &buffer_desc(size));
        // SAFETY: views of live resources into our heap.
        unsafe {
            rig.device.CreateShaderResourceView(&tex, None, slot(0));
            rig.device.CreateUnorderedAccessView(&tex, None, None, slot(3));
            rig.device.CreateUnorderedAccessView(&buf, None, Some(&raw_uav(size)), slot(4));
        }
        let mut pipes = Vec::new();
        for &(kind, kname) in &names {
            if kind == 2 && fmt != 0 {
                continue;
            }
            let code = kernel(fmt, kind);
            // SAFETY: the kernel carries its root signature; it lives through the calls.
            let (rs, pso) = unsafe {
                let rs: ID3D12RootSignature = rig.device.CreateRootSignature(0, &code).unwrap();
                let pso: ID3D12PipelineState = rig
                    .device
                    .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                        pRootSignature: std::mem::ManuallyDrop::new(Some(rs.clone())),
                        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                        ..Default::default()
                    })
                    .unwrap();
                (rs, pso)
            };
            pipes.push((kind, kname, rs, pso));
        }
        let record = |l: &ID3D12GraphicsCommandList, rs: &ID3D12RootSignature, pso: &ID3D12PipelineState, kind: u32, n: u32| {
            let srv = kind == 0 || kind == 2;
            // SAFETY: an open list; live heap, signature, pipeline and resources.
            unsafe {
                l.SetDescriptorHeaps(&[Some(heap.clone())]);
                l.SetComputeRootSignature(rs);
                l.SetComputeRoot32BitConstants(0, 4, [W, H, 0x1234_5679u32, 0].as_ptr().cast(), 0);
                l.SetPipelineState(pso);
                if srv {
                    l.ResourceBarrier(&[transition(
                        &tex,
                        D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                        D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                    )]);
                }
                for _ in 0..n {
                    l.Dispatch(W / 8, H / 8, 1);
                }
                if srv {
                    l.ResourceBarrier(&[transition(
                        &tex,
                        D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                        D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    )]);
                }
                l.ResourceBarrier(&[uav_barrier()]);
            }
        };
        // Fill the texture and the buffer with noise (so compression gains nothing).
        {
            let (_a, l) = rig.list();
            for (kind, _, rs, pso) in &pipes {
                if *kind == 10 || *kind == 11 {
                    record(&l, rs, pso, *kind, 1);
                }
            }
            // SAFETY: an open list.
            unsafe { l.Close().unwrap() };
            rig.run(&l);
        }
        for (kind, kname, rs, pso) in &pipes {
            let (_a, l) = rig.list();
            record(&l, rs, pso, *kind, N);
            // SAFETY: an open list.
            unsafe { l.Close().unwrap() };
            rig.run(&l);
            let took = median((0..ROUNDS).map(|_| rig.run(&l)).collect());
            let per = (took.as_secs_f64() - base.as_secs_f64()) / N as f64;
            let lanes = W as f64 * H as f64 * if *kind < 10 { 16.0 } else { 1.0 };
            let per_clock_cu = lanes / (per * 2.5e9 * 84.0);
            eprintln!(
                "  {fname:20} {kname:26} {:.4} ms  {:6.1} G texels/s  {per_clock_cu:5.2} a clock a CU at 2.5 GHz",
                per * 1e3,
                lanes / per / 1e9
            );
        }
    }
}
