# Physical title views and streaming write publication

This change improves the existing title-memory path. It does not enable the
CNF/Larp producer-announced single-GPU-backing design or claim a measured game
frame-rate improvement.

## Implemented behavior

The HLE physical allocator announces a section and then the views of its pages.
Several title addresses can show the same physical bytes; write tracking must
publish a write at every alias. This is relevant to streamed allocations, reused
pool pages, and the GPU/decoder views of video planes. It does not assume that
GTA V structure offsets describe GTA VI.

Previously the reverse page index used only `(section handle, physical offset)`
and allocated a `Vec` for every 64 KiB page, including pages shown at one address.
The native-import path already understood allocation generations, but the
reverse alias index and beside-view writes did not.

The new index is a tree per `(section handle, allocation generation)`, with an
inline single address for each physical page. A vector is allocated only when
that page really has multiple views. Removing aliases returns a single address
to inline storage. Repeated announcements are idempotent, and replacing a view
first removes the old mapping's inverse entries, including its former tail.

Windows permits section views to survive closing the handle that created them.
If that handle number is reused, the old views continue to refer to the old
generation. They no longer alias the new allocation. Opening a beside view or
describing section pages for an alias target requires the current allocation
generation throughout the requested span. A mismatch returns the existing
fallback instead of opening a different section through a recycled handle.

Physical range queries walk the entries present in that section's tree instead
of performing a lookup for each possible 64 KiB page across sparse holes.
Streaming-write publication visits aliases under one table read lock with no
temporary page vectors. It retains every alias, including sets larger than the
guard planner's `MANY_VIEWS` limit. The normal guard-planning limit is unchanged.

The locked guard-opening path handles one unaliased block without allocating
work vectors. The general `unguard` path reuses its input slice instead of
allocating a second list for native protection changes. It still invalidates
all publications before changing any native protection, clears soft-page
atomic protection state before native calls, preserves foreign protections,
and leaves the existing alias, failed-protection, and remapping behavior intact.

These paths are active by default. There is no new launcher switch, guessed
title offset, relaxed GPU fence, skipped draw, or change to the GPU_UPLOAD twin,
late-SRV handshake, FSR ownership, or capture behavior.

## Executed portable evidence

`tests/fixtures/title-view-index.rs` includes the production index directly.
Five tests pass: idempotent replacement/shrinking, reused-handle generations,
unique/count-correct aliases, sparse range coverage, and 4,000 randomized
mapping/remapping operations compared with an independent per-address model.

```sh
rustc --edition=2024 --test tests/fixtures/title-view-index.rs -o title-view-index-tests
./title-view-index-tests
rustc --edition=2024 -O tests/fixtures/title-view-index-bench.rs -o title-view-index-bench
./title-view-index-bench
```

The CPU-only benchmark builds the reverse index for a logical 4 GiB view
(65,536 physical pages), with nine iterations and the system allocator. The
observed medians on the Linux implementation host were:

| Index | Build time | Allocations |
| --- | ---: | ---: |
| Previous per-page vectors | 7,807 microseconds | 76,458 |
| Generation-qualified section trees and inline addresses | 5,946 microseconds | 10,923 |

That is 65,535 fewer allocations in this workload (one new outer section-tree
allocation). The allocation structure is the substantive change; these timings
are not Windows/mimalloc results, do not measure the GPU, and are not FPS gains.

## Native acceptance selectors

The portable five tests are also available under
`inplace::view_index::tests`. Three additional Windows integration tests exercise
the actual title-memory entry points:

- `inplace::tests::title_memory_generations_isolate_recycled_handles_and_replacements`
- `inplace::tests::title_memory_stream_alias_visits_do_not_truncate_many_views`
- `watch::tests::title_memory_streaming_write_publishes_every_overlapping_alias`

Required existing regression coverage for the changed guard/beside paths:

- `inplace::tests::native_import_requires_the_current_eligible_section_generation`
- `watch::tests::other_memory_at_a_guarded_address_keeps_its_protection`
- `watch::tests::a_view_in_the_books_alone_is_guarded_there`
- `watch::tests::a_view_being_split_leaves_its_pages_unguarded_elsewhere`
- `watch::tests::what_the_title_puts_in_beside_a_guard_is_told`
- `watch::tests::stores_and_copies_of_the_title_leave_the_guard`
- `watch::many_askers_tests::no_write_through_another_view_is_lost_between_askers`
- `watch::many_askers_tests::no_write_is_lost_when_faults_take_no_lock`

Run native selectors with `cargo test --locked -p leila-gpu --lib --features
diagnostics <selector> -- --exact --test-threads=1`. The index module selector
is a prefix and therefore omits `--exact`. The two existing beside-write
fixtures now reannounce their views after registering the allocation, so their
views carry that allocation generation as runtime mappings do.

Local Windows-target checks were blocked before checking the changed GPU crate
by the absent MSVC assembler/archiver. Adding `blake3/pure` on the check command
line passed the assembler step but still required `lib.exe` for mimalloc. No
release manifest, production SIMD feature, or native-test gate was changed.
The integrated native Windows build and tests remain the acceptance authority.

## Producer-announced GPU heap boundary

The reviewed prior-art pin is
`larpcity/larp@0b5e87d5934daf5894eece85d96cf49dcaa04abd`.
Its `heapfeed` is coupled to a staging allocator, copy-queue admission/fences,
and a distinct fed-Shadow ownership mode. Leila currently has different
GPU_UPLOAD, alias, refresh, and readback contracts. Porting only the 17 title
callbacks would not establish the single-backing ownership guarantee.

No feed hook or activation flag is included in this change. A complete feed
still needs exact title-hash/entry-byte validation, all-or-nothing activation,
CPU-write snapshots, GPU-owned exclusions, mapping coverage, staging lifetimes,
queue ordering, and readback policy to be integrated together. The present
change improves the live physical-view path without asserting those missing
contracts.
