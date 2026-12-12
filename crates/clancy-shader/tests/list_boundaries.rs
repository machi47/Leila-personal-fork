//! What a command-list boundary costs the card: the same dispatches, with the same barriers, run
//! as one list or split over many lists of one `ExecuteCommandLists` (as the title's ~208 lists a
//! frame reach the host, one host list per title list), timed by two timestamps only (the first
//! list's start, the last list's end), on this machine's card.
//!
//! Needs DXC (`DXC`) and a D3D12 card:
//! `cargo test --release -p clancy-shader --features host --test list_boundaries -- --ignored --nocapture`
#![cfg(all(windows, feature = "host"))]

use clancy_shader::emit::host::Host;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

const SOURCE: &str = r#"
#define RS "RootConstants(num32BitConstants=2, b0), UAV(u0)"
cbuffer C : register(b0) { uint seed; uint iters; }
RWByteAddressBuffer result : register(u0);
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void main(uint id : SV_DispatchThreadID) {
    float x = asfloat((id ^ seed) & 0x3FFFFFFF);
    for (uint i = 0; i < iters; i++) {
        x = mad(x, 0.999f, 0.5f);
    }
    result.Store((id & 0xFFFF) * 4, asuint(x));
}
"#;

/// Dispatches in all, and a UAV barrier after every `BARRIER_EVERY` of them (the title's frame
/// has ~6,000 draws and dispatches and ~940 barriers).
const DISPATCHES: u32 = 3072;
const BARRIER_EVERY: u32 = 4;

struct Card {
    device: ID3D12Device,
    queue: ID3D12CommandQueue,
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
    uav: ID3D12Resource,
    stamps: ID3D12QueryHeap,
    readback: ID3D12Resource,
    fence: ID3D12Fence,
    fenced: u64,
    frequency: u64,
}

fn compile() -> Vec<u8> {
    let dxc = std::env::var("DXC").expect("DXC: a dxc.exe");
    let dir = std::env::temp_dir().join(format!("clancy-lists-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (src, out) = (dir.join("l.hlsl"), dir.join("l.cso"));
    std::fs::write(&src, SOURCE).unwrap();
    let made = std::process::Command::new(&dxc)
        .args(["-T", "cs_6_0", "-E", "main", "-O3", "-Fo"])
        .arg(&out)
        .arg(&src)
        .output()
        .unwrap();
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

impl Card {
    fn new() -> Card {
        let blob = compile();
        let host = Host::new().unwrap();
        let device = host.device.clone();
        // SAFETY: plain D3D12 object creation from initialized descriptions.
        unsafe {
            let root: ID3D12RootSignature = device.CreateRootSignature(0, &blob).unwrap();
            let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::ManuallyDrop::new(Some(root.clone())),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: blob.as_ptr().cast(), BytecodeLength: blob.len() },
                ..Default::default()
            };
            let pso: ID3D12PipelineState = device.CreateComputePipelineState(&desc).unwrap();
            let _ = std::mem::ManuallyDrop::into_inner(desc.pRootSignature);
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                .unwrap();
            let uav = buffer(&device, D3D12_HEAP_TYPE_DEFAULT, 1 << 18, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
            let readback = buffer(&device, D3D12_HEAP_TYPE_READBACK, 16, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_FLAG_NONE);
            let mut stamps: Option<ID3D12QueryHeap> = None;
            device
                .CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 }, &mut stamps)
                .unwrap();
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            let frequency = queue.GetTimestampFrequency().unwrap();
            Card { device, queue, root, pso, uav, stamps: stamps.unwrap(), readback, fence, fenced: 0, frequency }
        }
    }

    /// The dispatches recorded over `lists` lists (as even as they divide), the first timestamp at
    /// the first list's start, the second at the last list's end.
    fn record(&self, lists: u32, iters: u32) -> Vec<(ID3D12CommandAllocator, ID3D12GraphicsCommandList)> {
        let per = DISPATCHES / lists;
        let mut out = Vec::new();
        // SAFETY: recording into lists this function made; the resources outlive every run.
        unsafe {
            for l in 0..lists {
                let allocator: ID3D12CommandAllocator = self.device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
                let list: ID3D12GraphicsCommandList =
                    self.device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, &self.pso).unwrap();
                if l == 0 {
                    list.EndQuery(&self.stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0);
                }
                list.SetComputeRootSignature(&self.root);
                list.SetComputeRootUnorderedAccessView(1, self.uav.GetGPUVirtualAddress());
                list.SetComputeRoot32BitConstant(0, iters, 1);
                for k in 0..per {
                    let n = l * per + k;
                    list.SetComputeRoot32BitConstant(0, n, 0);
                    list.Dispatch(256, 1, 1);
                    if (n + 1) % BARRIER_EVERY == 0 {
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
                if l == lists - 1 {
                    list.EndQuery(&self.stamps, D3D12_QUERY_TYPE_TIMESTAMP, 1);
                    list.ResolveQueryData(&self.stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &self.readback, 0);
                }
                list.Close().unwrap();
                out.push((allocator, list));
            }
        }
        out
    }

    /// One run of `lists` sent in `calls` ExecuteCommandLists calls: the card's time in ms.
    fn run(&mut self, lists: &[(ID3D12CommandAllocator, ID3D12GraphicsCommandList)], calls: usize) -> f64 {
        let all: Vec<Option<ID3D12CommandList>> = lists.iter().map(|(_, l)| Some(l.cast().unwrap())).collect();
        let chunk = all.len().div_ceil(calls);
        // SAFETY: closed lists whose resources live in `self`; waited for by the fence below.
        unsafe {
            for part in all.chunks(chunk) {
                self.queue.ExecuteCommandLists(part);
            }
            self.fenced += 1;
            self.queue.Signal(&self.fence, self.fenced).unwrap();
            let start = std::time::Instant::now();
            while self.fence.GetCompletedValue() < self.fenced {
                assert!(start.elapsed().as_secs() < 60, "the GPU did not finish");
                std::thread::yield_now();
            }
            let mut p = std::ptr::null_mut();
            self.readback.Map(0, None, Some(&mut p)).unwrap();
            let t = std::slice::from_raw_parts(p.cast::<u64>(), 2);
            let ms = (t[1].wrapping_sub(t[0])) as f64 * 1000.0 / self.frequency as f64;
            self.readback.Unmap(0, None);
            ms
        }
    }
}

/// Reports the card's time per list boundary; asserts nothing (a measurement).
#[test]
#[ignore = "needs a D3D12 card and DXC"]
fn list_boundaries_cost() {
    let mut card = Card::new();
    for iters in [16u32, 256] {
        let mut base = None;
        for (lists, calls) in [(1u32, 1usize), (24, 1), (192, 1), (192, 8), (768, 1)] {
            let recorded = card.record(lists, iters);
            card.run(&recorded, calls);
            let mut times: Vec<f64> = (0..9).map(|_| card.run(&recorded, calls)).collect();
            times.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let median = times[times.len() / 2];
            let base_ms = *base.get_or_insert(median);
            let per = if lists > 1 { (median - base_ms) * 1000.0 / f64::from(lists - 1) } else { 0.0 };
            println!(
                "iters {iters:4}: {DISPATCHES} dispatches in {lists:4} lists, {calls} calls: median {median:7.3} ms (min {:7.3}, max {:7.3}); {per:6.2} us a boundary over one list",
                times[0],
                times[times.len() - 1]
            );
        }
    }
}
