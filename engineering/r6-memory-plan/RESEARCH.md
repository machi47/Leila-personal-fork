# Research supporting the R6 memory implementation

Read 9 December 2026. These sources explain implementation choices in [README.md](README.md). Microsoft specifications define API behavior; AMD guidance describes the relevant hardware tradeoffs. The two papers provide policy ideas, not RX 7900 XT timing predictions. Read the section needed for the current code change; the implementation does not need another literature-search phase.

## RAM and VRAM roles on this discrete-GPU PC

Microsoft's [GPU Upload Heaps specification](https://microsoft.github.io/DirectX-Specs/d3d/D3D12GPUUploadHeaps.html) gives these non-UMA mappings:

| Heap | Pool | CPU access property |
|---|---|---|
| DEFAULT | Local/L1 | Not directly CPU accessible |
| UPLOAD | System/L0 | Write combine |
| READBACK | System/L0 | Write back |
| GPU_UPLOAD | Local/L1 | Write combine |

GPU_UPLOAD support is an actual capability query, and its allocation consumes the local memory budget. CPU visibility does not make it cacheable system RAM. Leila already queries OPTIONS16 and has factories for these paths; adding a new heap type is not the missing implementation.

The proposed access policy is:

| Work | Preferred starting representation | Relevant Leila code |
|---|---|---|
| CPU comparisons, dirty tracking, before-images, merges | Cached RAM; preserve authoritative versions | `CardCpu`, `buffer_sides`, `safecopy` |
| Repeated GPU reads/writes | One qualified local backing per compatible physical run | `lookup_buffer`, `Card`, `inplace` |
| CPU-produced sequential upload, GPU consumption | Write-only GPU_UPLOAD or existing upload/copy route | `mapped_card_buffer`, upload preparation |
| CPU consumption of a newer GPU result | Completed readback into cached CPU storage | `relay_card_back`, `gpu_owned` |
| GPU consumer through another title alias | Reuse the same GPU backing/version | M10 view/backing boundary |

These are starting policies, not universal allocation rules. A resource's reuse, actual CPU access, available budget and transfer dependencies determine the choice.

## Primary implementation references

### AMD: Effective Use of D3D12_HEAP_TYPE_GPU_UPLOAD

[Article](https://gpuopen.com/learn/using-d3d12-heap-type-gpu-upload/).

AMD recommends sequential writes from normal RAM and warns that CPU reads of GPU_UPLOAD are extremely slow. The practical change is a separate readable mirror and write-only upload destination. It is not enough to change a Map hint or enable ReBAR. This directly applies to mapped-window snapshot/landing paths identified in the source map.

### Microsoft: ID3D12Resource::Map

[API documentation](https://learn.microsoft.com/en-us/windows/win32/api/d3d12/nf-d3d12-id3d12resource-map).

Mapped write-combined pointers have different ordering/atomic guarantees from ordinary CPU memory. A mapping supplies an address; GPU synchronization still needs fences. CPU atomics in a registry cannot prove a GPU writer completed. A zero read range describes intended write-only use to the API/tools, not a measured performance improvement by itself.

### Microsoft: Read back data via a buffer

[Readback documentation](https://learn.microsoft.com/en-us/windows/win32/direct3d12/readback-data-using-heaps).

The GPU-to-CPU path uses a READBACK buffer, copy, completion fence and subsequent CPU access. Map itself does not synchronize. Reuse Leila's relay/readback infrastructure and attach the content version to completion. A GPU-only alias consumer should not trigger this CPU visibility operation.

### Microsoft: Fence-Based Resource Management

[Lifetime example](https://learn.microsoft.com/en-us/windows/win32/direct3d12/fence-based-resource-management).

Fence progress determines when upload-ring storage can be reused. Apply that lifetime principle to backing versions and readback buffers: deleting a title-view entry or dropping a registry weak reference does not establish that the GPU has finished using the bytes.

### Microsoft: Multi-engine synchronization

[Queue synchronization documentation](https://learn.microsoft.com/en-us/windows/win32/direct3d12/user-mode-heap-synchronization).

Its producer/copy/render examples use queue fence waits to establish dependencies. Transfers can run before a consumer requires them, with buffering preventing premature reuse. Resource state transitions and cross-queue execution ordering have distinct jobs. For Leila, store queue-qualified producer/readback dependencies rather than treating all fence values as one comparable integer.

### AMD: RDNA Performance Guide

[Guide](https://gpuopen.com/learn/rdna-performance-guide/), especially Memory, Asynchronous compute and Copying.

The guide favors stable suballocated memory and cautions against high-traffic sparse resources. It also describes pipelined graphics/compute overlap on one queue and conditional direct consumption of upload memory. This supports regular canonical buffers and dependency-aware scheduling; it does not make sparse UAVs or a second compute queue the automatic next step. Preserve legal resource states and unknown-access dependencies.

### AMD: Concurrent execution with asynchronous queues

[Article](https://gpuopen.com/learn/concurrent-execution-asynchronous-queues/).

Queues that immediately wait for each other expose little overlap. Independent work and buffering create useful scheduling freedom; concurrent tasks still share hardware resources. This older GCN article supplies dependency principles, while the RDNA guide above is the closer hardware reference. Apply the principle to the existing relay queue before adding another queue.

### AMD D3D12 Memory Allocator: Optimal resource allocation

[Documentation](https://gpuopen-librariesandsdks.github.io/D3D12MemoryAllocator/html/optimal_allocation.html).

Installed memory capacity and the current application budget differ. Overcommitment can cause allocation delays/failure or background migration. Use Leila's existing local/nonlocal budget queries and admission mechanisms. Adopting another allocator package is unnecessary merely to obtain numbers already available in `video_memory_groups`.

## Original research worth carrying forward

### Li et al., ASPLOS 2019: A Framework for Memory Oversubscription Management in Graphics Processing Units

[Author-hosted paper](https://rausavar.github.io/pubs/li_asplos19_final.pdf) · [DOI](https://doi.org/10.1145/3297858.3304044).

The ETC framework distinguishes regular streaming, reuse across kernels and irregular working sets, combining eviction, throttling and compression accordingly. The useful lesson for this runtime is to base residency on access/reuse and valid content ownership, rather than one policy for all pages. Its systems and hardware proposals differ from Windows D3D12; its numerical speedups are not predictions for this game. It does not prove current Leila oversubscription is the dominant bottleneck.

### Czarnul, FedCSIS 2018: Benchmarking overlapping communication and computations with multiple streams for modern GPUs

[Official proceeding](https://annals-csis.org/Volume_17/drp/17.html) · [Paper](https://annals-csis.org/Volume_17/drp/pdf/17.pdf) · [DOI](https://doi.org/10.15439/2018F17).

The experiments vary CUDA stream count and computation/transfer balance on four NVIDIA GPUs. Their relevance is the dependence of useful overlap on independent work, batch sizes and transfer cost. Do not transplant their stream counts or speedups to an RX 7900 XT. Leila should apply the scheduling principle to its real dependency graph and API constraints.

## Timing model and existing measurement

For a proposed transfer, consider bytes divided by the *measured effective rate*, plus preparation and required synchronization. A bulk memcpy rate does not describe fine-grained dependent CPU reads. Count actual crossings and reuse, not only a resource's allocation size.

For scheduling, each operation becomes ready after its required producers and its chosen queue are available. A change improves the frame when it shortens the path leading to frame completion or frees a contended resource on that path. CPU preparation, GPU copy duration, barrier drain and queue idle cannot simply be added from unrelated runs.

Leila already has the ignored hardware test `host::bus::shader_reads_and_stores_by_where_a_buffer_lies` in `crates/leila-gpu/src/host/bus.rs`. It compares L0 write-back, VRAM and GPU_UPLOAD paths, including CPU copy rates. It measures bulk throughput, not cache-line latency or game FPS. Reuse it only if the implementation reaches a placement tradeoff requiring machine-specific rates; do not make it a prerequisite for alias ownership work.

No measured CPU-to-VRAM read latency, negotiated PCIe bandwidth, or 5–10 FPS gain is asserted by this packet.
