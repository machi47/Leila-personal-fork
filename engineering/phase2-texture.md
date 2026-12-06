# Texture and memory phase 2

This change implements a connected, opt-in reduction in repeated texture work:
one journal observation selects dirty subresources; their required console bytes
can be copied selectively; CPU detile retains unchanged destinations; eligible
preludes freeze only changed linear outputs in command-list-owned storage. It also
joins adjacent readback copy commands without changing any synchronization or
CPU-visible merging. No resolution, mip quality, shader semantics or game files
are changed.

The target is a Ryzen 7 7800X3D, RX 7900 XT 20 GB and 64 GB system. These changes
have **no measured FPS result on that system**. The existing 70.2 ms frame / 65.8 ms
reported GPU-busy screenshot does not establish the share spent in these paths.
Acceptance requires fewer bytes or dispatches **and** lower corresponding critical
path time, with identical contents and stability.

## Ticket state

| Ticket | Implemented | Remaining acceptance or work |
| --- | --- | --- |
| TEX-01 | Atomic 4 KiB journal projection, independent observer epochs, coarse fallback; integration into CPU dirty-subresource selection | Run the new real Windows write-watch regression and native remap/alias stress; portable tests are not an OS write-watch test |
| TEX-02 | Merged selected source spans, clipped offsets, dense/fragmented fallback, full recopy after a mapping race, actual requested-byte accounting | Measure source-copy and detile time on the title; native mapping/sparse-memory concurrency acceptance |
| TEX-03 | Immutable per-claim CPU upload selection and source snapshot, resource/submission identity, initialized-destination ledger, bounded live allocation, full fallback | Run the explicit GPU readback test and title scenarios; address-created/aliased views, GPU detile, on-demand storage and ordinary early-recorded uploads remain full paths |
| TEX-04 | No incremental GPU detile enabled | Mutable raw upload and persistent linear output need per-version input coverage and ordered lifetime proof; submission deduplication alone cannot establish that |
| MEM-01 | Bounded local mapping observations in the existing range-lock registry; overlapping/unknown/lost-history invalidation and global fallback | Native concurrency/alias/free-reuse validation; this is local observation, not a replacement backing allocator or full per-allocation ownership system |
| MEM-02 | Contiguous same-source readback copy-command joining in both relay and synchronous paths | Consumer-driven GPU version forwarding and delaying readback remain open; this change preserves every existing wait and CPU merge piece |

## Runtime flags and dependencies

All new switches default off and require `=1`. They are independent experiments,
not a claim that enabling them together is universally faster.

| Flag | Effect | Dependency / conservative limit |
| --- | --- | --- |
| `LEILA_TEXTURE_DIRTY_MIPS` | Existing parent switch for retaining unchanged CPU detile destinations | First use, uncertainty, unsupported layouts, volume, on-demand and GPU detile still refresh fully |
| `LEILA_TEXTURE_DIRTY_PARTS` | Project 4 KiB parts under the journal guard | Dirty mip selection; missing/coarse precision selects the whole 64 KiB page |
| `LEILA_TEXTURE_SOURCE_SPANS` | Copy only conservative source spans needed by selected mips/slices | Dirty mip selection; more than 32 runs or more than 75% coverage uses a whole copy |
| `LEILA_TEXTURE_LOCAL_MAPPING` | Preserve texture mapping validity across proven disjoint changes | Useful with existing `LEILA_RANGE_LOCK=1`; global declarations otherwise remain global invalidations |
| `LEILA_TEXTURE_SELECTIVE_UPLOADS` | Freeze selected linear outputs into existing list-owned upload storage | Existing `LEILA_PRELUDE_UPLOADS=1` or hoisted prelude path; CPU staging only, safe sampled texture ownership, no address-created or aliased render-target views |
| `LEILA_READBACK_JOIN` | Join adjacent contiguous readback commands | No texture flag dependency; original byte coverage, order, CPU merge pieces and waits are preserved |

When selective uploads are disabled, their ledger mutex and additional alias
queries are avoided. When local mapping is disabled, its invalidation callbacks
do not acquire the range-lock mutex. The history itself allocates only once a
mapping observer has requested a stamp.

## What the implementation proves

### Atomic dirty observations and source copies

`watch.rs::write_parts_after` uses the existing `writes_with` transaction. It
does not perform an independent Windows write-watch reset, and the new epoch and
fine masks are projected while the same journal guard is held. A reader cannot
consume another texture's notifications. A changed page with missing or
inconsistent fine history becomes a full mask.

`Layout::selected_source_spans` merges overlap and adjacency after selecting
conservative mip/slice bounds. Shared packed tails retain the full tail block.
`texture/incremental.rs` clips 4 KiB parts to the actual source allocation and
validates integer arithmetic, order, coverage and run count. Copies preserve
original source offsets. Unselected scratch is never used by an unrestricted
detiler. If mapping changes after a partial copy, the whole source is copied
again before full detile, and the previous validity proof is discarded.

The layout library also now proves conservative spans for **configured** thin 2D
XOR layouts. XOR contributes only low allocation-block bits; geometry and table
identity must match before that proof is accepted. Portable tests cover both
console pipe configurations and all eight supported thin XOR families. This is
validated layout support, **not an enabled sampled-XOR upload path**: runtime
`texture.rs::staging` and several `resource.rs` gates still reject XOR sampled
staging. Those gates were deliberately not changed in this patch.

### Immutable upload versions

`Host::submit` refreshes all lists before parallel prelude recording. Therefore a
dirty mask or buffer read at recording time can belong to a later refresh. The
new `upload_plan::Ledger` accumulates changed subresources until a successful
claim and returns a selection carrying resource serial, submission, refresh
revision and observed mapping generation. A fresh/failed/replaced/out-of-order
destination requires full initialization.

`PreludeUpload::finish_refresh` holds the same ledger mutex used while CPU detile
writes its destination. It copies selected outputs into `HostList::upload`
storage before releasing that lock. The existing deferred upload pool owns that
storage until its command list retires. `PreludeUpload::record` uses the frozen
source and selection, not the mutable staging destination. The existing texture
state transitions and first-use alias barrier are retained. Array numbering is
accepted only when its subresource indexing is unambiguous; rebased single-slice
textures remain supported.

The live snapshot budget is **256 MiB**, charged at the upload pool's rounded
allocation size and released by `HostList::hold` at retirement. This bounds extra
live versions; it does not replace the existing spare-pool budget. Allocation,
budget or geometry failure keeps the old full path and does not consume the
pending selection. An initialized empty selection records no texture copies.
The prelude's final COM cast now fails explicitly instead of silently dropping
a command list after its upload state has been claimed.

This mechanism can add CPU reads of upload memory, which may be write combined.
First initialization must freeze all outputs. Consequently the native test must
measure CPU snapshot cost and peak shared-memory use alongside GPU copy savings.
It is not sufficient to count fewer `CopyTextureRegion` calls.

### Local mapping observations

`rangelock::RangeLock` retains at most 256 invalidation intervals, with monotonic
epochs, under its existing state lock. Declared writers mark their ranges before
waiting for readers; observers reject overlapping active writers. Free/remap and
alias callbacks invalidate relevant ranges. Unclassified callbacks, missing
extents, lost history and epoch saturation fail closed. Recycled virtual addresses
cannot reuse an older stamp. The unchanged early-return path rechecks mapping
after the write-journal query, closing the gap between its first proof and return.

The precise-range benefit relies on the existing
`modules/xmem.rs::remapping_and_views` / `LEILA_RANGE_LOCK` contract. If that path
declares `ALL`, the observer also sees `ALL`. `HOST_WRITTEN_AT`,
`HOST_WRITTEN_PLACED`, `SEEDS`, host serials and GPU ownership remain authoritative.

### Readback command joining

`host/readback_copies.rs` joins only immediately consecutive copies with the same
source owner and contiguous source **and** destination offsets. It never sorts,
fills gaps, crosses an intervening copy, changes source resource identity or
reorders overlapping destinations. `card_back` and `relay_card_back` keep their
original piece vectors for torn checks, CPU landing, accounting and merge order.
The difference pass, copy queue, producer dependency and CPU fence waits remain.

## Evidence and acceptance

Recorded portable results are in `evidence/phase2-texture/`:

- `formats.log`: 105 passed, 7 existing ignored, no failures. Includes complete
  retained-output parity after repeated writes; poisoned untouched scratch;
  tails, compressed formats, arrays and rebased views; exhaustive supported XOR
  address bounds on both console pipe layouts; mutated geometry rejection.
- `portable-planning.log`: 20 passed. Tests the exact production helper modules,
  including independent observer epochs, remap recopy, immutable claim coverage,
  checked packing, concurrent live-budget saturation/release and byte-identical
  readback coalescing with gaps and overlapping destinations.
- `rangelock.log`: 11 passed, including actual threaded range-lock exclusion and
  local mapping observations across disjoint writes, overlap, address reuse and
  unknown invalidation.
- `windows-check.log`: Windows cross-typecheck including tests and diagnostics.
  This is compile evidence, not native GPU execution.

Reproduce portable checks from the engine checkout:

```sh
cargo test --offline --locked -p leila-formats
rustc --edition 2024 --test tests/fixtures/texture-incremental.rs -o texture-incremental-tests
./texture-incremental-tests
rustc --edition 2024 --test crates/leila-gpu/src/rangelock.rs -o texture-rangelock-tests
./texture-rangelock-tests
cargo check --offline --locked -p leila-gpu --tests --features diagnostics --target x86_64-pc-windows-msvc --jobs 2
```

Explicit native checks (Windows with the configured SDK/toolchain):

```powershell
cargo test -p leila-gpu --features diagnostics atomic_part_projection_keeps_each_observers_epoch_after_the_os_watch_is_reset -- --test-threads=1
cargo test -p leila-gpu --features diagnostics immutable_selected_uploads_match_full_gpu_readback_after_later_refreshes -- --ignored --test-threads=1 --nocapture
```

The GPU test freezes nine versions, including an empty update and changed owner,
overwrites mutable source before recording, then compares every pixel of all six
array mip subresources against full uploads through GPU readback. It does not
stand in for title aliasing, driver failure, cutscene or sustained memory-pressure
testing. Also run launch/intro/skip, replayed streaming routes and repeated
load/save/restart with cold and warm caches. An acceptance report must identify
the actual source/build, switches, coverage and omitted native tests.

Runtime counters/logs distinguish selected source bytes, merged runs, dense and
fragmented fallbacks, remap recopies, frozen linear bytes, selected subresources,
snapshot allocation fallback and readback commands before/after. Compare these
with `tex_refresh_ms`, copyback/wait stages, true rendered frame time and memory
use. A counter reduction without a critical-path reduction is not an FPS gain.

## Further source-grounded opportunities

### Additional implemented fix found during integration review

`Host::record_preludes` previously asked whether `gpudetile::detiler()` could be
created, then serialized any batch containing an upload. That could lazily compile
the GPU detile pipeline and serialize a CPU-only batch. It now checks the actual
`Staging::is_gpu()` producer state, including both upload preludes and deferred
detiles. `Staging::record_detile` also returns before requesting the lazy detiler
when staging is CPU-only; the old tuple pattern evaluated the detiler even when
its other operand was `None`. Four or more distinct CPU-only lists can use the
existing parallel recorder. Any actual GPU producer, small batch or repeated
command-list pointer retains serial recording and submission deduplication.

`evidence/phase2-texture/prelude-policy.log` records three passing tests of the
production policy. The standalone harness is `tests/fixtures/prelude-policy.rs`.
This final policy fix is additionally subject to the combined Windows engine
typecheck after integration; it has no measured frame-rate claim.

These are new bounded follow-ups identified by this implementation, beyond the
original six tickets. None is represented as a measured speedup.

| Opportunity | Actual entry points and rationale | Dependency and acceptance test |
| --- | --- | --- |
| Cache immutable source-span geometry | `Layout::affected_subresources`, `selected_source_spans`, `Staging::part` rebuild the same span geometry each refresh | Store a compact plan with the immutable staging layout/first/serial; differential tests against current planner for every layout, tail and view; require lower planner CPU time |
| Detile directly into frozen storage or a write-back intermediate | `Staging::detile_selected` writes upload memory, then `finish_refresh` reads it again; write-combined CPU reads may offset saved GPU traffic | Design retained output ownership without a second full-texture cache; compare CPU cycles/bytes, upload latency and peak memory; preserve old in-flight versions |
| Address-created sampled-view ownership | `resource::at_title_address`, `texture::PreludeUpload::selection_safe`, `HOST_WRITTEN_PLACED`, `SEEDS` conservatively exclude potentially important streaming textures | Attach selected content to actual backing/view/serial provenance; tests with overlapping format views, host copy destinations, remap/free/reuse, and queued older consumers before widening eligibility |
| Activate configured XOR staging deliberately | `texture.rs::staging`, `resource.rs::texture_layout`, `parkable`, `hosted` and `console::current().pipes` still reject sampled XOR staging despite validated format support | Review all ownership and format gates together, configure the correct console pattern, preserve full fallback; native byte readback and render parity for both consoles, not merely address-bound tests |
| Batch CPU accessibility for sparse source runs | `incremental::snapshot` calls `host::copy_mapped` once per span; each calls GPU-ownership and mapping/accessibility handling | Add an existing-registry range-batch API, not unchecked memcpy; test sparse/unmapped/guarded runs and CPU/GPU dependencies; measure per-run overhead and same requested-byte coverage |
| Row/block granularity within large dirty mips | Current conservative span/selection retains whole mip/slice output when one 4 KiB source part changes | Derive complete tile-to-row/block coverage for a narrow supported layout first; pixel and padding parity with random boundary writes; compare dispatch/fragmentation overhead against current whole-mip fallback |
| Snapshot budget admission by avoided work | `upload_plan::Budget`, `finish_refresh`, `HostList::upload` currently admit in claim order, so large initial full snapshots can consume room before sparse updates | Preserve first-initialization correctness while preferring high saving-to-allocation ratio; test deterministic saturation and starvation; measure total frozen bytes and GPU savings under streaming pressure |
| Reuse readback copy plans without allocating per settlement | `joined_readbacks`, `relay_card_back`, `card_back` allocate a region vector for each batch | Use existing `CardWork` / `RelayFetch` scratch or a streaming coalescer; preserve piece-reference identity and torn-check order; exact byte differential tests and allocation-count/CPU-time benchmark |

### Why TEX-04 and full MEM-02 still need a separate implementation

`Staging::record_detile` reads a persistent mutable raw upload buffer and deduplicates
using `gpu.recorded.swap(submission)`. Filtering jobs without freezing raw input,
including mask/tables and every selected byte, can read a newer CPU refresh from
an older GPU consumer. Its shared linear destination also needs an initialization
and queue-order proof across ordinary, prelude and baking paths. The next bounded
implementation should restrict to one proven path, use list-retained input
versions, select immutable jobs, and run repeated/discarded-submission GPU readback
tests before exposing a switch.

For MEM-02, `settle`, `stale_under_flights`, `relay_card_back`, `card_steps`,
`gpu_owned` and `beside` already encode different CPU-consumer and ownership
contracts. The next change must identify a concrete first CPU read and forward
compatible GPU versions through intervening consumers while preserving atomics,
read-modify-write order, alias interpretation and producer completion. The new
copy-command coalescer deliberately does not claim to provide that contract.
