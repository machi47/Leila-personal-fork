# Automatic diagnostics: normal Play, one report

The full fork launcher starts a local capture automatically when the user starts
a game. No profiling hotkey, shell command, GitHub account or access token is
required during play. The launcher finalizes a bounded ZIP after normal exit,
abnormal exit or Stop. Its **Show diagnostics** button reveals the finished
archive. A game hang is captured while it persists; Stop ends the session.

If both launcher and runtime terminate before finalization, the next launcher
start recovers eligible saved sessions. Live processes and uncertain process
identities preserve their files rather than being assumed dead. If a previous
game process is still present, **Stop engine and finish report** lets the user
end that runtime and retry recovery without Task Manager. Nothing is killed
automatically. A final archive
is not exposed while its writer is still active.

This is implemented capture infrastructure. It does not establish a game FPS
gain or that the cutscene-skip crash is fixed. Native Windows execution and the
capture overhead on the user's Radeon machine still require validation.

## Build the version that contains the feature

Use the complete `performance/7900xt-4k` branch. On Windows, install Git,
Rust/rustup, Node.js and Visual Studio C++ Build Tools with a Windows SDK. From
the repository root:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-auto-capture.ps1
```

This verifies the ordered patch manifest, uses Rust 1.98.1, builds the patched
runtime and packages it inside the updated launcher. Run
`target/launcher/release/leila.exe` and use Launch normally. The existing
downloaded upstream EXE does not acquire this feature just because the GitHub
source changed. The engine-only `build-performance.ps1` remains useful for
baseline/candidate comparisons, but does not build this launcher UI.

## What is retained

| Evidence | Purpose and scope |
|---|---|
| Exact runtime/launcher binary hashes, engine/translator identity and build manifest | Identify which implementation was actually run. No title asset archive is hashed or copied. |
| Requested settings and explicit launch arguments/switches | Preserve the Series X/4K/RT/FG workload identity without dumping inherited environment variables. |
| Hardware, OS and display-driver metadata | Identify machine/driver context; registry-reported adapters remain labelled as reported adapters. |
| Frame interval CSV and session summary | Capture host-present cadence, stalls, draw/dispatch counts, shader/PSO work, copy/readback/queue timing, local/non-local budgets and process/system memory. |
| First 64 and worst 64 frame rows | Keep startup behavior and the largest observed intervals after old ring data is overwritten. These samples are not an unbiased frame-time distribution. |
| Independent process samples | Periodic cumulative CPU time, resident/private memory and I/O counters continue even if no new frames arrive. They are not GPU utilization or a sampled call stack. |
| Runtime/preload stdout and stderr | Preserve bounded recent logs and explicit ring order; preload retries identify the retained attempt. |
| Lifecycle events, process identity and termination | Separate successful exit, Stop, process-query uncertainty, launch failure, abnormal exit and recovered incomplete sessions. |
| New title-specific `crashes.log`, when available | Keep a bounded excerpt of the crash log generated during this session. Missing crash evidence is explicit. |

Not every CSV field is present at every sample. Empty/unknown measurements stay
unknown. The report does not invent zeroes for failed process queries or infer
an internal render resolution from the 4K output setting.

The generated archive contains a human-readable `README.txt`, `manifest.json`,
`metadata.json`, `frame-summary.json`, bounded CSV/log files and available crash
text. The manifest enumerates included, missing, truncated, rejected and
budget-omitted entries with source size and included-content hashes. Archive
completeness is separate from frame coverage; a periodic checkpoint is not a
complete final trace. Structured redaction preserves JSON/JSONL validity and
exact large integer counters.

## Bounded recording and reporting

The **finished ZIP hard limit is 16 MiB**, including its central directory. This
is this project's chosen report limit, not a statement about any chat service's
current upload limit. Inputs have a separate 14 MiB budget, leaving space for
the manifest, ZIP overhead and compression expansion. Summary, crash and frame
evidence has priority over bulk logs. The writer rejects output beyond the hard
limit; it never labels an unfinished ZIP as ready.

The engine retains four 1 MiB recent-frame segments. First/worst sample files
are capped at 256 KiB each, and the summary is capped at 256 KiB. Segment
generation and host-row numbers define order; `000` is not necessarily oldest.
Whole-session numeric aggregates continue after old raw rows are overwritten.
Queue losses, overwritten old rows, pending rows and checkpoint failures are
reported separately.

The frame producer uses the existing nonblocking bounded queue. Formatting,
aggregation and writes run in its recorder thread. Flush and summary checkpoint
cadences target 250 ms and two seconds respectively. Receive batches are bounded
so a continuous backlog cannot starve checkpointing. These cadences are targets,
not guaranteed recovery bounds: scheduling delays, queued rows, a process kill
or storage failure can lose more recent data.

Independent process samples use four 128 KiB segments and a two-second target
sample cadence. Launcher heartbeat writes are coalesced to ten seconds.

Launcher stdout/stderr readers are independent, bounded and created before a
child receives a pipe. They keep draining if a log write fails, and final
draining is bounded when inherited handles remain open. Rotation summaries
identify ordering, discarded bytes, errors and completion. Oversized lines do
not grow an unbounded progress parser. Completed reports have eight-session
retention; live/uncertain captures are preserved for recovery.

Normal Play does not enable full per-pipeline/pixel query floods, an ETW trace,
GPU frame capture or a memory dump. Existing card-meter list totals and logs are
retained. More intrusive profiling can be added as a targeted capture after a
report identifies the subsystem; this default is not a complete execution trace.

## How to interpret the measurements

Frame CSV rows correspond to the engine's host-present callback path. Title
present deltas are separate columns. Neither is a verified count of physically
displayed generated frames. A requested 2x frame-generation multiplier is
configuration, not evidence of 120 displayed FPS. Summary percentile values are
nearest-rank **bucket bounds**: 0.25 ms buckets through 256 ms, then logarithmic
subdivisions. Raw recent frames support exact analysis within their coverage.

The summary's column aggregates specify their raw source unit: durations can be
nanoseconds or microseconds, memory values are bytes, and integer counters have
their declared gauge/delta kind. CSV formatting converts durations to milliseconds
and memory to decimal megabytes. Deltas are formed before enqueueing; lost rows
can therefore omit intervals from totals. No extrapolation fills those gaps.

The overlay's GPU BUSY is a queue-empty estimate. Existing card-meter list/sync/
check columns use delayed GPU timestamp queries and are a different measurement.
CPU waits overlap GPU work, so summing them overstates independent cost. Shared
GPU allocation does not measure PCIe transfer rate or prove eviction. No separate
ray-tracing pass cost is claimed by this default capture.

See [SCREENSHOT-PRIORITIES.md](SCREENSHOT-PRIORITIES.md) for the source-backed
priority order from the user's screenshots: dependency/readback handling,
faithful traversal and shader work, and memory duplication/copies.

## Failure and data handling

Capture errors are shown in the launcher and retained when possible; they do not
justify failing an otherwise viable game launch. Partial reports remain useful
and identify their gaps. If final packaging cannot complete, the session stays
available for recovery rather than disappearing. PID plus creation/executable
identity protects recovery from ordinary PID reuse. An unverified process is
not treated as exited.

Only known diagnostic filenames and the validated title crash-log path are
collected. Recovery metadata cannot supply arbitrary source paths. Symlink/
reparse sources and unexpected files are excluded. Game assets, saves and full
memory dumps are outside the archive. Known directory roots and common
credential patterns are redacted; arbitrary log text cannot be guaranteed
anonymous. The application performs no GitHub commit or network upload.

Temporary archive files use `.partial`; publication follows ZIP finalization,
flush, size validation and rename. File retention operates only on recognized
completed diagnostics sessions and known files, not on game data or arbitrary
folders.

## Implementation map

- `engine/patches/0026-bounded-automatic-diagnostics.patch`: resolved
  `leila-gpu/src/bench.rs` plus `bench/diagnostics.rs`, using the existing frame
  sampling and nonblocking producer.
- `launcher/src-tauri/src/diagnostics.rs`: session records, bounded extraction,
  metadata, archive cap, structured JSON redaction, recovery, safe sources and retention.
- `launcher/src-tauri/src/launch.rs`: Play/Stop/process lifecycle integration,
  output rings, process sampling and capture status.
- `launcher/src-tauri/src/system.rs`: allowlisted driver metadata.
- `launcher/src/{App.tsx,lib/api.ts,screens/Play.tsx}`: recording/status and
  report-reveal UI; no gameplay setting changes are required for capture.
- `scripts/build-auto-capture.ps1`: pinned full launcher build with manifest
  verification; `scripts/build.ps1` embeds runtime build provenance.

Current test counts and exact evidence live in [../VALIDATION.md](../VALIDATION.md)
and `evidence/2026-12-06/automatic-diagnostics/`. Native acceptance must exercise a
normal exit, cutscene crash, Stop during a hang, launcher termination/restart,
and a long run that rotates files, then inspect the single completed archive.
Verify that opening the report button selects the ZIP and that selected game
settings and rendered output remain identical.
