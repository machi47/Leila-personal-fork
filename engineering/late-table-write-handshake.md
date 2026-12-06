# Late writes to direct buffer descriptor tables

## Scope and source evidence

This change adapts the cause described in [ReVIctory PR 178](https://github.com/ReTerryDavis/ReVIctory/pull/178), merged upstream as `c40330951c4071c0222d20a3c0a00acdbe8ce13a`. The upstream performance and visual reports belong to that implementation and machine; they are not Leila measurements.

In this Leila tree, `draw.rs::State::table_entry` can finish translating a draw whose host descriptor table points at a title heap slot. A later synchronous descriptor API write calls `HostHeap::mirror_inner(..., for_draw = false)`. The old buffer branch sets `later = true`, writes a deferred/null host descriptor, and expects a later draw translation to make it. The earlier, already-closed draw does not perform that translation again. Moreover, its recorded `Step::Refresh` can still refer to the previous buffer owner and range.

The existing `table_read` stamps are texture-residency metadata. They are conditional on that feature, may describe copied/snapshot tables, use relaxed ordering, and are not published before every direct record/cache read. They remain unchanged.

The new default-on `LEILA_TABLE_WRITES` path covers **read-only buffer SRVs in direct title tables, written by synchronous descriptor create/copy APIs after a same-frame table read**. `LEILA_TABLE_WRITES=0` selects the previous behavior for a diagnostic comparison. It does not repair raw title-memory heap writes discovered by background synchronization, UAV/CBV writes, or texture descriptor updates. It does not replace the complete lifetime protocol for command lists reused across arbitrarily many frames.

## Implemented behavior

1. A separate per-slot 64-bit stamp is published before the raw descriptor read and before a `SAME_ENTRIES` cache hit. Sequentially consistent publication and the writer's store/load fence form the read/write handshake. A late recording cannot move a slot stamp backward. Frame zero and the unrepresentable final token are refused; no truncated 32-bit frame comparison is used.
2. Only synchronous API mirroring carries the explicit `QueueFlusher::title_writes` origin. Ordinary/background `QueueFlusher::new` cannot activate immediate late-buffer handling. This matters because heap synchronization can finish after submission preparation; publishing a newly discovered backing at that point would be too late to add its refresh safely.
3. An eligible write makes the descriptor immediately. Its kept D3D12 resource must be the exact resource owned by `buffer_copy`'s retained `Arc<Shadow>`. If that correspondence cannot be established, the code keeps deferred/null behavior and increments a refusal counter.
4. Each `HostHeap` owns a note map indexed by its actual slot. There is at most one retained note per slot, current/prior-frame notes expire, and heap destruction destroys the map. There is no global 64-note cap and no delayed dereference of a raw title descriptor handle. The heap registry read guard pins each heap during collection; the existing slot lock and made-key/resource checks reject overwritten notes.
5. Submission collection retains actual shadow owners, releases the heap registry guard, preserves normal read metadata and shadow-forwarding behavior, and deduplicates exact owner/address/length ranges. The refresh prefix is inserted **before** `Batch::copy_spans`, watch requests, card-step preparation, and existing dependency checks. It participates in those checks rather than adding an unconditional GPU wait or a global queue drain.
6. A closed list's previous late-refresh prefix is replaced on resubmission, before any other prefix jobs are inserted. Repeated submissions within the covered frame cannot append an unbounded series of refresh records. Reset clears the prefix count with the existing deferred metadata. The generated submission `Handoff` owns its prepared lists/ranges; it does not retain a borrowed slice into this mutable prefix.

The counters are cumulative immediate descriptors made, refresh ranges handed to submission, stale ownership notes rejected, and owner mismatches refused. They appear at most once every five seconds in the normal engine log after this path has been used. The automatic diagnostics bundle already captures that log. These counters establish how often the path is used; they do not measure an FPS benefit or per-draw exclusive time.

### Submission contract

The refresh snapshot does not take a global descriptor-write lock. An API call can physically rewrite a slot after collection and before the internal `ExecuteCommandLists`, particularly with split publication. Correctness relies on the existing [D3D12 descriptor-table contract](https://learn.microsoft.com/en-us/windows/win32/direct3d12/advanced-use-of-descriptor-tables): once a title submits a command list, it may not change the referenced heap entries until their GPU use finishes. [`DESCRIPTORS_VOLATILE`](https://learn.microsoft.com/en-us/windows/win32/direct3d12/root-signature-version-1-1) permits changes after recording and before submission; it does not permit them during that submitted interval. Unreferenced slots may still be written concurrently. The new path supports the former legal late-write case; it does not claim to synchronize illegal concurrent edits of an in-flight slot. A different console contract would require separate evidence and additional handling.

The existing `Host::submitted` mutex serializes prefix mutation. A non-published submission waits for prior published sends; published `Handoff` and `CardTake` values own their prepared data, so later prefix replacement does not invalidate a borrowed metadata slice. Retained notes are checked under the existing per-slot lock against both the descriptor key and the actual kept resource. Reset clears the prefix together with the deferred commands. These are source-level checks, not a substitute for the native concurrency fixture and game trace.

The stamp allocation is eight bytes per actual non-sampler slot when enabled. Notes are bounded by the slot count rather than an arbitrary global limit that would discard required refreshes. Expiration scans run once per observed frame, not once per note insertion; output deduplication sorts by owner/range rather than performing a quadratic scan for each append. The submission hook avoids scanning heaps before any note has ever been recorded.

## Validation

The portable fixture directly compiles the production helper. It covers current-frame identity and 32-bit wrap separation, 10,000 reader/writer races, 128 simultaneous late writes without a 64-entry truncation, replacement and expiry, retained owner lifetime and heap recreation, and 10,000 closed-list prefix replacements without growth. The race test exercises the actual atomics; it is not a formal weak-memory model checker.

```bash
rustc --edition=2024 --test tests/fixtures/table-write-handshake.rs -o table-write-handshake-test
./table-write-handshake-test
```

Five portable tests passed during implementation. Both the production engine and the GPU unit-test target are checked for Windows; final integrated results belong in the fork's validation record.

```bash
cargo check -p leila --features bench-remote --target x86_64-pc-windows-msvc --tests
cargo check -p leila-gpu --features bench-remote --target x86_64-pc-windows-msvc --tests
```

The ignored native regression `descriptor::host::tests::a_late_direct_srv_write_refreshes_the_new_owner_before_the_closed_draw` requires a real Windows D3D12 device and fails if none exists. It creates a registered title heap, records and closes a shader dispatch against the old buffer, rewrites the slot through the real descriptor API, and checks the new buffer's first value, last value, out-of-bounds zero, and extent after production submission. It repeats the closed list with changed source bytes, verifies background mirroring retains its prior deferral behavior, and covers the general multi-range descriptor-copy path. Run it alone to keep the global title-frame counter stable.

```powershell
cargo test -p leila-gpu --features bench-remote a_late_direct_srv_write_refreshes_the_new_owner_before_the_closed_draw -- --ignored --test-threads=1 --nocapture
```

This workspace has compiled that fixture for Windows but has not run it on D3D12. Game scenes, RDNA3 GPU behavior, DRED results, and frame-time changes remain unmeasured.

## Preserved boundaries and next discriminating work

- **Raw-memory writes:** Do not enable immediate publication from `sync_heaps` until a targeted ordering design collects any new refresh before dependency preparation, without moving all heap synchronization onto the serial submission path. Test asynchronous heap synchronization that completes after the preparation snapshot.
- **Cross-frame reusable lists:** Notes currently retain the same current/prior-frame scope as the upstream repair. A reusable-list extension needs recording identities, exact slot associations, and heap lifetime ownership so that it can refresh changed slots indefinitely without scanning every historically read buffer on every submit. Test a closed list reused after multiple title frame advances and a heap/address reuse before doing this.
- **UAV/CBV support:** `View::is_buffer()` also includes UAV and placed-texture cases. Broadening that predicate would require the UAV writeback/state contract and CBV snapshot semantics. Do not infer safety from the SRV fixture. Test GPU-produced input and overlapping writer/reader aliases for any expansion.
- **Compiler workarounds:** No dimension-query substitution or uniformity annotation was enabled in this change. Those need exact emitted shader cases, stage/resource contracts, and DXIL/GPU parity fixtures. A descriptor ordering repair does not establish that a shader query or divergence classification is wrong.

Acceptance on the user's GPU is removal of the reproducible late-slot defect with matching buffer contents, unchanged bounds, no new device errors, and bounded preparation/collection cost. Keep the old path available for A/B comparison; no game-file changes or image-quality reductions are involved in this repair.
