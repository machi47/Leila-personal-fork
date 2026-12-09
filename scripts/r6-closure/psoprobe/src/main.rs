//! Cached pipeline probe: does the AMD driver's cached PSO blob hold editable machine code?
//! usage: psoprobe SHADER.dxil OUT.blob [PATCHED.blob]
//! Builds a compute PSO from the DXIL (embedded root signature: one root UAV), writes GetCachedBlob to OUT.blob,
//! dispatches one group of 64 and prints the first words. With PATCHED.blob it also builds a PSO from that cached
//! blob, prints the result code, dispatches it and prints its words.
use windows::core::Interface;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Threading::*;

fn buffer(device: &ID3D12Device, heap: D3D12_HEAP_TYPE, size: u64, flags: D3D12_RESOURCE_FLAGS, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
    let props = D3D12_HEAP_PROPERTIES { Type: heap, ..Default::default() };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_UNKNOWN,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: flags,
        Alignment: 0,
    };
    let mut r: Option<ID3D12Resource> = None;
    unsafe { device.CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut r) }.expect("buffer");
    r.unwrap()
}

struct Gpu {
    device: ID3D12Device,
    queue: ID3D12CommandQueue,
    fence: ID3D12Fence,
    value: u64,
}

impl Gpu {
    fn run(&mut self, record: impl FnOnce(&ID3D12GraphicsCommandList)) {
        unsafe {
            let alloc: ID3D12CommandAllocator = self.device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
            let list: ID3D12GraphicsCommandList = self.device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None).unwrap();
            record(&list);
            list.Close().unwrap();
            self.queue.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
            self.value += 1;
            self.queue.Signal(&self.fence, self.value).unwrap();
            let event = CreateEventW(None, false, false, None).unwrap();
            self.fence.SetEventOnCompletion(self.value, event).unwrap();
            WaitForSingleObject(event, 10_000);
            let _ = CloseHandle(event);
        }
    }

    fn dispatch(&mut self, root: &ID3D12RootSignature, pso: &ID3D12PipelineState) -> Vec<u32> {
        let out = buffer(&self.device, D3D12_HEAP_TYPE_DEFAULT, 256, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COMMON);
        let back = buffer(&self.device, D3D12_HEAP_TYPE_READBACK, 256, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST);
        self.run(|l| unsafe {
            l.SetComputeRootSignature(root);
            l.SetPipelineState(pso);
            l.SetComputeRootUnorderedAccessView(0, out.GetGPUVirtualAddress());
            l.Dispatch(1, 1, 1);
        });
        self.run(|l| unsafe { l.CopyBufferRegion(&back, 0, &out, 0, 256) });
        let mut p = std::ptr::null_mut();
        unsafe { back.Map(0, None, Some(&mut p)).unwrap() };
        let words = unsafe { std::slice::from_raw_parts(p as *const u32, 4) }.to_vec();
        unsafe { back.Unmap(0, None) };
        words
    }
}

fn pso(device: &ID3D12Device, root: &ID3D12RootSignature, dxil: &[u8], cached: Option<&[u8]>) -> windows::core::Result<ID3D12PipelineState> {
    let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
        pRootSignature: std::mem::ManuallyDrop::new(Some(root.clone())),
        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: dxil.as_ptr() as _, BytecodeLength: dxil.len() },
        NodeMask: 0,
        CachedPSO: match cached {
            Some(c) => D3D12_CACHED_PIPELINE_STATE { pCachedBlob: c.as_ptr() as _, CachedBlobSizeInBytes: c.len() },
            None => D3D12_CACHED_PIPELINE_STATE::default(),
        },
        Flags: D3D12_PIPELINE_STATE_FLAG_NONE,
    };
    unsafe { device.CreateComputePipelineState(&desc) }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dxil = std::fs::read(&args[1]).expect("dxil");
    unsafe {
        let factory: IDXGIFactory6 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap();
        let adapter: IDXGIAdapter1 = factory.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE).unwrap();
        let d = adapter.GetDesc1().unwrap();
        println!("adapter: {}", String::from_utf16_lossy(&d.Description).trim_end_matches('\0'));
        let mut device: Option<ID3D12Device> = None;
        D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut device).unwrap();
        let device = device.unwrap();
        let root: ID3D12RootSignature = device.CreateRootSignature(0, &dxil).unwrap();
        let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() }).unwrap();
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        let mut gpu = Gpu { device: device.clone(), queue, fence, value: 0 };

        let p = pso(&device, &root, &dxil, None).unwrap();
        let blob = p.GetCachedBlob().unwrap();
        let bytes = std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize()).to_vec();
        std::fs::write(&args[2], &bytes).unwrap();
        println!("cached blob: {} bytes -> {}", bytes.len(), args[2]);
        println!("compiled: {:08x?}", gpu.dispatch(&root, &p));

        if let Some(path) = args.get(3) {
            let patched = std::fs::read(path).unwrap();
            match pso(&device, &root, &dxil, Some(&patched)) {
                Ok(p2) => println!("from cached blob: {:08x?}", gpu.dispatch(&root, &p2)),
                Err(e) => println!("cached blob refused: {e:?}"),
            }
        }
    }
}
