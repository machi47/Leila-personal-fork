# Independent review of the exported M1 section-card candidate

## Decision

Preserve `engine/candidates/r6-m1-14cbff4` as an isolated experiment. Do not include patches 0014, 0015, and 0018 in the canonical runtime. Their shared GPU allocation and host-mirror propagation need a physical ownership protocol before production activation. This decision is based on code defects, independently of the reported r64 performance result.

The exact 18-patch series applied cleanly to the reconstructed 106-patch engine. The review worktree is `leila-m1-review`, reconstructed head `b16f7e6`. Patch 0014 adds section-card memory; 0015 adds sibling mirroring; 0018 only repairs the warning macro. The candidate README's numbered description does not match those actual patches. Patches 0016 and 0017 are overlay/fixture work and can be assessed independently.

## Exact candidate provenance

| Patch | Original engine commit | Reconstructed local commit | Primary source |
| --- | --- | --- | --- |
| 0014 | `823f2f18a157b2dee81e8a222fab230799a6eafc` | `0383b6fe910e788b49f20a4bc3c4f95d104353d4` | `crates/leila-gpu/src/section_card.rs`, `crates/leila-gpu/src/shadow.rs` |
| 0015 | `8a1ff563d09a4a2efcf10f1e2503757deddf5a77` | `05b90e7` | `crates/leila-gpu/src/shadow.rs`, `crates/leila-gpu/src/inplace.rs` |
| 0018 | `14cbff4a0460861be38d4dfcc6564164f8ff39d2` | `b16f7e6` | `crates/leila-gpu/src/section_card.rs` |

All source line references below use `/workspace/scratch/7aa340f4b01d/leila-m1-review` at `b16f7e6`. These are the candidate's original behavior, without the canonical review fixes.

## Blocking findings

### 1. Shared reserved resources have no alias activation barriers or physical owner tracking

`section_card.rs` creates a separate `ID3D12Resource` for each eligible virtual buffer and maps each resource onto the same section heap tiles (lines 103–178). It registers neither those resources nor their physical tile identities with a submission-time alias tracker. The existing alias barriers in `host.rs` cover pooled textures and `alias_rt` texture activations, not these `Shadow` buffers. The new module has no call site in the list/barrier/queue ownership paths.

Microsoft requires an aliasing barrier between uses of different resources that share physical memory. This also applies to reserved resources. Buffer layout compatibility permits data inheritance; it does not waive alias barriers. A global UAV barrier is a different barrier type and is not a replacement for alias activation. Therefore creating the shared heap mappings is insufficient to make A-write → B-read valid.

Required fix: identify shared physical ranges during command recording/submission, establish the previous and next resource owner, issue the required alias activation, and attach the appropriate queue dependency when ownership crosses queues. Alternatively, begin with a narrower class that binds views of the same canonical resource rather than distinct overlapping resources. Existing transition/promotion logic for unrelated buffers cannot prove this new relationship.

Sources: [Memory aliasing and data inheritance](https://learn.microsoft.com/en-us/windows/win32/direct3d12/memory-aliasing-and-data-inheritance), [UpdateTileMappings](https://learn.microsoft.com/en-us/windows/win32/api/d3d12/nf-d3d12-id3d12commandqueue-updatetilemappings), [Resource barriers](https://learn.microsoft.com/en-us/windows/win32/direct3d12/using-resource-barriers-to-synchronize-resource-states-in-direct3d-12).

### 2. Sibling mirroring overwrites bytes that were not part of the completed GPU delta

`Shadow::land_card` correctly excludes its own dirty and recently sent spans before calling the merge. However, when any bytes land it appends the original entire `(lo, hi)` piece to `shared` (lines 8675–8703). `mirror_siblings` then copies that full span from the producer's held CPU copy into each sibling's held CPU copy (lines 8717–8743). It does not use the exact merged spans, nor the sibling's dirty/sent intervals.

A producer's held copy is not a complete image of every current CPU publication: the merge updates the GPU-changed positions while preserving independent title CPU stores. Thus copying the whole held span can replace a sibling's newer CPU byte with stale producer-held data. Pending upload work can subsequently consume that overwritten mirror.

A deterministic regression reproducer accompanies this report. It embeds the exact candidate `mirror_siblings` body unchanged, with small view-table/buffer-table adapters. The producer changes bytes 0–3; the sibling has a newer CPU byte at offset 128. The candidate copies the whole 4096-byte piece and changes that byte from `0x91` to stale `0x19`. The fixture asserts the observed corrupted value and therefore passes when it confirms this defect. It is explicitly labeled a counterexample of quarantined M1, not a correctness acceptance test. This is a CPU primitive counterexample, not a native GPU execution claim.

Files: `m1-mirror-siblings-reproducer.rs`, `m1-mirror-siblings-result.txt`. Run with Rust 2024 edition using `rustc --test`, then execute the produced test binary. The test is expected to pass by confirming the candidate's observed corruption; it is kept outside normal runtime test selection.

Required fix: immutable completed deltas, exact coverage, producer/version identity, and rejection or merge when the destination has newer CPU data or pending transfers. Full-span raw copying cannot be justified by sharing GPU allocation alone.

### 3. Raw mirror writes bypass the synchronization protecting those mirrors

`land_card` explicitly drops its producer merge guard before mirroring. `mirror_siblings` holds the buffer-table read lock, which keeps table entries alive but does not protect their mutable bytes. It acquires neither the sibling's `copy_lock` nor its merge-page locks before `std::ptr::copy`, and it does not invalidate the sibling's one-pass records or update associated snapshot state. Normal refresh, upload preparation, and other landings use those synchronization mechanisms.

The result can race with a sibling refresh or another landing, and can leave a previously captured one-pass upload inconsistent with its mirror. Merely adding one mutex is not a complete repair: source/destination lock order, pending transfers, exact modified bytes, and CPU version validation must be handled together.

### 4. The new physical identity loses the allocation generation

`inplace::section_pages` in `crates/leila-gpu/src/inplace.rs:692–732` validates a generation-qualified section internally but returns only the raw handle, size, and offsets. New `SECTIONS`, `Home.section`, and `Shadow.home_section` retain only that handle (`section_card.rs` lines 31–53; `shadow.rs` line 8739). The existing `title_memory_section` (`crates/leila-gpu/src/inplace.rs:485–492`) deliberately advances a generation when a handle is registered again; existing native heap caching includes the generation.

Normal section close removes the global heap map, which is useful. It does not make raw-handle equality a proof for old live resources versus a new allocation with the reused handle. Nor does the M1 path capture/revalidate a complete physical mapping identity at mirror replay. A remapped producer or a surviving old-generation resource can therefore be mistaken for a compatible sibling.

Required fix: keep allocation generation and per-tile offset provenance in every home/owner key and validate mapping lifetime at admission and consumption. Old generations may retain resources for in-flight work, but must not join a new generation's ownership/coherence state.

## Additional admission and measurement problem

`Shadow::lookup_buffer` in `crates/leila-gpu/src/shadow.rs:9559–9575` computes `card_admission(size)`, yet after a refused native-placement fallback it still calls `section_card::home_for`. The new allocator can therefore create 32 MiB heaps even after the existing budget/cap policy refused an ordinary card copy. It adds rounded virtual buffer sizes to `CARD_BYTES`, while actual physical allocation is chunk based and remains in `SECTIONS` until section retirement. One newly touched 64 KiB range can allocate a 32 MiB chunk; alias-counted virtual bytes can also overstate physical use. These are different measurements.

The reported roughly 504 MB of homed buffers establishes logical mapped coverage, not 504 MB of unique physical GPU allocation and not saved bandwidth. The reported 19.32 title FPS does not establish an improvement. No claim about statistical noise is made here without the paired captures and confidence analysis.

Required fix: apply admission to newly allocated physical chunks, account live physical heap bytes separately from virtual mapped bytes, and preserve correct fallback/resource-retirement behavior.

## What the candidate does handle

The design uses buffers with row-major layout, so texture compression/layout compatibility is not the issue identified above. Each `Home` keeps strong heap references, and each homed `Shadow` retains them; this is useful lifetime ownership. Initial tile mapping is issued through `with_copy_queue_sync` (`crates/leila-gpu/src/host.rs:360–418`), which signals and waits for the mapping queue fence before returning. The missing synchronization concerns subsequent accesses/ownership of the shared physical bytes, rather than an absent initial mapping-completion wait.

The change retains readback/landing and upload paths. It therefore has not removed the readback dependency that the transcript identifies as expensive. No FPS or queue-wait improvement is claimed by this audit.

## Verification scope

- All 18 exported patches reconstructed cleanly on the 106-patch tree.
- Relevant production code, existing alias-barrier paths, heap identity, mirror locking, and admission paths inspected.
- Exact-body portable mirror counterexample executed: one passing test confirms the newer CPU byte is overwritten. A prior preservation assertion against the same body failed with expected 145 (`0x91`) and actual 25 (`0x19`).
- Microsoft primary documentation checked for the reserved-resource aliasing requirement.
- No Windows/D3D12 execution or new gameplay benchmark performed during this audit.

The separately integrated opt-in completed-landing cache has a different contract: generation-qualified immutable snapshots, exact predecessor/current publication stamps, bounded owned payloads, replay admission, conservative fallback, and an explicit native acceptance gate. It does not activate the unsafe shared section-card candidate.

Exact extracted `mirror_siblings` method SHA-256: `8113035ddd227c40ee6c306b4f84c2860419612e67cfbd56f6eb5a2c7e8feec7`.
