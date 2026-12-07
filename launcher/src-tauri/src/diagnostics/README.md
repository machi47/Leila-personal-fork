# Local diagnostics session and archive module

`../diagnostics.rs` is independent of Tauri. The launcher starts it before preparation, records owned child identities and lifecycle checkpoints, supplies the engine's `LEILA_BENCH_CSV` stem, drains bounded logs, and calls `finish` only after all owned writers and game processes have stopped. Every public operation returns an error to the launcher; capture failure must not terminate or stall the game.

## API and ownership

- `DiagnosticsSession::start(root, metadata, redactions)` creates an internal session directory and atomically persists its initial record.
- `directory`, `frame_csv` and `events_path` expose only that session's destinations. `frame_csv` returns `frames.csv`; the engine writes numbered siblings.
- `merge_metadata` persists full launch flags, settings, build identity and driver information independently of the smaller lifecycle events.
- `set_pid` records a PID, creation identity and executable-path hash. Recovery never treats a PID alone as proof of ownership.
- `checkpoint` records a bounded lifecycle event and last stage. `heartbeat` updates launcher liveness without adding events, coalescing writes to ten seconds.
- `copy_crash_log` accepts only `<8-hex-title-id>/crashes.log` beneath a launcher-established approved data root. External paths are never retained for recovery.
- `finish` writes and fsyncs a `.zip.partial`, verifies the finished size, then renames it to `.zip`. `recent` and `latest` expose only validated final archives.
- `recover` preserves live or uncertain owners. Once all recorded processes are gone, it produces a partial archive from validated session-local sources. A different process creation identity establishes PID reuse; an executable mismatch with the same creation identity remains uncertain.

## Bounds and scope

The final ZIP has a **16 MiB hard writer limit**, including seeks and the ZIP central directory. Capture input has a separate 14 MiB budget. Priority order is summary/events/crash and process evidence, engine frame history and log-order summaries, game logs, then preload logs. Every source has its own limit; `manifest.json` records inclusion, absence, rejection, truncation or budget omission and the hash of included bytes.

Allowed data is limited to the fixed engine frame files, process samples, four stdout/stderr rotations per launch/preload stream, their summaries, the bounded title crash log, and generated control documents. Unknown files, game assets, saves, environment dumps and full memory dumps are excluded. At most eight valid completed bundles are retained; pruning removes only known files in their associated session folders. Incomplete sessions are preserved for recovery.

Metadata is capped at 128 KiB, lifecycle events at 256 KiB, engine rotations at 1 MiB each, engine summaries at 256 KiB, first/worst samples at 256 KiB each, process rotations at 128 KiB each, log-order summaries at 64 KiB, and archived stdout/stderr segments at 1 MiB each. The shared 14 MiB text budget still applies. Truncated sources retain their beginning and end with an explicit marker. An oversized metadata value becomes an explicitly marked bounded excerpt.

Capture controls travel through explicit launcher-owned `--set` arguments as well as the process environment: the engine clears ambient switches during normal startup. Request metadata is not proof of activation. `frame_coverage.recorder_activation_confirmed` requires a recognized engine-produced checkpoint and does not imply complete trace coverage. The launcher also requests release-compatible DRED command breadcrumbs; it does not enable the heavyweight debug layer or change the shader translator's compiler features.

An archive can contain every requested bounded source while its engine summary still says `recording`. `archive_completeness` therefore describes the archive; `frame_coverage` separately reports periodic versus terminal checkpoints, observed/lost/pending rows, checkpoint failures and ring retention. Missing or malformed summary data stays unknown. Loss, failed writers and outstanding work mark the archive partial. No state asserts that a full execution trace exists.

## File safety and privacy

All ZIP names are fixed, plain ASCII basenames. Sources reject symlinks/reparse points and non-regular files; opened handles are checked against the approved root. Linux opens use `O_NOFOLLOW | O_NONBLOCK` and verify `/proc/self/fd`; Windows uses reparse-aware opens and `GetFinalPathNameByHandleW`. A platform without safe handle verification fails closed. Recovery validates the session directory identity and never opens a source path supplied by stored JSON.

Known user/install/game/cache roots, common credential fields, Basic/Bearer values and URL credentials are redacted. Metadata values are recursively redacted. **This is not a guarantee of anonymity:** truncation and raw log rotation can remove recognition context, and unknown sensitive formats can remain. README and manifest explicitly require review before sharing. There is no network upload code.

JSON and JSONL are redacted after parsing their values, so escaped quotes remain valid and numeric credential fields become quoted redaction markers. Unchanged valid JSON retains its exact source bytes. The existing `serde_json` package's `arbitrary_precision` feature preserves engine `u128` counter values when changed JSON is serialized. Incomplete or oversized JSON is retained as valid escaped excerpt records with explicit diagnostic markers; JSONL truncation retains whole records where possible.

## Portable verification

Run from the repository root:

```sh
cargo test --manifest-path launcher/src-tauri/src/diagnostics/portable-tests/Cargo.toml
```

The standalone harness uses the same dependency versions and production module without building Tauri. Tests cover the final ZIP cap and central-directory failure, bounded incompressible input, allowlists, redaction, interrupted recovery, process identity uncertainty/reuse, symlink rejection, path validation, retention, concurrent checkpoints, metadata/heartbeat bounds and coverage semantics. The fixture in `fixtures/` was produced by the actual bounded engine recorder with 512 synthetic rows, five 500 ms spikes, 1 MiB copyback per row, and the user's reported memory-budget values; it contains no game data. Its exact CSV/JSON bytes, raw units, counts, ordering and first/worst samples must survive bundling.

The deliberate cap-failure test can print the ZIP library's expected `ZipWriter drop failed` diagnostic even when the test passes. Linux tests do not validate Windows filesystem/process behavior or real GPU capture; the production launcher must also be checked for its Windows target and exercised on Windows.
