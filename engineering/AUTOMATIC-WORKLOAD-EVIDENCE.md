# Automatic workload evidence in one attachment

## Implemented contract

Normal Play in the full fork launcher now requests actual shader and host-GPU
workload evidence, then packages the retained evidence into the same report as
the frame, phase, process and crash records. There is no account token, automatic
upload, manual capture hotkey or separate profiler installation in this path.
The first background ZIP is requested **15 minutes after game startup**, then
approximately every 15 minutes while playing. **Show diagnostics** reveals the
latest published ZIP without ending the session. After the game exits, the
launcher runs the bundled analysis helper and produces a separate final ZIP.
Stop ends the game; another Stop during analysis cancels the helper and preserves
the available data.

The finished attachment limit is **448 MiB (469,762,048 bytes)**, including the
ZIP directory, for both live and final reports. It is a project budget with
headroom below 512 million bytes, not a promise about
every chat client's current attachment or processing limits. Actual reports can
be much smaller. Payload space is 440 MiB; the manifest has a separate bounded
allowance. Binary data is streamed through a 128 KiB buffer during packaging.

This work retains and exports evidence. It does not itself establish an FPS
increase, a repaired cutscene transition or faithful whole-game replay. Current
test/build results are in [../VALIDATION.md](../VALIDATION.md).

## One GUI EXE, existing installation

The normal user path is a matching GUI `leila.exe` from the fork's
[Releases page](https://github.com/machi47/Leila-personal-fork/releases): close
the prior launcher/game, open the new EXE under the same Windows account, keep
the existing game and installation folders, and press Play. The runtime and
analysis helper are bundled and installed automatically. No terminal, Codex,
compiler, separate helper download or game unpack/rebuild is required. This
describes the implemented release workflow; it does not assert that a new
matching native build or release is already ready.

Configuration remains at `%APPDATA%\Leila\config.json`; the default installation
is `%LOCALAPPDATA%\Leila`, with a saved custom location reused. Keep the existing
cache. A translator identity change automatically invokes compatible shader
preparation. The capture/report additions after the 63-patch checkpoint do not
change that translator identity and do not themselves force another preload.
See [automatic diagnostics](AUTOMATIC-DIAGNOSTICS.md) for the normal-use steps and
the separate developer-only build instructions.

## Live reports and final reports

A single background packaging worker preserves gameplay, process ownership and
the active session state. Missed intervals coalesce instead of queuing jobs.
Live ZIP manifests identify `live_snapshot`, a still-running session, partial
stream excerpts and the absence of a cross-file atomic checkpoint. Completed
shader files are eligible immediately. Raw replay groups additionally require
the recorder's published completion marker and matching coverage sizes; a
changing binary member removes the entire group. Unfinished trailing log lines
are omitted where present.

The report interval packages available evidence; it does not take a new GPU
snapshot or run replay analysis every 15 minutes. The initial workload recorder
described below still has its separate 15-second trigger. After exit, the live
worker is cancelled/drained before helper analysis and final publication.

The newest two live ZIPs per session are retained, with at most 16 valid live
reports across sessions, alongside eight completed final sessions. A failed
publication leaves the previous report available and collection active. The
final ZIP uses its own filename and preserves the normal exit/recovery flow.

## Shader evidence is separate from ordinary compilation

Leila already compiles shaders and maintains its normal shader/pipeline caches.
The new exporter observes the result of that existing path, including cache
hits and already-shared compilation results. It retains the actual original
console container and the actual selected host DXIL bytes; it does not require
a cold cache or label the ordinary cache as a new capability.

| Included material | What it supports |
| --- | --- |
| Original `.cdxil` bytes, returned `.dxil` bytes and linked original shader inputs | Inspect and reproduce the translation of the captured shader inputs, including paired inputs where the translator uses them. |
| Full source, host, variant and modification identities | Relate code to the exact translation configuration and selected replacement. Short display hashes are not identities. |
| Stage, mask/link details and translated binding metadata | Inspect which shader form and binding contract the runtime selected. |
| Source analysis and per-operation counts | Inspect console-stage metadata, declared wave/register information and decoded operation composition. These are not driver ISA, measured occupancy or register spills. |
| Publication, admission, queue, I/O and analysis status | Distinguish complete code from metadata-only failures and dropped observations. Translation-call CPU duration includes cache/wait work; it is not shader GPU duration. |

The shader exporter has its own component allowance, separate from the 448 MiB
ZIP limit: at most 1,024 distinct identities, 128 MiB of binary payload,
16 MiB per individual binary and 4,096 binary files. Its producer queue holds
at most 32 records / 64 MiB. Admission is nonblocking and binary copies occur
only after admission. The writer analyzes and publishes off-thread, checkpoints
the index, and drains admitted work for up to two seconds on ordinary runtime
and title exits. A forced kill may preserve only the last completed checkpoint.
Selection is the first admitted distinct identities, not a claim that the export
contains every shader or only the hottest shaders. Oversized binaries are omitted
whole; they are never truncated into a misleading shader file.

## Captured workload and exact operands

The launcher enables Leila's existing recorder in the normal runtime. One initial
capture arms **15 seconds after recorder/device startup**, then waits for complete
subsequent command recordings. This can capture a menu or loading workload; it is
not yet adaptive selection of the preceding slowest gameplay frame. The report
states this selection rule and its actual host-frame/time boundaries.

| File | Retained information |
| --- | --- |
| `frame.bin` | Binary descriptions of command lists, resources, heaps, pipelines, root signatures, descriptors, submissions, deltas and presentation records. |
| `shaders.bin` | Host shader bytes referenced by the recorded pipelines. Original console containers are retained separately by the shader exporter. |
| `contents.bin`, `deltas.bin`, `present.bin` | Selected initial resource contents, captured CPU-written deltas and recorded presentation pixels. |
| `resources.json` | Decoded resource/heap/pipeline/root/descriptor/submission descriptions, payload offsets and per-resource omissions. Descriptor access is not inferred to be proven merely from binding. |
| `commands.jsonl` | Readable command operands plus exact binary `wireHex`, preserving floating-point and NaN bits that JSON numbers cannot represent. |
| `coverage.json` | Missing/unsupported work, unknown addresses, reference and payload failures, structured-export coverage and structural replay eligibility. |
| `metadata.json` | Capture budgets, actual start/end times and frames, snapshot reservations and timing-perturbation scope. |
| `analysis.json` | Results or explicit failed/ineligible status from the local replay helper. Completion, output comparison and repeatability remain separate facts. |
| `collection.json` | Launcher selection policy, helper identity, actual job states, cancellation/timeout results and available shader-index status. |

Raw capture admission defaults to **224 MiB**, including a reserved 16 MiB binary
frame description allowance. CPU snapshot ownership is limited to 128 MiB;
initial readback staging is at most two 64 MiB buffers. Expected presentation
bytes are reserved before bulk snapshot admission. Complete small resources are
considered first, and excluded resources are recorded with reasons. These limits
do not cap all inherited recorder bookkeeping or the game's overall RAM usage.

`resources.json` and `commands.jsonl` are each limited to 12 MiB; coverage is
limited to 2 MiB. The archive reserves up to 64 MiB for structured evidence,
16 MiB per structured file, and retains the existing 14 MiB budget for normal
logs and summaries. The five raw binary files are packaged as a group when all
five are available and fit; a failed member rolls back the group. Optional PNGs
come after raw workload admission. Included bytes have SHA-256 values. Missing,
failed, rejected, incomplete and budget-omitted material is explicit.

The recorder can block and change scheduling while copying GPU resources.
`live_fps_comparison_valid` and `live_fps_acceptance_eligible` are consequently
false for this evidence session. The separately reported replay measurements
have their own coverage; neither capture speed nor replay throughput is a
whole-game FPS result.

## Automatic local analysis

The packaged `leila-analysis.exe` is built from the same patched source with the
diagnostics feature. The normal `leila.exe` keeps its ordinary feature set. The
launcher compares the installed and bundled manifest helper identifiers, so
helper-only updates trigger unpacking. The evidence report separately hashes
the actual helper executable bytes; readiness is not a binary-integrity check.

After the game and output readers finish, the launcher first exports structured
evidence without creating a GPU device. It then requests unchanged host-GPU
replay with complete-capture requirements, command-list merging disabled,
detailed timing and three loops. The helper refuses required missing work;
partial capture still supplies useful exact code/operand/resource evidence.
Unsupported cross-queue, resource, address or command behavior must remain
explicit rather than being silently promoted to an equivalent baseline.

The export helper has a 30-second process allowance; replay has 90 seconds.
These are supervised helper-process limits, separate from live GPU capture.
The live recorder uses finite capture fence waits and retains pending GPU owners
until actual fence completion or device loss. A capture timeout does not remove
the live game's device or pretend that queued GPU work completed.

If normal analysis cannot finish, the report includes the actual error/state.
Launcher-start recovery packages saved evidence after recorded owners have
exited; it does not silently claim to have rerun analysis. An analysis report
already saved before the interruption is retained with its recorded status.
A final session ZIP is not declared ready while owned writers or a still-live
helper remain. Live ZIPs deliberately coexist with gameplay/output writers;
their independent ZIP writer must finish before that file is published.

## What the attachment enables next

The attachment supplies actual selected shader inputs/outputs and workload
operands to inspect translation expansion, repeated operations, resource
recreation, synchronization and missing-state failures. Eligible captures can
support local isolated replay and image comparisons. This is substantially more
than an FPS overlay or a list of hashes.

It is not a dump of every game asset, a reconstructed CPU execution history,
complete multi-queue dependency proof, or automatic Radeon ISA/counter collection.
The report exposes these boundaries and its omissions so the next source change
can address a concrete missing capture path. It does not imply that ordinary
shader compilation was newly discovered or that the whole game's source has
been recovered.

The [CNF/Larp comparison](CNF-LARP-COMPARISON.md) identifies prior-art questions
and existing Leila overlap. Its proposed architectural experiments still need
their own implementation and equivalent-work validation; they are not imported
optimizations or measured gains in this collector.

## Source map and validation

- Launcher policy and helper lifecycle: `launcher/src-tauri/src/evidence.rs`,
  `launch.rs`, `engine.rs` and `runtime_control.rs`.
- Streamed ZIP and interrupted-session recovery:
  `launcher/src-tauri/src/diagnostics.rs` and its portable tests.
- Resolved runtime: `crates/leila-gpu/src/shader_evidence.rs`,
  `shader_cache.rs`, and `src/replay/{record,snap,wire,evidence,budget,play,gpu}.rs`.
- Bundling/capability gate: `scripts/build.ps1` and
  `.github/workflows/windows-candidate.yml`.
- Ordered runtime patches and exact tree: `../performance-provenance.json`.

Portable tests exercise byte-exact shader retention, concurrent admission/drain,
binary/JSON bounds, corruption/coverage checks, whole-group ZIP admission,
source changes during packaging, symlink exclusions and recovered reports. Live
report tests cover the 15-minute schedule, active ownership, concurrent writes,
completion gating, failed publication, retention and a separate final exit ZIP.
Native Windows compilation/packaging and actual Radeon game capture are separate
validation gates; see the current release record before treating an EXE as ready.
