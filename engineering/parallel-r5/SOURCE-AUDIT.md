# Source findings that justify this campaign

Checked 7 December 2026 against fork ab1c98144a06a684cceb48fa603e9a0bfddbf852, prepared engine tree b0823df7f44df05c771124b520a733542162b979. This is source evidence and a delegation plan, not implementation of round 5 or measured game performance.

## New upstream release

The GitHub latest-release API and v1.2.3 tag resolve to eb85fe362f24b4c7379e20e68ad657e33910d0b6, published 2026-12-07T04:27:31Z. The release targets NVIDIA/Windows and says AMD remains on v1.2.1 pending new builds. Its notes name relevant audio, async and descriptor changes. Some equivalent Leila mechanisms are already implemented; a release-note checklist is insufficient.

Sources: https://github.com/larpcity/larp/releases/tag/v1.2.3 ; https://api.github.com/repos/larpcity/larp/git/ref/tags/v1.2.3 .

## Exact remaining code boundaries

| Lane | Source finding | Implication / limit |
| --- | --- | --- |
| 01 | Complete producer-fed heap is absent; heap_twin is a GPU_UPLOAD/write-watch mechanism and host/upq is a bounce-copy mechanism. | A full new ownership path could avoid eligible repeated refresh/diff/copy work. It needs producer hooks, snapshot lifetime, backing and copy/consumer ordering together. |
| 02 | descriptor/host.rs Flip stores a raw heap address without HostHeap.id; NEW_PENDING and delayed closures also lack lifetime identity. Heap::drop clears some registries but not all deferred structures. | Reuse/late publication is a source hazard requiring deterministic reproduction; not a diagnosed cause of this user's crash. Generation-qualified jobs and retirement prevent stale work. |
| 03 | emit/bitcode.rs has no Half type; Lower::packed16 uses half→f32→half expansion. | An exact eligible native-half path targets GPU instruction work, unlike previous compiler-analysis improvements. Native-half semantics/capabilities must be proved, not assumed. |
| 04 | Files::read_at is synchronous; its overlapped mode waits GetOverlappedResult. work() retains a worker through source read/decode/landing. | Owned completion-driven reads can avoid decoder workers waiting for disk. Existing native bridge is synchronous and stays fallback until separately redesigned. |
| 05 | audio::save_carry writes 522/1,034 bytes for mono/stereo to word-8 overlap storage, while heap_bytes checks the containing allocation. XAsync admission/result ownership has separate transitions. | The small-buffer carry is a concrete corruption risk; async linearization needs focused tests. Neither proves the observed cutscene crash cause. |

LARP PR 722 explains the host carry/16-byte marker approach and merged as 29ba7abf82bbf37dc6797fbd1c85cd5e14c0f7b8: https://github.com/larpcity/larp/pull/722 . It depends on a different context-locking design, so it requires adaptation. Existing Leila already protects several cases described by PR1742; do not replace it wholesale.

## Corrections that matter to the full heap port

At both prior-art pins 2d63cd79f312485381d2c45364ac6eadfc1e4515 and 0b5e87d5934daf5894eece85d96cf49dcaa04abd, crates/larp-game/src/hooks.rs::FrameHeapGlobals explicitly says written_back=[1,2,3], cards=[4], and heap5 is CPU instance lists. apps/larp/src/heap_events.rs::view_finished publishes those lists. Historical prose saying GPU heaps4/5 should be excluded is incorrect for these tables.

Sources: https://github.com/larpcity/larp/blob/0b5e87d5934daf5894eece85d96cf49dcaa04abd/crates/larp-game/src/hooks.rs ; https://github.com/larpcity/larp/blob/0b5e87d5934daf5894eece85d96cf49dcaa04abd/apps/larp/src/heap_events.rs .

Upstream Shadow::on_element describes overlapping placed buffers for 12-byte typed views and explicitly omits aliasing barriers within a submission. no_upload_memory warns and drops an announcement. Neither shortcut is accepted by the campaign contract. Use legal transitions/typed binding or an explicit conservative fallback; never lose an announced update silently.

Sources: https://github.com/larpcity/larp/blob/0b5e87d5934daf5894eece85d96cf49dcaa04abd/crates/larp-gpu/src/shadow.rs ; https://github.com/larpcity/larp/blob/0b5e87d5934daf5894eece85d96cf49dcaa04abd/crates/larp-gpu/src/heapfeed.rs ; https://learn.microsoft.com/en-us/windows/win32/direct3d12/user-mode-heap-synchronization .

## Already implemented; do not count again

Generation-qualified physical aliases, inline single-view entries, allocation-free streaming publication, one-block guard improvement, bounded storage bypass/cancellation/decode reuse, compiler BDD/worklist/convergence improvements and bounded ready graphics PSO retention were shipped in round4. Leila also already has texture pools, sparse buffers, SIMD shadow comparison, descriptor stripes, normal atomic slot retirement, memory-cache cleanup and compiler-work sharing. Read exact code before claiming a new fix.

## Deferred independent opportunity

GPU texture detiling remains a substantial later packet: texture::Staging GPU paths exclude the CPU immutable/selective refresh path, use mutable input and a submission atomic, and dispatch full jobs. Correct optimization would require versioned immutable input/output ownership, selected job coverage, remap/discard/fence tests and native output parity. It is deliberately not assigned concurrently with the large heap/descriptor changes in this campaign, to avoid adding another shared submission/memory owner. This is deferred scope, not a claim that the opportunity is exhausted.
