# CNF / Larp source comparison

Audit date: 6 December 2026, America/Denver. This is a source comparison and investigation plan, not a measured performance result or a claim that CNF's changes have been merged into this fork.

## Exact projects and versions

The name is real, but it identifies several related builds. The [CNF-Larp source mirror](https://git.gtahub.st/recklessfish/CNF-Larp) describes itself as a copy of CNF's published archive, maintained by someone other than CNF. The community repository formerly named `gamingwithhomie/larp` now resolves to [larpcity/larp](https://github.com/larpcity/larp). Its README identifies original source commit `1c2a608` and a preserved `stock-original` branch. Community changes must not all be attributed to the original CNF archive.

The [v1.2.1 release](https://github.com/larpcity/larp/releases/tag/v1.2.1) distinguishes these exact sources:

| Source | Pinned commit | Scope of this audit |
| --- | --- | --- |
| `v1.2.1` tag / Windows NVIDIA `main` | `2d63cd79f312485381d2c45364ac6eadfc1e4515` | Retrieved and inspected heap feed, title hooks, sparse buffers, texture allocator, submission path, shadow diffing, BVH and pipeline creation. |
| Windows AMD `amd-test` release | `0b5e87d5934daf5894eece85d96cf49dcaa04abd` | Retrieved shader lowering and pipeline creation; inspected selected AMD workarounds. This is not a complete audit of the AMD branch. |
| Linux / Proton release | `dbba3898dbe24d74efffc0f5b26edf83743c7896` | Identified from release metadata; not audited. |

The tag was independently resolved using GitHub's [tag reference API](https://api.github.com/repos/larpcity/larp/git/ref/tags/v1.2.1). The [main-to-AMD comparison](https://github.com/larpcity/larp/compare/2d63cd79f312485381d2c45364ac6eadfc1e4515...0b5e87d5934daf5894eece85d96cf49dcaa04abd) reports 72 additional commits. It leaves `heapfeed.rs`, `heap_events.rs`, `sparse.rs`, and `texheap.rs` unchanged; it changes other GPU, shader, pipeline and replacement-shader code. The AMD executable cannot be equated to the main tag.

Local inspection used reconstructed Leila engine commit `a8dd9677ea322c6b8759713eaa460432d47dad28`. The engine is reconstructed by this repository's `engine/patches/` sequence. No CNF runtime source was imported during this audit.

## Implemented overlap and architectural differences

The Leila paths below are relative to the reconstructed engine, not the launcher repository. “No matching implementation established” is deliberately narrower than proving that no equivalent behavior exists anywhere.

| Area | Verified Larp implementation | Verified Leila overlap | Remaining distinction |
| --- | --- | --- | --- |
| Graphics heap uploads | [heapfeed.rs][heapfeed] keeps one card buffer and feeds title-announced ranges, with copy-queue ordering. | `crates/leila-gpu/src/heap_twin.rs` offers an opt-in GPU-upload-heap twin using write-watch information. Shadow refresh also preserves sparse read intervals. | These use different write-discovery and synchronization contracts. Larp's title-event feed has not been ported. |
| Title integration | [heap_events.rs][heap-events] translates build-specific detoured function arguments into exact written byte ranges. The feed refuses operation until required hooks are installed. | Existing title hooks and write tracking exist; there is no corresponding `heap_events` feed module in the inspected tree. | Hook coverage, build matching and ownership must be established before replacing write-watch/refresh behavior. |
| Sparse geometry / RT memory | [sparse.rs][sparse] uses reserved buffers with held spans, 64 KiB tile mappings and fence-delayed retirement. | `pagebuf.rs`, `tiles.rs` and `alias_rt.rs` already use reserved resources/tile mapping. | Sparse memory is already present as a category. Larp's particular geometry/BVH ownership and queue policy is not established as equivalent. |
| Texture allocation | [texheap.rs][texheap] uses D3D12 Memory Allocator through a C++ shim, 64 MiB pools and separate small-alignment allocations. | `pool.rs` already has 64 MiB texture blocks, placed resources, separate small texture pools, memory-pressure handling and retirement. | No D3D12MA implementation was found. Replacing the allocator is not automatically a new pooling optimization. |
| Repeated submission uploads | [host.rs][host] deduplicates open buffer-object uploads by object identity across one submission. | `host.rs` already tracks bound/refreshed/written identities and exact refresh spans. | Leila does not expose the same `take_open_uses` / `object_written` path. Map equivalent ownership and content generations before adding another deduplication layer. |
| Shadow byte comparisons | [shadow.rs][shadow] has accelerated byte-difference work, also described by v1.1.9. | `shadow.rs::changed_runs_with` uses `leila_simd::memory::ByteKernels`; scalar/vector parity tests exist. | A claim that Leila still lacks vectorized shadow diffing would be wrong. Measure remaining copies/scans rather than counting another SIMD feature. |
| Pipeline creation / residency | [pipeline/make.rs][pipelines] persists identities of previously drawn graphics pipelines and selectively retains live PSOs with commit-headroom checks. | Pipeline disk caches, shared pending-work identity, priority/worker controls and driver-compiler guard already exist. | No corresponding `drawn-pipelines.txt` selective cross-run residency policy was found. Similar “keep” environment variable names in Leila can control workers rather than PSO residency. |
| AMD shader / driver handling | [AMD shader lowering][amd-lower] contains vendor-specific coherence/fence and pixel heap-index workarounds. [AMD pipeline creation][amd-pipelines] contains compiler-fault handling and a default worker cap. | `pipeline/guard.rs` already catches the supported AMD compiler fault case. Shader lowering has substantial existing wave/resource analysis. | A complete per-workaround mapping is still required. The presence of a compiler guard does not establish every AMD shader workaround. |
| Storage, shader arithmetic and refresh work | Larp release notes describe scratch reuse, fewer scans and other hot-path work. | This fork's documented changes include DirectStorage scratch/decode ownership, sparse refresh, texture row uploads, copy-plan reuse and exact shader arithmetic/BVH load reduction. | Overlapping goals do not imply identical source, identical coverage or additive speedups. See the existing phase 3/4 engineering notes and exact patches. |

## Compiler, storage and audio: focused source audit

This extension inspected the mechanisms named by release PRs #1769, #1549 and #1585 in the pinned release source, rather than assuming the PR description proves integration. The main-to-AMD diff leaves the inspected `structure.rs`, optimizer, DirectStorage, XMA, APU and DSP files unchanged. AMD changes `emit/lower.rs` and `emit/mod.rs`; its pinned versions still contain the lazy analysis, flat post-dominator and seeded-widen mechanisms described below.

| Component | Confirmed Larp mechanism | Leila source at the audited engine pin | Concrete remaining work or overlap |
| --- | --- | --- | --- |
| CPU shader translation: Boolean analysis | [structure.rs][structure] uses intrusive node-uniqueness buckets, a bounded direct-mapped ITE cache, set membership in `vars`, and change stamps to skip unchanged control-flow propagation. | `leila-shader/src/structure.rs` uses hash maps for uniqueness/ITE, repeated `Vec::contains` in `vars`, and full block passes in `paths`. Its ITE evaluator already uses an explicit work stack. | **Confirmed candidate:** remove quadratic membership scans and redundant fixed-point work. Preserve Leila's stack-safe evaluation, node limits and overflow behavior. These change translation cost, not the execution cost of an already cached shader. |
| CPU shader translation: control-flow analysis | [lower.rs][lower-main] uses lazy `whole_blocks`, memoized descriptor joins and flat post-dominator storage; [emit/mod.rs][emit-main] seeds widening from already discovered needs. | `leila-shader/src/emit/lower/analysis.rs::control_regions` allocates nested bitsets and clones a scratch bitset in its fixed-point loop. `lower.rs` calls all-lane analysis in multiple paths; `emit/mod.rs::widen` starts with an empty set. | **Confirmed candidate:** reusable flat storage and caching tied to an immutable analysis input. Leila's host-wide/group semantics differ; Larp's descriptor-join fields are not a drop-in patch. |
| DirectStorage scheduling | [dstorage.rs][dstorage] permits at most four fitting requests to bypass a blocked priority winner, then lets staging drain. Default worker counts also have physical-RAM tiers. | `leila-hle/src/modules/dstorage.rs` already has optional fitting-lane bypass (`LEILA_DSTORAGE_STAGING_NEXT`), pooled scratch, peak-capacity accounting and core-aware worker selection. No bypass counter or RAM-tier worker cap exists in that scheduler. | **Confirmed difference:** add a starvation bound if bypass is used; test queue fairness and progress. A RAM cap is not automatically useful here: Leila's shared-core policy already selects only four workers for 16 logical processors. |
| XMA voice decoding | [audio.rs][audio] retains PCM and encoded-frame scratch per voice and skips inactive slots through atomic state; [xma.rs][xma] supplies `read_frame_into` for reuse. | `leila-hle/src/modules/audio.rs::decode` allocates a PCM vector per frame and a flush vector; `leila-formats/src/xma.rs::read_frame` allocates encoded-frame storage. `Xma::pump` checks every voice under its mutex. | **Confirmed candidate:** retain voice-owned scratch and reuse encoded-frame storage. Add inactive-slot tracking only with correct enable/disable, drain/refill and wake ordering. Leila already caches transform/window tables and uses stack storage for normal IMDCT sizes. |
| Opus / APU conversion | [apu.rs][apu] retains connection-owned decode scratch, extends converter input directly and drains output without collecting another vector. | `leila-hle/src/modules/apu.rs::convert` allocates decode/intermediate/output vectors; its direct Opus path also allocates decode storage. | **Confirmed candidate:** reuse scratch under the existing connection lock and remove intermediate copies. Preserve reset, pitch ramp, flush, channel layout, partial-frame and output-capacity semantics. |
| DSP convolution | [dsp.rs][dsp] stores separate real/imaginary arrays, cached FFT tables and reusable FFT work buffers. | `leila-hle/src/modules/dsp/convolve.rs` already has split arrays, cached FFT plans, retained convolution history, silence handling and explicit `leila_simd::float::FloatKernels`. Its temporary transforms use stack arrays. | **Substantial overlap.** No missing “vectorize DSP” feature was established. Replacing stack scratch with persistent buffers is only a candidate if measurement shows a meaningful remaining cost. |

### Priorities for these components

1. **First compiler experiment:** replace `vars` linear membership checks and the repeated bitset allocations, then measure complete translation of the same captured shaders. Check translated bytes and resource/wave semantics, including malformed inputs and deep control flow. Evaluate dirty propagation and alternative BDD caches separately; do not trade away Leila's explicit-stack evaluator. The Larp optimizer's `InstSet::remove` guard does not directly apply because Leila's optimizer does not use that table type.
2. **First storage experiment:** test bounded bypass under a sustained stream of small reads, cancellation and completion barriers. Preserve this fork's existing scratch-lifetime accounting. Larp releases its staging reservation after decode but before its separate mip-landing phase; Leila's execution/ownership boundary differs. Copying the release point by name could reintroduce premature admission while buffers remain live. See [phase3-dstorage.md](phase3-dstorage.md).
3. **First audio experiment:** introduce per-voice XMA and per-connection Opus scratch with sample-for-sample regression tests, packet-boundary/error cases and concurrent reset/disable tests. Then measure allocations, audio-worker time and underruns. These changes can reduce CPU work and audio hitches; no frame-rate effect on this user's route has been established.

No entire compiler, scheduler or audio subsystem was replaced in this audit. Other changes grouped into the cited PRs, such as BCPack/file-read tweaks, have not been audited here and are **unverified**. Component improvements overlap and cannot be added as independent FPS gains; cold compilation, streaming delays, audio deadlines and GPU frame time have different critical paths.

## What the public performance evidence actually establishes

The [v1.1.9 release](https://github.com/larpcity/larp/releases/tag/v1.1.9) reports a same-save/cache stationary-pan comparison on an RTX 3070 Ti 8 GB: median FPS 20.9 to 23.4, median frame time 47.7 to 42.6 ms and p99 present time 66.6 to 52.7 ms. Those are the maintainer's results, not an independently reproduced RX 7900 XT result. They support investigating its work; they do not establish an extra 30 FPS for this fork.

The [v1.2.1 release](https://github.com/larpcity/larp/releases/tag/v1.2.1) also reports that v1.2.0 regressed CPU shader translation substantially. Its v1.2.1 repair reduces a 1,110-shader slice from 11.73 to 7.04 seconds, still slower than the reported 3.65 seconds for v1.1.12. Its claim of bit-identical DXIL applies to that translation optimization; separate visual fixes intentionally change selected shaders. This demonstrates why a release's larger collection of optimizations cannot itself establish faster gameplay.

An upload fix mentioned in release notes is visible in pinned source, even though [PR 926](https://github.com/larpcity/larp/pull/926) was returned as closed without a GitHub merge record. Source inspection, rather than that PR status alone, establishes its presence.

## Highest-value next investigations

1. **Map the GPU-heavy workload to exact shaders and resources.** The supplied screenshots show long GPU-busy measurements and software RT. Confirm the counter's timing scope, then use captured original shaders, actual translated DXIL, queue timings and exact variants to rank the expensive passes. Compare the relevant AMD branch paths and replacement shaders against Leila's existing lowering. An improvement to CPU submission cannot by itself eliminate GPU execution that remains on the frame's critical path.

2. **Evaluate the title-event heap feed as a separate architectural experiment.** Start by inventorying Leila's existing title build hooks and matching every required Larp announcement category. The [title hook implementation][heap-events] covers write-back, frame flips, transient allocation/submission, material/record updates and other producer events. Hook installation must fail closed for an unknown build. Establish whether these events cover every relevant write, including writes from the compatibility layer itself.

   The [feed implementation][heapfeed] snapshots announced CPU bytes into owned upload memory immediately, preserves queue ordering, and excludes GPU-owned ranges. Its diagnostics explicitly distinguish missing announcements from later-frame writes and wide views that a shader never consumes. Required tests include concurrent title writers, GPU-owned bytes, delayed submission, later-frame overwrite, copy-queue waits and a fallback path when coverage cannot be proved. Do not infer from a low mismatch count that asynchronous ownership is correct.

3. **Measure selective PSO retention after a warm cache.** Count recreations of already-known PSOs that real draws need, including quad variants, and distinguish translation time from driver object creation. If costly recreation persists, implement a bounded previously-drawn identity set with correct translator/device keys, memory-headroom limits and no preload-only residency explosion. Keep cold-cache and warm-cache comparisons separate.

4. **Compare actual allocation and residency behavior.** Instrument existing Leila pools first: creation cost, fragmentation, small-resource alignment, available budget, promotion/eviction and retirement. Only replace pooling with D3D12MA if these show a concrete remaining gap. For sparse resources, retain address stability, resource-tier fallbacks, cross-queue ordering and ownership through actual GPU completion. [Larp's sparse implementation][sparse] makes these prerequisites explicit.

5. **Port narrow AMD fixes only with a reproduced failure or measured cost.** The inspected AMD source limits its heap-index scalarization workaround to appropriate pixel-shader handles; compute per-lane indexing must remain intact. Preserve nonuniform resource semantics, shader identity and cache invalidation. Compiler-crash recovery that leaves a pipeline out is a compatibility compromise, not proof of equivalent rendering or a performance win.

## Acceptance and integration boundary

Every candidate needs a switchable baseline, a targeted correctness test and an A/B run on the user's RX 7900 XT / Ryzen 7 7800X3D. Record CPU and GPU time separately, frame pacing, dropped work, memory pressure and output differences. A frame that becomes faster because required draws disappear does not pass. Captured replay establishes only what its coverage and parity checks actually validate; whole-game state and multi-frame ownership still need gameplay validation.

This audit adds the missing prior-art comparison to the engineering backlog. It does not alter the runtime, replace the current release candidate or promise a frame-rate gain. The automatic evidence package and downloadable launcher release work can proceed independently.

[heapfeed]: https://github.com/larpcity/larp/blob/2d63cd79f312485381d2c45364ac6eadfc1e4515/crates/larp-gpu/src/heapfeed.rs
[heap-events]: https://github.com/larpcity/larp/blob/2d63cd79f312485381d2c45364ac6eadfc1e4515/apps/larp/src/heap_events.rs
[sparse]: https://github.com/larpcity/larp/blob/2d63cd79f312485381d2c45364ac6eadfc1e4515/crates/larp-gpu/src/sparse.rs
[texheap]: https://github.com/larpcity/larp/blob/2d63cd79f312485381d2c45364ac6eadfc1e4515/crates/larp-gpu/src/texheap.rs
[host]: https://github.com/larpcity/larp/blob/2d63cd79f312485381d2c45364ac6eadfc1e4515/crates/larp-gpu/src/host.rs
[shadow]: https://github.com/larpcity/larp/blob/2d63cd79f312485381d2c45364ac6eadfc1e4515/crates/larp-gpu/src/shadow.rs
[pipelines]: https://github.com/larpcity/larp/blob/2d63cd79f312485381d2c45364ac6eadfc1e4515/crates/larp-gpu/src/pipeline/make.rs
[amd-lower]: https://github.com/larpcity/larp/blob/0b5e87d5934daf5894eece85d96cf49dcaa04abd/crates/larp-shader/src/emit/lower.rs
[amd-pipelines]: https://github.com/larpcity/larp/blob/0b5e87d5934daf5894eece85d96cf49dcaa04abd/crates/larp-gpu/src/pipeline/make.rs
[structure]: https://github.com/larpcity/larp/blob/2d63cd79f312485381d2c45364ac6eadfc1e4515/crates/larp-shader/src/structure.rs
[lower-main]: https://github.com/larpcity/larp/blob/2d63cd79f312485381d2c45364ac6eadfc1e4515/crates/larp-shader/src/emit/lower.rs
[emit-main]: https://github.com/larpcity/larp/blob/2d63cd79f312485381d2c45364ac6eadfc1e4515/crates/larp-shader/src/emit/mod.rs
[dstorage]: https://github.com/larpcity/larp/blob/2d63cd79f312485381d2c45364ac6eadfc1e4515/crates/larp-hle/src/modules/dstorage.rs
[audio]: https://github.com/larpcity/larp/blob/2d63cd79f312485381d2c45364ac6eadfc1e4515/crates/larp-hle/src/modules/audio.rs
[xma]: https://github.com/larpcity/larp/blob/2d63cd79f312485381d2c45364ac6eadfc1e4515/crates/larp-formats/src/xma.rs
[apu]: https://github.com/larpcity/larp/blob/2d63cd79f312485381d2c45364ac6eadfc1e4515/crates/larp-hle/src/modules/apu.rs
[dsp]: https://github.com/larpcity/larp/blob/2d63cd79f312485381d2c45364ac6eadfc1e4515/crates/larp-hle/src/modules/dsp.rs
