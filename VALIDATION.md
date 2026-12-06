# Phase-two integration checkpoint — 6 December 2026

The candidate now contains **42 ordered patch files** (20 baseline and 22
candidate files). The prepared engine tree is `0fae561ac392048cb8228821be0041f81665d77d`.
See [implementation status](engineering/IMPLEMENTATION-ROUND-2.md) and
[32 additional opportunities](engineering/NEXT-OPTIMIZATIONS.md). This checkpoint
includes complete-key shader/PSO sharing, exact-build modification contracts,
phase snapshots, incremental CPU texture source/upload paths, local mapping
validity, readback-copy joining, exact BVH address lowering, producer-fence query
retirement, bounded sampled pipelines, and FSR ownership/transition fixes.

The integrated Linux CPU library run passed 39 core, 105 format, 22 loader,
21 pipeline and 357 shader tests. Seven existing format and six existing shader
tests remain ignored; the unchanged exhaustive legacy float oracle is filtered.
The complete Windows engine plus test code, the Tauri launcher and the frontend
production build passed compilation checks. Automatic capture tests now run all
22 cases including the repaired schema contract; the archive/recovery suite has
19 passing cases. The updated capture kit passed 791 synthetic checks.

Windows Actions is building a release launcher and running native CPU gates.
A type-check is not a successful release link. No actual title/Radeon execution,
cutscene-crash reproduction, target capture overhead, equivalent-image benchmark,
60-rendered FPS result or 120-displayed FPS result is established here. Older
results below remain historical evidence for their exact source versions.

# Validation and execution boundaries

Updated December 6, 2026. This report describes the integrated candidate in
`performance-provenance.json`. The target remains Series X, 4K output, FSR Quality
and Software RT on a Ryzen 7 7800X3D / RX 7900 XT 20 GB / 64 GB Windows PC.

| Check | Result | What it establishes |
|---|---|---|
| Full Windows engine target check | **Passed**, Rust 1.98.1, clang 19.1.7, Windows SDK 10.0.22621 | All engine crates type-check for `x86_64-pc-windows-msvc`, including changed GPU/FSR/fence paths and normal blake3/mimalloc dependencies. No link or Windows execution. |
| Full Windows launcher target check | **Passed**, including Tauri and build scripts | Launcher changes and Windows process APIs type-check. No executable linking or GUI execution. |
| Windows shader tests target check | **Passed**, with normal native dependencies | Windows-specific validation/GPU test code type-checks. Tests were not executed on a GPU. |
| Formats library | **99 passed, 0 failed, 7 pre-existing ignored** | Layout/copy correctness and differential dirty-mip selection across layouts, arrays, packed tails, malformed metadata and repeated writes. |
| Shader library | **350 passed, 0 failed, 6 pre-existing ignored, 1 filtered** | Real decoded instruction tests, independent BFE/packed-integer references, boundary/random cases and exhaustive 16-bit inputs for changed operations. The unchanged filtered `legacy_mul_forms_are_exact` performs multiple complete u32 sweeps; an earlier unfiltered run was interrupted there. |
| FSR lifecycle helpers | **7 passed** | Ordered disable/drain/destroy, owner retention after each failure, retry and temporal reset transitions. |
| Fence protocol helpers | **6 passed** | Completion checks, removed-device sentinel, registration errors, invalid/stale wakes and operation ordering. |
| Exact-source watched-span helper | **2 passed** | Page clipping/merging, ordering and overflow fallback. |
| Launcher control helpers | **9 passed**, plus Windows helper target check | Preload receipts/retries, cancellation, process ownership after query/stop failure and exact-path filtering. |
| Capture kit | **162 checks passed** under PowerShell 7.7 | Real argument builder across FPS/FG modes, Software/Off RT, explicit dirty-mip off/on, precedence, quoting, parsing, reports, loss handling and asynchronous process logging. |
| Stall/crash collector | **16 fixtures passed** under PowerShell 7.7 | Bounded logs, title crashes.log selection, exited runtime identity, PE parsing and snapshot logic. Windows CIM/live collection remains untested. |
| Patch reproduction | **Matched 486 files**, see `evidence/2026-12-06/automatic-diagnostics/patch-reproduction.json` | Fresh `git am` of all 26 hash-checked patches reproduces engine tree `5d038588c0834ac256af61465b1cc22d6293835f`. |

## Automatic capture validation

The full launcher now starts capture with normal Play and packages one local ZIP
capped at 16 MiB after exit/crash/Stop. The new engine patch is
`0026-bounded-automatic-diagnostics.patch`; launcher and UI changes are in the
normal launcher sources. These checks validate capture behavior on portable
fixtures and Windows compilation; they do not establish native gameplay behavior
or capture overhead on the 7800X3D / 7900 XT.

| Capture gate | Result | Evidence/scope |
|---|---|---|
| Production engine recorder through exact-source portable fixture | **17 passed; 1 unchanged documentation assertion filtered** | Queue/delta/CSV behavior, fixed bounds, rotation, first/worst samples, histogram boundaries, loss, continuous-producer fairness, idle checkpoints and snapshot failures. |
| Independent recorder JSON/CSV parsing | **Passed, 512 synthetic rows** | Exact copyback total 536,870,912 bytes; absent pipeline-wait samples remain null; p95 bounds 16.5–16.75 ms; five deliberately injected 500 ms intervals. This is synthetic data, not a game run. |
| Production archive/session module | **19 passed** | Finished ZIP cap including central directory, incompressible input, metadata/heartbeat bounds, real recorder fixture integration, safe sources, redaction, JSON escaping and exact u128 preservation, recovery uncertainty/PID reuse, concurrent checkpoints, retention and coverage semantics. |
| Production launcher log module | **9 passed** | Rotation order/caps, UTF-8/raw streams, complete JSON records, failed writes/rotation, latest preload attempt reset and final error metadata. |
| Updated Windows engine | **Passed** | Complete `cargo check` with normal dependencies; no release link or Windows execution. |
| Updated Windows launcher | **Passed** | Complete Tauri and Windows API type-check including pipes, process sampling, safe file paths and recovery. No GUI/native execution. |
| Updated launcher frontend | **Passed** | TypeScript and Vite production build. No Windows visual/runtime test. |
| Full-launcher build scripts | **Syntax passed** | PowerShell parser check; Windows build execution remains open. |

The filtered engine test (`the_header_is_the_documented_column_list`) predates
this change and expects a `//!` documentation table absent from the published
source. The CSV schema is unchanged. The standalone fixture documents this
precise exclusion rather than treating a non-Windows build of the Windows GPU
crate as an execution pass.

All current capture evidence and raw test logs are under
`evidence/2026-12-06/automatic-diagnostics/`. The ZIP cap failure test deliberately
exercises a ZIP-writer footer error and can print its expected drop diagnostic
while passing. `archive_completeness` is separate from `frame_coverage`: a
periodic checkpoint is not relabelled a complete terminal trace. First/worst
samples, overwritten rows, lost/pending rows, failed queries and truncation are
explicit. Ordinary process exit may still leave a periodic engine snapshot;
launcher termination evidence is separate.

Native acceptance still needs normal exit, the reported cutscene crash, Stop
during a hang, launcher kill/restart with surviving processes, a long rotation
run, and target-machine overhead measurement. The launcher minimizes to keep
Stop reachable, and pending orphaned sessions expose Stop engine and finish
report. Automatic recovery never kills a process or assumes an uncertain
identity has exited. The archive contains diagnostics and no game assets/saves,
and the application needs no GitHub token or upload access.

## Measured CPU example, not game FPS

The final dirty-mip benchmark includes the same **11,272,192-byte source copy**
in both paths, followed by full or selected CPU detiling. It uses a 2048 × 1024
RGBA8 texture with ten mip levels, seven alternating-order samples and sixteen
refreshes per sample on a shared Linux AMD EPYC 9V74 host.

| Write pattern | Full copy + detile median | Selected detile median | Result |
|---|---:|---:|---|
| Packed tail page, five affected mips | 2.139248 ms | 0.580288 ms | 3.69× for this affected CPU workload |
| First mip only | 2.046083 ms | 1.468330 ms | 1.39× for this workload |
| All mips dirty | 2.126102 ms | 2.219039 ms | About 4.4% slower in this shared-host sample |

Checksums matched. Source copying and GPU uploads remain whole-resource. These
measurements exclude Windows tracking, GPU upload and gameplay. They supersede
the earlier sample in this work session and establish no 7900 XT FPS gain.
Raw samples and source hashes are in `evidence/2026-12-06/dirty-mip-refresh/`.

Synthetic native-BFE kernels reduced IR instruction counts from 41→38, 48→38,
38→34 and 44→34. Packed signed-i16 MAD reduced 55→46; add/sub reduced 47→41.
An intrinsic declaration can increase DXIL bytes, and the driver may already
recognize the expanded form. Radeon execution and timings determine the benefit.

## Source controls and comparable captures

`LEILA_TEXTURE_DIRTY_MIPS=1` is an explicit experimental opt-in; default is off.
The capture GUI exposes it, and its script accepts `-TextureDirtyMips`. Inherited
engine variables are isolated, so use the kit's explicit selection. It records
the requested flag in `manifest.json`.

The new integer paths retain independent A/B fallbacks:
`LEILA_NATIVE_BITFIELD_EXTRACT=0` and `LEILA_PACKED_INTEGER_WRAP=0`.
Their switch state participates in the shader cache identity.

The capture kit now defaults explicitly to Software RT. Earlier kit versions
set the three RT switches to zero, selecting RT Off. Their timings cannot be
counted as equivalent Software-RT optimization results. RT Off remains an
explicit diagnostic with different lighting work.

## Native execution still required

No target Radeon GPU, title files or Windows runtime were available here.
Release linking, native DXIL validation, hardware/WARP shader execution, live
Tauri/Windows Forms/CIM operation, game image parity, the reported cutscene-skip
crash and displayed-frame cadence remain unverified. The changes are prepared
source with the compilation and portable gates above, not a verified
60-real/120-displayed result or confirmed crash cure.

Current evidence is in `evidence/2026-12-06/`. Older evidence remains historical;
`evidence/windows-cross-check/` describes a previous SDK timeout superseded by
the successful full-engine check in the current folder. `ASYNC-FG-DESIGN.md`
remains a design; asynchronous FG is not implemented by these lifecycle fixes.
