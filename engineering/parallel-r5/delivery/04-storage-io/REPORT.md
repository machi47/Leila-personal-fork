# Lane 04 — completion-driven owned storage source reads

**State: partial.** Production candidate patches and 10 Rust ownership/native fixtures committed; scoped patch application and synthetic component model verified. No Rust compiler or Windows runner available. No compiled engine, native test pass or game speedup claimed.

## Baseline and ownership

Anchor 74ab0c91b52e25231bab61e94c8d36bc3c43999f; frozen source ab1c98144a06a684cceb48fa603e9a0bfddbf852; expected engine tree b0823df7f44df05c771124b520a733542162b979. Inspected all 84 recipe diff headers. Exactly 0045, 0080 and 0084 change dstorage.rs. Their SHA-256 values match provenance; all 37 relevant root hunks applied at exact line/context with matching Git blob identities. All 29 lane hunks apply to the scoped sources and new files. See evidence/scoped-validation.json. No full-engine checkout or git-am qualification: container cannot reach GitHub and has no Rust toolchain. Connector permits repository reads/writes only. Mail-format patches have complete context but are not genuine git-format-patch exports; validate/re-export on reconstructed tree. No shared attachments, dependencies, Cargo/lockfile, launch defaults, GPU or release changes.

## Production change

- Opt-in LEILA_DSTORAGE_IOCP=1 at process start. Valid nonzero file-backed ZLIB and/or BCPACK requests in Io::Handles eligible. Raw guest writes, memory sources, unsupported options and explicit one/direct/legacy overlapped/windows DLL modes remain synchronous. No changes to native DLL ABI.
- Original Job, HeldFile, sequence, staging reservation and error identity retained. Cached ReOpenFile FILE_FLAG_OVERLAPPED handle, stable heap Pending, UnsafeCell<OVERLAPPED> and owned Scratch. No kernel pointer to guest memory or stack OVERLAPPED. One dispatcher owns the issued map and retry deadlines. Immediate success and ERROR_IO_PENDING both await a packet; failed submission without ownership enters retry/error.
- Maximum 16 owners across admission, inbox, kernel, retries, ready and decoding/landing. Ready queue bounded by same owners; service ready first. Existing conservative capacity accounting forced for eligible async work, with oversized-request exception and bounded fairness retained. Reject unexpectedly larger source allocation. Existing scratch RAII and pool policy retained. No worker count tuning. Four workers on 16 processors unchanged.
- Atomic cancellation boundary before decode. CancelIoEx success or ERROR_NOT_FOUND is not completion; keep memory/file/job until actual drain. Cancelled work retires without guest write; claimed decode and synchronous work retain original irrevocable semantics. Close waits for original running entries. Failure to initialize/attach falls back; port faults stop new async work. Failed drain/panic retains issued owners rather than risking use-after-free; close can strand on unrecoverable fault. Process-lifetime dispatcher.
- Completion only queues Ready. execute_prepared consumes Scratch directly as Held::Scratch, no reread/copy. Existing zlib/BCPack, physical-page landing, decoded-prefix remap reuse and Lane::flush ordering unchanged. Drop source scratch before releasing staging. First error remains in request order. Decoder occupied duration excludes async wait; end-to-end stream timestamps remain inclusive.
- Scheduler lock released before file attach/allocation/inbox. Dispatcher releases inbox before scheduler publication; no scheduler lock held across storage wait or decode. No shared CPU admission or graphics interface changes. Saved Series X/4K/FSR/FG choices preserved.

## Evidence

Ten new Rust tests, seven deterministic fake-completion and three native temporary-file fixtures. Cover out-of-order bytes/status/fence/event, cancellation before submission/after admission/during I/O/ready/landing, close/file ownership, partial/EOF/retries/invalid counts/first error, successful partial source with fragmented remap and exact prefix, owner cap/fairness/oversized progress, native file parity/cancel-before-drain, injected scratch allocation failure and cached association fallback. Fake fixtures use production read-step, control, Job, ready and retirement structures. Not proof of Win32 behavior. All ten new and existing native selectors are unexecuted; see native-tests.json. Isolated test schedulers deliberately retained until process exit to cover detached close-thread failure unwind.

### Measured component model

evidence/benchmark.py ran on Linux with Python 3.13.5 and zlib 1.3.1. Seed 404; two repetitions per mode for three latency profiles; 96 requests per run; same four decoders; 16 completion owners; 32 MiB budget; 256 KiB decoded per request. Real zlib decode and CRC/length assertions validated all 1,152 requests. Independent synthetic storage deadlines; no native disk/IOCP or game performance claim. Script and raw result hashes match local execution.

| Profile | Sync MiB/s | Completion MiB/s | Sync p95 ms | Completion p95 ms |
|---|---:|---:|---:|---:|
| Warm | 655.561-716.483 | 953.535-1265.806 | 30.154-33.911 | 17.004-22.129 |
| Mixed | 51.687-51.720 | 166.822-168.863 | 413.093-413.324 | 123.420-126.180 |
| Slow | 23.203-23.380 | 80.171-80.593 | 945.740-953.510 | 264.853-266.026 |

Mixed decoder blocked time: 1738.257-1738.663 ms vs zero modeled disk wait. Explicit payload allocations equal (192/run); peak accounted payload 1,311,064 vs 4,457,824 bytes; reserved peak 2,097,496 vs 8,389,984 bytes. More outstanding ownership is the trade-off. Budget not saturated. Model excludes allocator/zlib internals, storage bandwidth contention, Windows overhead, GPU and page landing. Raw runs include slower outcomes.

## Acceptance and rollback

Before activation: reconstruct and hash all 84 patches; verify exact engine tree; apply/re-export genuine format patches; compile and run all native selectors with nonzero exact counts, opt-in/off parity, actual pending and immediate-success cases, native submission fault/race/drain tests. Allocation fixture injects scratch allocation failure, not global OOM. Native fixtures do not force ERROR_IO_PENDING; real ReadFile submission faults still need qualification. Measure actual retained memory and dispatcher fault recovery, including permanently stranded close risk. Disable by unsetting or setting LEILA_DSTORAGE_IOCP=0 and restarting. No FPS promise. Lane 09 owns integration, lane 10 release. Do not silently promote this partial packet.
