# First personal-build cutscene-skip crash: findings and capture correction

## Result

The supplied first-run report confirms a GPU hang followed by device removal.
It does not identify the offending GPU command. Shader preparation completed
successfully, and repeating or deleting that cache is not a supported remedy.

A separate, demonstrated launcher defect prevented the requested detailed
recorders from starting. This change repairs that contract and enables DRED
command breadcrumbs without changing the engine source or translator feature
set. It is not a verified fix for the GPU hang.

## Exact observed build

- Source: `6e87875f4695522371f07fb1288ed39900d00cf8`.
- GUI SHA-256: `d5c52b31b1bac12ff3f41530b3e301b8456d0ad036a69f23f9e83d7ace4657ed`.
- Runtime SHA-256: `8ce7639b043fd5e29a51f73e2680ac5ef3cfbf854d9a5cd762db1fa40aa0631b`.
- Translator: `cc1da8e75a703e91d72db55b51a71f00176a2f63ae7023bc4fa4aae6487c45d3`.
- All 84 source patches were SHA-256 checked and replayed for this investigation.
- The private report and its captured contents are not included in this repository.

## What the existing report establishes

Times below are relative to the game launch, not to the start of shader preparation.

| Observation | Evidence in the supplied report | Interpretation |
|---|---|---|
| Preparation completed on attempt 1 in 973.185 seconds | `events.jsonl`, `preload-stdout-000.log` | This is not a preload failure. 3,709 requested host pipelines were made and 4,324 were inserted into the pipeline library. |
| AMD's pipeline compiler faulted about 34.9 seconds after launch | `stderr-002.log`, timestamp `2026-12-07T17:02:54.079785Z` | The guard caught an exception at `amdxc64.dll+0xd9f1ac`, omitted the affected pipeline and serialized subsequent compilation. |
| The rejected compiler pipeline is identified | Same compiler-fault record | Key `172d48ae3eaae23deecd83077868ead6`, shaders `4afb138ba2e54313+cad3ecfdcdcf2a7d`. This is an investigation lead, not proof that this pipeline caused the later hang. |
| Native upscaling was active | `stderr-002.log` provider observations | 2560 x 1440 to 3840 x 2160; observed SR provider 4.1.2. The launcher Native/DLSS-off label does not fully describe this title path. |
| Frame generation was active earlier | `stderr-002.log`, `stderr-003.log` | Actual FG provider 3.1.6, asynchronous workloads off; the last reported counters show 167 generated dispatches and zero reported generation failures. API success does not prove GPU correctness. |
| Frame generation fell back to ordinary presentation | `stderr-003.log`, timestamp `17:03:07.421556Z` onward | Missing or repeated input; later observations show no retained input slots. A direct provider teardown failure is not established. |
| GPU progress stopped before fence 62302 | `stderr-003.log`, timestamp `17:03:12.664823Z` | Detailed removal reason `0x887A0006` / `DEVICE_HUNG`. Submissions started 62305, finished 62301. The submission thread reported 2705.5 ms preparing one list. |
| DRED did not localize the offending command | Final line of `stderr-003.log` | No page fault recorded; command breadcrumbs were disabled. Absence of a recorded page fault is not proof that every GPU access was valid. |
| The process exited after 58.651 seconds | `events.jsonl`, `metadata.json` | Outward exit `0x887A0005` / `DEVICE_REMOVED`. |

The user reports the skip immediately preceded the crash. This report does not
timestamp the input event itself. Its two older entries in `crashes.log` are
historical crashes, not two additional crashes of this build.

The terminal history includes many new mesh and compute pipeline bindings near
host frames 21778–21779. A last-bound pipeline is not necessarily the GPU work
that stopped progress. The report also does not demonstrate system RAM
exhaustion: its final compiler-memory sample reports available system memory
and no compilation pressure.

## Why the detailed recorders were absent

The launcher supplied `LEILA_DIAGNOSTICS`, `LEILA_BENCH_CSV`,
`LEILA_EVIDENCE_DIR`, and the `LEILA_RECORD*` controls only through the child
process environment. In the exact prepared engine, `apps/leila/src/play.rs`
intentionally removes ambient `LEILA_*` switches outside its fixed `KEPT` list,
then reapplies the current settings and explicit `--set` arguments. None of the
new recorder controls was kept or supplied as an explicit argument.

Consequently, requested capture metadata was true while the corresponding
engine controls had been erased. The manifest reports no frame summary, frame
CSV or phase-state file; shader index is absent and GPU collection reports
`no_completed_frame_manifest`. These files were unavailable, not omitted for
exceeding the ZIP budget.

The normal release runtime already includes these collectors. Enabling the
separate `diagnostics` compiler feature is unnecessary for this repair and would
change the shader translation fingerprint.

## Corrected behavior

1. A small pure launcher helper validates an exact allowlist of session capture
   controls and supplies them as explicit `--set` arguments as well as process
   environment values. No arbitrary inherited environment is forwarded.
2. Assignment values remain single command arguments. Spaces, equals signs and
   apostrophes in paths are preserved. Duplicate managed settings are replaced
   consistently; unrelated rendering settings retain their order and bytes.
3. The launcher requests `LEILA_D3D12_DRED=crumbs`. The existing release engine
   supports that mode and enables automatic command breadcrumbs before device
   creation. Rich per-shader debug markers are not promised by this mode.
4. Request metadata explicitly remains unconfirmed. A recognized engine frame
   checkpoint confirms recorder startup in `frame_coverage`; it does not imply
   that a complete frame trace or independently replayable workload exists.
5. The archive can retain each full one-MiB log-ring segment under the existing
   14-MiB shared text budget. Previously it discarded the middle of each segment
   above 512 KiB. The supplied archive was only 481,506 bytes, yet approximately
   1.63 MiB of its gameplay stderr had been dropped by that per-file limit.

The overall 448-MiB archive cap, bounded log rotation, existing settings, game
folders, saved data, and shader cache policy remain in effect. No engine patch,
translator feature or performance option is changed by this correction.

## Regression and validation scope

- Five portable Rust tests exercise managed argument transport and refusal.
- The startup regression compiles the actual launcher helper with source-derived
  engine filtering, override and environment-replacement blocks. An isolated,
  single-threaded child proves the original environment-only request is erased
  and the corrected request survives both fresh and restarted settings paths.
  This is not full CLI, GPU initialization or gameplay validation.
- Archive regressions verify that middle-of-segment crash evidence survives and
  that requested capture cannot masquerade as confirmed engine startup.
- Both transport checks are required by the existing GUI packaging scripts;
  existing Windows native CPU/DXIL, recorder, archive and packaging gates remain.
- The same cutscene skip on the target Radeon remains the required next capture.
  Keep its rendering choices constant so that the repaired evidence can narrow
  the cause. Do not claim a crash repair or FPS improvement from this change.

## Parallel-work integration

This launcher correction starts after campaign setup commit `74ab0c91` and does
not modify the immutable round-5 base, worker delivery directories, the engine
patch recipe, or the prepared engine tree. The round-5 integrator must preserve
these launcher/build-script changes when incorporating its separate engine work.
