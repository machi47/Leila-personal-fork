# DirectStorage scratch, replay and write coverage

## Scope and observed source problems

This change owns `crates/leila-hle/src/modules/dstorage.rs` and its pure
`dstorage/transfer.rs` helper. It does not change game assets, compression formats,
rendering quality, native DLL loading, OS callback ownership, queue/status ordering,
or the existing native bridge ABI.

The inspected path had four concrete costs or correctness gaps:

1. `Scratch::zeroed` cleared a reused Vec and resized it with zeroes immediately
   before `read_source` overwrote every source byte. Intermediate and destination
   scratch also zeroed their entire requested length before decoders certified a
   written prefix.
2. `staging_bytes` counted only compressed/file source bytes. With
   `LEILA_DSTORAGE_STAGING_NEXT=1`, `work` released those bytes immediately after
   reading, while the owned source still remained in use by the decoder. Decoded
   intermediate and destination buffers, including those for memory sources,
   had no live-capacity accounting.
3. `into_destination` ran its fill/decode closure again on each changed physical
   page list. A compressed request could therefore decode up to three times.
4. Direct and contiguous-window writes discarded the decoder's returned length
   and notified the whole requested range. The scatter path notified its prefix
   on success, but could omit notification after `write_physical` had partially
   written and then failed. The old final remap check could also observe a new
   known page list and return success without ever writing that last list.

## Implemented changes

### Initialized buffer reuse

`Scratch::overwritten` retains a reused Vec's initialized length. Existing
initialized bytes remain available for a full-read or certified-prefix writer;
only newly exposed tail bytes are zeroed. New allocations and the explicit
zeroed test/control path remain initialized. The implementation uses normal Vec
resize/reservation methods, with no `set_len`, uninitialized slice, or cast from
uninitialized memory.

File source buffers become usable only when `read_into_owned` has completed the
entire source read. EOF or any final read error returns no successful `Held`
buffer. Intermediate inflate truncates to its verified successful prefix. Final
scratch writes expose only the successful reported prefix; a failed decoder
never publishes partially filled owned scratch to guest memory.

The BCPack success contract was checked against `bcpack::decode`: it rejects
empty/non-whole-block destinations before dispatch, and the successful BC1--BC7
paths write every complete output block. ZLIB uses its verified `total_out`
prefix. Neither producer relies on a prior zeroed destination.

Allocation uses `try_reserve_exact`; failure becomes `E_OUTOFMEMORY`. The pool
continues to keep at most three buffers per worker and obey the existing shared
spare budget. A small request no longer borrows a much larger pool allocation
than its reserved size class. `LEILA_DSTORAGE_BUFFERS=0` still disables pooling.

### Actual lifetime counters and optional admission accounting

Every owned `Scratch` allocation has a per-purpose RAII lease: compressed input,
decoded intermediate, or destination. Counters charge **Vec capacity**, not its
possibly shorter visible length, and release on owner destruction. Intermediate
ZLIB-to-BCPack processing explicitly drops the original compressed buffer before
allocating/filling the final destination scratch.

Power-of-two acquisition snapshots log current capacities, total peak capacity,
kept pool capacity and cumulative zeroed/reused initialized bytes. Existing
five-second debug statistics include these counters and the scheduler's reserved
capacity. Per-purpose snapshot fields can straddle concurrent changes; they are
observational gauges, not a coherent multi-field admission lock.

The scheduler now retains its reservation until `execute` returns and all owned
buffers have dropped. Finishing the source I/O is no longer mistaken for freeing
its input allocation. This fixes the early-release behavior even in the legacy
source-byte admission policy; `STAGING_NEXT` still allows fitting other lanes to
proceed.

**`LEILA_DSTORAGE_LIVE_STAGING=1` is a separate, default-off admission policy.** It
reserves the largest owned-capacity phase, including pool rounding and page-write
fallback storage. For two-stage decoding that is
`max(compressed + intermediate, intermediate + destination)`, because the original
compressed owner is explicitly released between phases. Borrowed memory-source
bytes are not charged as owned allocations, but their intermediate/destination
scratch is included.

This is conservative admission, not dynamic release of the reservation at every
phase. Actual RAII counters and admission reservations have different purposes.
The existing progress exception remains: one request larger than the configured
staging limit can start when no staging is reserved. The limit is therefore not
an absolute cap on all process memory; spare-pool storage, guest allocations,
codec internals and native bridge buffers remain separate. The existing spare
budget's explicit `0` still means unbounded pool budget.

### Optional decode-once page replay

**`LEILA_DSTORAGE_REPLAY=1` is independently default off.** Compressed physical-page
destinations decode once into owned scratch. Every physical-page-list replay uses
the same immutable, verified prefix. Direct guest-memory destinations and raw
uncompressed requests keep their existing path.

This removes repeated decompression during remap retries and makes failed staged
decode publication atomic at this boundary. It adds a staging copy when a
contiguous destination could otherwise be decoded directly, so native A/B data
must determine whether enabling it helps a route. It is not enabled merely by
requesting the live-capacity policy, and it does not require asynchronous I/O.

The shared retry helper retains three attempts and the existing fallback when a
replacement page list is not known. If the third attempt observes another known
replacement, the request now returns an error instead of falsely certifying that
unwritten mapping. Earlier writes still receive their invalidation notices.

### Exact success and conservative failure notices

Direct and contiguous-window success notices now use the decoder's actual
written length. Empty success produces no notice. A claimed length beyond the
output slice becomes `INVALID_DATA`; errors that may follow guest writes notify
the full attempted span conservatively.

Scatter copies notify their exact data prefix on success, and conservatively
notify that attempted prefix even after copy retries fail, because the physical
writer can have completed earlier runs before failing. Decode errors in owned
scratch touch no guest pages and therefore produce no guest-write notice.

The existing kernel-write guard and its lifetime remain intact. Its independent
page-level epoch recording may still conservatively cover the requested range;
this change corrects downstream explicit write notices, not every upstream
tracking layer's granularity.

## Validation and limitations

The portable fixture imports the production helper directly:

```sh
rustc --edition=2024 --test tests/fixtures/dstorage-transfer.rs -o dstorage-transfer-tests
./dstorage-transfer-tests
```

Eleven tests cover retained initialized prefixes, zeroed new tails, allocation
overflow, rounded capacity and peak-phase calculation, RAII accounting with four
concurrent workers, exact/empty/error coverage, immutable replay across multiple
remaps, invalid/failed decode publication, exhausted remaps and unknown-list
fallback. These are policy/data-ownership tests, not Windows I/O benchmarks.

Seven additional native HLE tests cover the integrated scheduler reservation,
memory-source/intermediate accounting, actual page writes from short staged
decode, failed-decode nonpublication, a real short ZLIB stream's unchanged suffix,
initialized source reuse plus EOF, and refusal to borrow an oversized spare for a
small reservation. They require the existing Windows HLE test environment.

Cross-check command:

```sh
cargo check -p leila-hle --tests --features diagnostics --target x86_64-pc-windows-msvc
```

For this revision, all eleven portable tests passed. The Windows HLE/test
cross-check passed in 50.39 seconds with only the existing `Bench::start`
dead-code warning. The seven native HLE tests compiled; they were not executed
on a Windows machine in this session.

Native acceptance remains open: actual Win32/native-bridge reads, remap races,
soft-view/guard interactions, first-failure status ordering, cancellation/close,
cutscene transitions and frame-time/streaming behavior on the RX 7900 XT machine.
Measure both optional controls separately and together, retaining image parity,
raw read/decode errors and source/intermediate/destination capacity evidence.
No FPS gain or native correctness pass is claimed from portable tests or a
cross-compile check.

## Remaining DirectStorage work

- Completion-driven I/O is not implemented. The current `NativeFile::read` bridge
  exposes a synchronous read ABI, and Win32 `read_overlapped` waits on
  `GetOverlappedResult`. Separating I/O completion from CPU decode requires an
  explicit owned request/completion interface, cancellation/drain rules, held
  file/queue lifetimes and preserved status ordering across both native and
  fallback paths. Pretending the existing call has a completion callback would
  introduce an ownership hole.
- Exact partial-copy coverage on failure remains unavailable from
  `xmem::write_physical`'s boolean return. This change conservatively invalidates
  the attempted prefix; a later typed result can report completed runs without
  weakening error handling.
- A no-extra-copy direct-window replay optimization would require an immutable
  snapshot or ownership proof for the first output. Reading back the old guest
  pages after remapping is not an equivalent substitute for keeping owned decoded
  bytes, because another owner may change that guest memory.
- Dynamic per-phase admission release, decoder-internal workspace accounting and
  native bridge slot memory are separate from the completed owned-scratch
  lifetime counters and conservative peak reservation.
