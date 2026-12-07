# DirectStorage: cancel abandoned reads and retain materialized bytes

This change operates on Leila's actual DirectStorage request, worker and page
landing paths. It does not assume a GTA VI archive format, replace title scripts,
change texture quality or add a speculative host-ready asset cache.

## Work removed

### Pending reads now honor cancellation

`cancel_with_tag` previously logged a warning and ran every request anyway.
It now removes matching unsubmitted and submitted-but-not-started reads from
the named queue under the scheduler mutex. Matching uses the exact expression
`(tag & mask) == value`; a zero mask and zero value cancel all pending reads.
There is no persistent cancellation rule that could affect later enqueues.

Every cancelled pending request avoids its file read, decompression and final
write. This can reduce abandoned streaming work when a title changes demand,
including a transition, but the target game's invocation rate is unmeasured.
It does not establish that cancellation caused the reported cutscene crash.

The Xbox contract permits cancellation to miss a read already in progress and
states that a cancelled request is not an error. Running jobs therefore retain
their file references, guest destination ownership, staging reservations and
status dependencies until normal completion. Cancellation leaves statuses,
fences and events queued. Submitted notifications can complete once all earlier
surviving requests finish; unsubmitted notifications still require submission.
Earlier failures remain errors. The call wakes both workers and producers waiting
for queue capacity without waiting for synchronous I/O to finish.

Primary contract:
[Microsoft, IDStorageQueueX::CancelRequestsWithTag](https://learn.microsoft.com/en-us/gaming/gdk/docs/reference/system/dstorage/interfaces/idstoragequeuex/methods/idstoragequeuex_cancelrequestswithtag?view=gdk-2604).

### A scattered landing retains the decode scratch it already needed

The final destination path first attempts a directly writable contiguous
physical-page window. When that is unavailable, `into_pages` already had to fill
owned scratch before copying it into the requested physical runs. Previously it
dropped that successful scratch immediately after the copy. A changed page list
could consequently repeat the final decoder and scratch acquisition on each
of the three mapping attempts.

The owned successful result now remains in a request-local `Decoded<Scratch>`
slot through mapping validation and retries. A later mapping uses the exact
verified prefix without re-reading, re-decoding or reacquiring that scratch:

| Existing destination path | Work preserved or removed |
| --- | --- |
| Contiguous window, unchanged mapping | The existing direct fill remains; no new scratch allocation or extra copy. |
| Fragmented mapping followed by two remaps | One allocation/fill instead of three; all three required landings and write notices remain. |
| Direct first mapping, fragmented second mapping, third remap | The second attempt's necessary scratch is retained for the third; no unsafe replay from the first guest destination. |
| Raw file read through fragmented destination fallback | Successful owned read bytes can be reused for remaps, avoiding repeated reads. |
| Zlib-only compressed request | Reuses the final inflate result; the source read was already outside the mapping loop. |
| Zlib followed by BCPack | Reuses the final BCPack result; the intermediate inflate was already outside the mapping loop. |
| Failure or excessive reported output length | No retained publishable result; no partial scratch contents land in guest pages. |

The independent eager replay control remains default-off. It can still stage
even initially contiguous compressed destinations when explicitly selected.
The new lazy retention needs no flag because it reuses owned bytes the old
fragmented path already materialized. It adds neither a complete decode buffer
nor a landing copy to that path. Capacity remains charged by its RAII lease,
and the scheduler reservation remains held through `execute`, not just through
file I/O. Remap limits, unknown-list handling, exact success notices and
conservative failed-write notices remain unchanged.

### Fitting requests cannot refill staging indefinitely

The existing `LEILA_DSTORAGE_STAGING_NEXT` behavior could keep bypassing a
staging-blocked priority winner whenever another lane offered a smaller read.
It now permits at most four such starts before waiting for in-flight work to
drain enough for the winner. Partial drain and alternating blocked winners do
not reset the allowance; a finished or removed winner cannot leave a stale gate.
An oversized request can still start when no other staging is held.

The maximum-four policy follows the prior-art scheduler in
[CNF/Larp AMD](https://github.com/larpcity/larp/tree/0b5e87d5934daf5894eece85d96cf49dcaa04abd),
adapted to Leila's request ownership. No earlier staging-release boundary was
ported. The priority selection also uses one minimum traversal instead of
separate class and lane traversals. This is an admission fairness bound, not a
wall-clock completion guarantee, and it does not silently enable the existing
optional fitting-lane policy.

### Page-list waits reuse their allocation

While waiting for the title to populate a physical-page list, `page_list`
previously allocated a new vector on every 1 ms poll. The request's list length
is fixed, so polling now rereads each volatile entry into the existing slice.
It retains the original timeout and page-known checks.

## Verification and limits

The portable fixture imports the production `transfer.rs`; it passed **14 tests**
on the Linux development host. New cases execute three mapping landings with
one allocation and one fill, verify stale-tail exclusion and allocation/decode
failure behavior, and keep four workers' retained capacities live until all
landings finish. In the 100-byte synthetic short-output case, decoder calls and
scratch acquisitions fall from three to one; the required copied bytes remain
51 (three exact 17-byte prefixes).

Native tests are grouped under `modules::dstorage::tests::round4` (**11 tests**).
They cover tag/mask/zero-mask and queue boundaries, future enqueues, a running
file/decode job concurrent with cancellation, status/fence/event preservation,
earlier errors, three starvation/cancellation scenarios, actual fragmented
physical pages, failed decode nonpublication, the direct contiguous path, and
1,500 list refreshes using the same allocation. The existing
`a_list_that_changes_during_the_write_has_its_new_pages_written` test now expects
one fill for its fragmented-first case and two for its direct-first case.

Commands:

```text
rustc --edition=2024 --test tests/fixtures/dstorage-transfer.rs -o dstorage-transfer-tests
./dstorage-transfer-tests
cargo test -p leila-hle --lib --features diagnostics modules::dstorage::tests::round4 -- --nocapture
cargo test -p leila-hle --lib --features diagnostics modules::dstorage::tests::a_list_that_changes_during_the_write_has_its_new_pages_written -- --exact
```

Native execution and target-machine gameplay remain release/acceptance gates.
These work counts do not imply an FPS gain or confirm a cutscene-crash fix.

The initial Linux-to-Windows check was blocked by unavailable `ml64.exe` and
`lib.exe`. A Rust-only check using the BLAKE3 pure build-script path and Cargo's
mimalloc native-link override reached `leila-gpu` before the host terminated
that compiler with SIGKILL. It did not reach the HLE tests and is not recorded
as a pass. The integrated build performs its own check and native Windows CI
must compile/link the ordinary C/ASM dependencies and execute the tests above.
