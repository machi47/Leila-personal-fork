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

The automatic workload-evidence extension is described in
[AUTOMATIC-WORKLOAD-EVIDENCE.md](AUTOMATIC-WORKLOAD-EVIDENCE.md). It now retains
actual original/translated shader bytes, selected GPU resource contents and
exact command operands in the same attachment. Normal Play also requests one
intrusive initial workload capture; its live frame rates are explicitly
ineligible for FPS acceptance. After game exit the bundled helper exports
structured evidence and attempts guarded unchanged replay.

This infrastructure does not establish a game FPS gain or that the cutscene-skip
crash is fixed. The preceding 63-patch release passed native Windows CPU/DXIL
gates and full packaging. The new collector has its own native build gate;
[../VALIDATION.md](../VALIDATION.md) records the exact source and current result.

The [109-item crosswalk](SPACE-CHECKLIST-CROSSWALK.md) keeps the original capture
and performance requests visible. [NEXT-OPTIMIZATIONS.md](NEXT-OPTIMIZATIONS.md)
contains 32 additional proposals, including escalation from a persistent phase
to bounded native stack evidence.

## Build the version that contains the feature

Use the complete `performance/7900xt-4k` branch. On Windows, install Git,
Rust/rustup, Node.js and Visual Studio C++ Build Tools with a Windows SDK. From
the repository root:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-auto-capture.ps1
```

This verifies the ordered patch manifest, uses Rust 1.98.1, builds the patched
runtime plus the separate evidence-analysis helper and packages both inside the updated launcher. Run
`target/launcher/release/leila.exe` and use Launch normally. The existing
downloaded upstream EXE does not acquire this feature just because the GitHub
source changed. The engine-only `build-performance.ps1` remains useful for
baseline/candidate comparisons, but does not build this launcher UI.

## What is retained

| Evidence | Purpose and scope |
|---|---|
| Exact runtime/launcher binary hashes, engine/translator identity and build manifest | Identify which implementation was actually run. No whole title asset archive is hashed or copied; selected captured GPU resource bytes are retained separately. |
| Requested settings and explicit launch arguments/switches | Preserve the Series X/4K/RT/FG workload identity without dumping inherited environment variables. |
| Hardware, OS and display-driver metadata | Identify machine/driver context; registry-reported adapters remain labelled as reported adapters. |
| 119-column frame CSV and session summary | Capture host-present cadence, stalls, draw/dispatch counts, shader/PSO work, copy/readback/queue timing, local/non-local budgets and process/system memory. Release Close failures and recovered-empty recordings are explicit. |
| First 64 and worst 64 frame rows | Keep startup behavior and the largest observed intervals after old ring data is overwritten. These samples are not an unbiased frame-time distribution. |
| Independent process samples | Periodic cumulative CPU time, resident/private memory and I/O counters continue even if no new frames arrive. They are not GPU utilization or a sampled call stack. |
| Independent `phase-state.json` | Retain bounded active phases, thread/frame/detail identities and inclusive CPU durations even when no new frame completes. Includes native SR dispatch and separate FSR disable/drain/destruction phases; it is not a native stack or GPU duration. |
| Sampled completed GPU queries in normal logs | Approximately one in 256 eligible pipeline bindings, capped at 32 per host present. Actual producer queue/fence completion governs reading and reuse. Samples locate observed hot hashes, not every pass's exclusive cost. |
| Runtime/preload stdout and stderr | Preserve bounded recent logs and explicit ring order; preload retries identify the retained attempt. |
| Lifecycle events, process identity and termination | Separate successful exit, Stop, process-query uncertainty, launch failure, abnormal exit and recovered incomplete sessions. |
| New title-specific `crashes.log`, when available | Keep a bounded excerpt of the crash log generated during this session. Missing crash evidence is explicit. |
| Optional bounded `modifications.toml` | Preserve declared modification identity and contracts, not referenced game assets, DLLs or shader payloads. Missing or truncated evidence is explicit. |

Not every CSV field is present at every sample. Empty/unknown measurements stay
unknown. The report does not invent zeroes for failed process queries or infer
an internal render resolution from the 4K output setting.

The archive also includes the actual shader/workload payloads and decoded reports listed in
[AUTOMATIC-WORKLOAD-EVIDENCE.md](AUTOMATIC-WORKLOAD-EVIDENCE.md).

The generated archive contains a human-readable `README.txt`, `manifest.json`,
`metadata.json`, `frame-summary.json`, bounded CSV/log files and available crash
text. The manifest enumerates included, missing, truncated, rejected and
budget-omitted entries with source size and included-content hashes. Archive
completeness is separate from frame coverage; a periodic checkpoint is not a
complete final trace. Structured redaction preserves JSON/JSONL validity and
exact large integer counters.

## Bounded recording and reporting

The **finished ZIP hard limit is 448 MiB (469,762,048 bytes)**, including its
central directory. This replaces the previous arbitrary 16 MiB report policy.
Payload space is 440 MiB. Normal logs/summaries retain a separate 14 MiB allowance;
structured evidence has a 64 MiB total allowance / 16 MiB per file. The manifest
has a 4 MiB limit. Complete binary members are streamed and hashed through a
128 KiB buffer; oversized binaries are omitted whole. The five raw replay files
are admitted or rolled back together, and optional PNGs have lower priority.
The writer never labels an unfinished ZIP as ready.

The strict managed-directory allowlist now admits shader binaries and selected
replay payloads in addition to the original report files. It has a 4,480-entry
archive safety bound. `phase-state.json` remains capped at 64 KiB and
`modifications.toml` at 16 KiB. The collector does not follow arbitrary paths
named inside modification manifests or evidence reports. Binary GPU contents
and shader bytes are preserved exactly; text redaction does not corrupt them.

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

Normal Play retains bounded pipeline sampling alongside existing card-meter
list totals and now enables the initial workload recorder and shader exporter.
The recorder can idle GPU queues and alter scheduling while taking a snapshot.
Session metadata therefore marks these live FPS observations as capture
instrumented and ineligible for an equivalent-work speedup claim. It does not
automatically add ETW, a full process-memory dump or Radeon hardware counters.
Query ownership still follows actual recording/reset/execute/signal events and
producer-fence retirement. Formatting/logging remains outside submission and
shader-name locks. The new workload evidence has its own explicit coverage.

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

The older overlay's GPU BUSY was a queue-empty estimate, now labeled **GPU QUEUE
EST**. Card-meter list/sync/check columns and sampled pipeline queries use
completed GPU timestamps and are a different measurement. Producer-fence
retirement fixes ownership, not cross-queue clock calibration. CPU waits overlap
GPU work, so summing these values overstates independent cost. Shared GPU
allocation does not measure PCIe transfer rate or prove eviction. No complete
ray-tracing pass cost is claimed by this default capture.

Native SR logs distinguish queued, recorded, spatial fallback, failed and
discarded work. The panel reports an observed successful provider/render sample
or an explicit missing/failure state; the mini HUD reports FSR **target 2x**.
These are recording/presentation observations, not proof of generated frames
reaching the monitor. A provider error after it may have changed recording state
is retained as failure, not hidden by an unproven recovery draw.

Ordinary-release `close_failures` and `empty_recoveries` identify erased command
recordings even when per-draw drops stay zero. The analysis kit keeps the timing
intervals but invalidates an equivalent-work improvement when that happens.
A complete ZIP containing those intervals is still not a valid equal-rendering
speedup. Unknown coverage, lost rows and missing measurements remain unknown.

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

- `performance-provenance.json`: current ordered patch hashes and resolved tree.
  Patch 0026 introduced capture; later patches extend the schema, independent
  phases, query ownership and runtime outcomes. Do not build that patch alone.
- Resolved `crates/leila-gpu/src/bench.rs`, `bench/diagnostics.rs`,
  `bench/phases.rs` and `cardmeter.rs`: frame schema, bounded recorder, independent
  phases and producer-fence GPU sampling.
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
