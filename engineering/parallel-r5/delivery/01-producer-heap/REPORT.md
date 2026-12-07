# Lane 01 — producer-fed graphics heap

**State: partial; production integration blocked.** No engine patches, descriptor attachment, native compilation or game measurements. Do not treat the isolated work as an adoptable runtime packet.

## Prerequisites

Anchor `74ab0c91b52e25231bab61e94c8d36bc3c43999f`, source baseline `ab1c98144a06a684cceb48fa603e9a0bfddbf852`, required prepared engine tree `b0823df7f44df05c771124b520a733542162b979`. The anchor manifest records 20 baseline plus 64 performance patches. The previous release receipt records a successful build/reconstruction, not independent reconstruction by this lane. Direct Git failed DNS; the prepared tree and historical prepared-engine commit requests returned 404. rustc/cargo and Windows D3D12 are unavailable. Full required reconstruction not accomplished.

Pinned and read final handoff files, reports and relevant contract evidence at:
- 02 `63681a449f3eafc209570fae7d10992e3fe6981f` — partial, descriptor code uncompiled; retirement proof unavailable.
- 06 `cd0bdae10142877f7c4556416f2e7739d7b82444` — partial, bounded models, no full reconstruction or direct title layout proof.
- 08 `06b0f96fdc0eff69de78bff03ec371edb6b5e7d4` — partial, exact producer metadata but no raw ABI, native alias, or full reconstruction proof.

The additional dependency artifact SHA-256 recheck was interrupted by a connector disconnect; no claim that these payload hashes were independently verified. See evidence/prerequisites.json for exact blockers.

## Source checks

Read the actual AMD-pin heap_events.rs, hooks.rs, heapfeed.rs, staging.rs, shadow.rs and host.rs, including the 17 placements, view_finished implementation, written/no_upload_memory and on_element. All 36 source metadata checks passed (17 RVA/entry/relocation tuples plus build/exclusion check at each of AMD `0b5e87d5934daf5894eece85d96cf49dcaa04abd` and main `2d63cd79f312485381d2c45364ac6eadfc1e4515`). This does not validate actual title executable bytes or trampoline execution. Table written_back [1,2,3], cards [4]; view_finished publishes InstanceLists after original. Heap 5 cannot be blanket excluded. Upstream written can drop an unqueued suffix on allocation failure; on_element explicitly omits required alias barriers between overlapping placed resources. Neither behavior is adopted.

## Isolated code

reference/feed.cjs: executable single-threaded byte-level reference with fixed staging slots, ordered initial and later snapshots, generation-qualified owners, recorded-consumer version claims, separate graphics and compute timelines, fail-closed capacity/signal/wait handling, heap4 exclusion/heap5 publication, conservative off-grid typed-view refusal, remap and discard. Uses actual owned byte arrays; conservative CPU-observed copy completion, not native asynchronous queue overlap. It abstracts mapping locks and writer exclusion; raw title ABI, native material nesting, GPU readback and actual alias transitions remain unimplemented.

prototype/staging.rs: isolated Rust staging candidate, fixed ring, fallible up-front metadata reservation, transactional owned whole-publication admission, Arc backing ownership, exact destinations, all-piece permit check, actual copy-fence retirement contract and uncertain-flight retention. Nine authored tests, none compiled or executed. **Not a runtime patch.** Native adapter must provide mapped upload ownership, mapping/CPU-writer exclusion, descriptor/list reader/version admission, D3D12 copy/state operations and terminal failure handling. Drop intentionally leaks an in-flight arena on uncertainty, a terminal-only safeguard, not a production recovery loop. Must not integrate without review, compile, full lifecycle and frozen engine verification.

## Evidence

22/22 executable V8 reference tests passed, including 128 frames of generation replacement/overlapping writes and a separate 256-frame sparse differential. The exact function/class bodies are in the CLI; Node CLI not separately run. 36/36 source metadata checks passed. No native tests, production benchmark or hardware/game validation.

Synthetic workload: 16 KiB backing, 256 frames, 32 bytes published each frame. Full-scan reference examined 4,194,304 bytes and copied 8,192 changed bytes. Feed reference snapshot 8,192 bytes and copied 8,192 bytes, 256 submissions, parity held. Fixed 32 KiB arena, eight metadata slots, four peak occupied including initialization. This is an algorithmic count against an isolated byte-scan control, not the existing Shadow SIMD implementation, measured native allocation or queue latency, or game FPS.

## Integration restriction

No ordered patches or integration attachments. Production checked detours, all wrappers, actual mapped staging, Shadow bypass/readback ownership, alias generation, Host card/submit/retire path and descriptor typed-view attachment after 02 remain incomplete. In particular, refusal in the off-grid reference is not a production exact-copy solution. Full frozen recipe must be reconstructed and independently verified before production edits; lane02 must be integrated and qualified. Preserve baseline paths and settings. Do not activate, publish, count empty native selectors as passing, or adopt prototype as a complete port. No FPS or cutscene crash claim.
