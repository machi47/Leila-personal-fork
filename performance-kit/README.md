# Leila performance kit: RX 7900 XT / 7800X3D / 4K

This kit requests a Series X profile with **3840 × 2160 output, PC FidelityFX Quality and Software RT**, preserving the screenshot's RT mode. The default first run is an **uncapped diagnostic with frame generation off**, so a 60 FPS limiter does not hide available headroom. Optional uncapped FG and capped 60/120 target modes remain available. Quality is expected to render at 2560 × 1440, but the runtime's actual render/output dimensions and provider must be checked in the logs. A configuration request is not a performance result.

It records the existing engine's per-frame CSV, runtime logs, engine and SDK hashes, GPU driver/CPU/OS information, save/settings inventories, exact arguments, and a user-marked gameplay interval. It then writes a readable HTML report and machine-readable JSON. **It does not claim the game reaches 60 rendered or 120 displayed FPS.** The execution environment used to prepare this kit has no copy of the game or the user's GPU.

## Start on Windows

To build the supplied baseline and candidate separately, open PowerShell in the repository root and run:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-performance.ps1 -Variant Both
```

The build script writes `performance-build\<UTCtimestamp-GUID>\baseline\engine\leila.exe` and the corresponding `candidate\engine\leila.exe`, retaining separate source trees, build logs and manifests. Select the relevant runtime with **Browse** in this kit. It builds the engine; it does not require a launcher rebuild. Default SDK setup fetches the same hash-verified AMD 2.4.0 DLLs as upstream. Add `-SkipSdk` if you will select an existing installed AMD SDK folder in the capture UI. The script pins the Rust toolchain and patch list through `performance-provenance.json`; follow its missing-prerequisite errors if Visual Studio/SDK/Rust components need installation.

1. Finish installing Leila normally, or build the patched CLI runtime. The required runtime is usually `%LOCALAPPDATA%\Leila\engine\leila.exe`. The downloaded Tauri launcher EXE is a different program. This kit checks the PE subsystem and CLI help before launching.
2. Double-click **`Run-Leila-Performance.cmd`**. Windows PowerShell 5.1 and the standard .NET/Windows Forms APIs are sufficient. The command uses a process-local execution-policy option; it does not change the machine's policy.
3. Verify the runtime, game folder, source **data** folder containing saves/settings, and AMD SDK folder. The game folder must contain `game_scarlett_master.exe`; the SDK folder normally is `engine\amd`. The kit does not download game files or SDK binaries.
4. Leave **Uncapped diagnostic - FG off** and **Software (primary comparison)** RT selected for the first measurement. Their command-line values are `-Mode DiagnosticUncapped -RayTracing Software`. Give the scene a useful label and record save, route, weather and time of day in the notes. The four timing/FG modes are listed below.
5. Load the save and warm the intended route. The first run of a new engine/driver cache can compile extensively. Wait for stable gameplay, then press **Ctrl+Alt+F8 while in game** to mark the start. Capture stops after 120 seconds by default. The same hotkey stops it early. The helper's start button uses a five-second return-to-game countdown; avoid including the alt-tab/menu interval.
6. Open the report/results folder from the helper. Exit the game normally to finish the logs and final settings/save inventory. Closing the helper while the game runs minimizes it; logging continues.

The default output folder is `%LOCALAPPDATA%\Leila-Performance\runs`. Every launch creates a unique directory. You can rerun analysis with:

```powershell
powershell.exe -NoProfile -File .\Analyze-LeilaRun.ps1 -RunDirectory "C:\Users\you\AppData\Local\Leila-Performance\runs\your-run"
```

| Mode argument | GUI label | Engine FPS setting | Frame generation |
| --- | --- | --- | --- |
| `DiagnosticUncapped` (default) | Uncapped diagnostic - FG off (first run) | `--fps 1000` | Off |
| `DiagnosticUncappedFG` | Uncapped diagnostic - 2x FG | `--fps 1000` | 2× requested |
| `Baseline60` | 60 FPS cap - FG off | `--fps 60` | Off |
| `Target120` | 60 FPS cap - 2x FG (120 target) | `--fps 60` | 2× requested |

`--fps 1000` is the existing engine/launcher convention for unlocked performance; it is still a finite setting, not an infinite limit. VSync, driver limits, display refresh and other engine/title pacing may still constrain the observed result. The manifest records the exact numeric setting and diagnostic/capped mode. All four modes retain the same Series X, 4K, PC FSR Quality and save/settings-isolation choices. Selecting an uncapped mode does not switch the upscaler to FSR Performance.

Ray tracing is a separate, explicit choice in all four modes:

| RayTracing argument | Effective engine switches | Comparison meaning |
| --- | --- | --- |
| `Software` (default) | `LEILA_BVH_BUILDER=1`, `LEILA_HW_RT=0`, `LEILA_RT_HARDWARE=0`, `LEILA_BVH_MISS=1` | Requests the engine's Software RT path; primary baseline/candidate comparison |
| `Off` | `LEILA_BVH_BUILDER=0`, `LEILA_HW_RT=0`, `LEILA_RT_HARDWARE=0`, `LEILA_BVH_MISS=1` | Explicit RT-off diagnostic; changes the lighting workload and cannot count as an equivalent-quality Software RT speedup |

The builder also supplies the matching `LEILA_MENU_RT` identity. The manifest records the selection and exact RT switches, and the run-directory name contains `RT-Software` or `RT-Off`. The explicit choice overrides stale RT values in a supplied switch dictionary without mutating that dictionary. Hardware RT is not offered as a fidelity-equivalent mode: the inspected implementation still has unsupported geometry/fallback paths requiring separate validation.

**Source precedence checked:** `apps/leila/src/play.rs` applies saved menu RT first, then command-line `--set` overrides, and finally derives the RT menu identity from `LEILA_HW_RT` and `LEILA_BVH_BUILDER`. Its `prefer_hardware_rt` skips automatic hardware promotion when either `LEILA_HW_RT` is present or `LEILA_RT_HARDWARE=0`. In `crates/leila-shader/src/emit/intersect.rs`, `bvh_miss()` enables the miss shortcut when `LEILA_BVH_MISS=1` and the software builder is not enabled. Therefore disabling all three RT/hardware/builder switches selects the engine's RT-off path; it does **not** preserve Software RT. Earlier kit runs with all three set to zero must be labeled RT Off, regardless of their old generic graphics description. Their raw timing data remains usable for that profile only.

For a fully specified launch without the setup/capture GUI:

```powershell
powershell.exe -NoProfile -STA -File .\Start-Leila-Performance.ps1 -NoGui -EnginePath "D:\Leila\engine\leila.exe" -GameDirectory "D:\Games\GTA6" -InstallDirectory "D:\Leila" -SourceDataDirectory "D:\Leila\data" -SdkDirectory "D:\Leila\engine\amd" -Mode DiagnosticUncapped -RayTracing Software -RunLabel "street-A1" -SceneNotes "Same save and route; warm traversal; no setting changes" -StartAfterSeconds 180 -CaptureSeconds 120
```

The timed non-GUI mode cannot know whether the game has finished loading. Its capture starts after the specified delay; verify the recorded scene before using the result. Keep the helper running until the game exits so its asynchronous log readers can finish.

### Opt into candidate texture, readback and asynchronous FG paths

All three experimental controls are **off by default**, independent of capture mode. The setup GUI has one checkbox for each; the command-line switches below make the same requests. The capture helper clears inherited `LEILA_*` environment values, so setting one in the parent shell does not enable a candidate path.

| Capture switch | Engine request | Scope |
| --- | --- | --- |
| `-TextureDirtyMips` | `LEILA_TEXTURE_DIRTY_MIPS=1`, `LEILA_TEXTURE_DIRTY_PARTS=1`, `LEILA_TEXTURE_SOURCE_SPANS=1`, `LEILA_TEXTURE_LOCAL_MAPPING=1`, `LEILA_TEXTURE_SELECTIVE_UPLOADS=1`, `LEILA_TEXTURE_ROW_BANDS=1`, `LEILA_RANGE_LOCK=1`, `LEILA_PRELUDE_UPLOADS=1` | Matches the launcher's full dirty texture bundle: atomic dirty-part projection, cached source geometry, selected mip/row CPU conversion and source copies, local mapping reuse, and eligible immutable row-band GPU uploads. Initialization and uncertain ownership/layouts retain full updates. |
| `-ReadbackJoin` | `LEILA_READBACK_JOIN=1` | Joins compatible adjacent readback copy commands while preserving copied bytes, ownership and required waits. It does not enable the texture bundle. |
| `-FsrAsync` | `LEILA_FSR_ASYNC=1` | Requests asynchronous FidelityFX generation with owned, bounded inputs. Use `DiagnosticUncappedFG` or `Target120` to exercise FG; unsupported or ineligible inputs can fall back to ordinary presents. This switch never enables FG on its own. |

When omitted, all six texture feature flags, `LEILA_READBACK_JOIN` and `LEILA_FSR_ASYNC` are explicitly set to `0`. `LEILA_RANGE_LOCK` and `LEILA_PRELUDE_UPLOADS` are forced on only for the enabled texture bundle; the standard disabled-bundle capture leaves their existing engine defaults alone. Each controlled flag has one authoritative value, overriding stale values in a caller-supplied switch dictionary without mutating that dictionary.

For example, add **`-TextureDirtyMips`** to a capture of the patched runtime:

```powershell
powershell.exe -NoProfile -STA -File .\Start-Leila-Performance.ps1 -NoGui -EnginePath "D:\Leila-candidate\engine\leila.exe" -GameDirectory "D:\Games\GTA6" -InstallDirectory "D:\Leila" -SourceDataDirectory "D:\Leila\data" -SdkDirectory "D:\Leila\engine\amd" -Mode DiagnosticUncapped -RayTracing Software -TextureDirtyMips -RunLabel "dirty-mips-on-B1" -StartAfterSeconds 180 -CaptureSeconds 120
```

For a feature-only A/B comparison, use the same patched executable and source save: omit the chosen switch for A, add it for B. Keep mode, RT, route, quality and capture conditions equal. To evaluate readback joining, substitute `-ReadbackJoin` for `-TextureDirtyMips`. To evaluate async FG, compare `-Mode DiagnosticUncappedFG` with and without `-FsrAsync`; leave the texture/readback choices unchanged. The switches may be combined after their individual effects and image parity are understood. All three preserve the requested Software RT, Series X, 4K and PC FSR Quality profile.

The visible launch message, `manifest.json` and HTML report record each independent request. `requestedProfile.optimizationFlags` contains `textureDirtyMips`, `readbackJoin` and `fsrAsync`; `optimizationSwitches` records the exact supplied values, and `fsrAsyncApplicability` explains whether the selected mode has FG enabled. Older manifests without these fields display **unknown**, rather than being assigned an invented off state. A recorded `true` is not proof that a resource qualified, that the provider accepted async work or that a path remained active throughout the capture.

The updated texture bundle follows eligible changes through source copying, CPU conversion, immutable snapshot storage and GPU upload, down to row bands within large mips. Whole macro-tile rows conservatively cover tiled writes; compatible complete BC block rows can use partial uploads, while partial BC edges, depth/stencil and volume copies retain whole subresources. Resources that cannot establish the required dirty history, mapping, format or lifetime conditions keep the complete-resource path; partial GPU detiling is still separate work. Check the runtime's source-span/selective-upload counters and image-parity gates before attributing a speedup. The analyzer extracts matching texture, readback and FidelityFX transition/failure log lines as observations, capped at the first 100 matches per log; retain the full logs for later failures and exact activity. Neither these requests nor a host-frame CSV establish displayed frame generation or a measured FPS gain.

## Files and isolation

| File or directory | Purpose |
| --- | --- |
| `manifest.json` | Requested profile, exact arguments/environment, machine/build/SDK identity, capture markers, save/config identity and runtime exit status |
| `engine-frames.csv` | Original continuous engine data, including startup, warm-up, capture and post-capture frames |
| `engine-frames.snapshot.csv` | Byte snapshot used for the report; may contain a partial trailing row, which the analyzer detects and ignores |
| `runtime.stdout.log`, `runtime.stderr.log`, `home\logs` | Launch/runtime logs, including effective switches, upscaler dimensions/provider and FG transitions when the engine emits them |
| `analysis.json`, `report.html` | Selected gameplay interval, timing distributions, completeness checks, counters and limitations |
| `save-seed.json`, `prepared-data.json` | SHA-256 inventory before/after the copied settings are prepared |
| `original-config` | Archived launcher config/menu for reference; these files are not the active capture configuration |
| `data` | Per-run copy of saves and game settings; any gameplay progress in this run stays here |
| `home` | Per-run engine home/config/menu/bindings/logs |

The original installed data, menu and cache are not edited. `robocopy` copies the source data without `/MIR` or `/MOVE`, and excludes links/junctions. The copied settings change only UI width/height and HDR when those fields exist. Other copied game graphics values remain intact. The engine RT mode is explicitly requested and recorded separately; Software RT is the default, with hardware auto-promotion disabled. The copied data may contain personal save/settings details, and paths identify local folders: inspect evidence before sharing it publicly.

A separate persistent cache is keyed by engine SHA-256 and GPU driver identity. A new engine or driver gets a separate cache. No cache is deleted. The kit sets explicit home/data/cache paths and deliberately omits the engine's `*_PICKED` markers so the engine treats the named cache as externally managed. Previous cache existence does not mean a route is warm. The first run can be slow; repeat the route and check compiler/queue counters.

Use the same **source data snapshot** for before/after runs. If saves/settings in the installed source change between launches, their digest will change and the comparison is no longer identical. Input replay is not automated: repeating a route manually is useful but is not deterministic simulation. Do not change F1 settings during a marked capture; final menu contents are recorded for review.

### Compare retained runs

After the existing helper has completed and both runtimes have exited normally,
compare the two run directories with Python 3.11 or newer:

```powershell
python .\compare-runs.py "D:\Leila-Results\runs\baseline" "D:\Leila-Results\runs\candidate" --output "D:\Leila-Results\comparison.json"
```

This reads the existing `manifest.json`, `analysis.json` and
`engine-frames.snapshot.csv`; it neither starts another capture nor changes the
originals. `Analyze-LeilaRun.ps1` now binds its output to the exact CSV SHA-256
and refuses to replace reports if the source changes during analysis. Rerun
that analyzer once for older retained snapshots whose reports lack
`inputIdentity`. The comparison reports missing evidence as unknown; it does not
infer absent counters were zero or recover absent historical evidence.

The comparison requires matching source save/settings hashes, explicit scene
notes, rendering profile, actual command-line controls, game/SDK/driver/machine
identities, FG off, a completed valid interval, no dropped/erased work and no
observed pipeline compilation. Engine hashes can differ, as expected when
comparing two code candidates. Run-local evidence paths can differ. For an
intentional feature-only experiment, add `--changed-control LEILA_READBACK_JOIN`
(or the exact implementation control tested). Both runs must explicitly record
different values, such as `0` and `1`; an omitted default stays unknown. The
report lists each declared treatment and rejects other undeclared differences.
Rendering, RT, upscaling, FG and analysis-capture controls cannot use that
exception. A pre-existing cache alone cannot admit a run as warm.

Exit code **0** means the recorded protocol matches. Exit code **2** means the
comparison is inadmissible or its evidence could not be read. Rejected
comparisons still include both runs' measured rates, tails and percentage
differences together with the reasons for rejection. The JSON never certifies
equivalent rendering or the rendered-performance target: notes and hashes
cannot establish the same camera path, correct images or unique rendered
frames. Review corresponding gameplay and repeat the same route A-B-B-A before
drawing a performance conclusion.

GPU list time remains a GPU workload measurement, not a measurement of
translation overhead alone. GPU/CPU phase counters overlap and are retained
separately. Screen capture ordering and image damage cannot identify which
frames were generated; that requires presentation identity evidence.

Portable comparison regression tests: `python -m unittest discover -s performance-kit -p test_compare_runs.py -v`
from the repository root. These synthetic fixtures test evidence admission and
CLI behavior; they measure no title or Radeon performance.

## What the analyzer establishes

`frame_ms` is the interval between host/application presents. The analyzer includes every complete interval wholly inside the gameplay markers, including stalls and failed-present rows. It never trims slow outliers or silently drops low-draw frames. It reports interval count divided by the sum of interval times, not the mean of individual instantaneous FPS values. p50/p95/p99/p99.9 use the nearest-rank definition. A short capture's extreme percentiles have few observations and should not be treated as stable population estimates.

Reported checks include missing sequence rows, engine-reported CSV loss, detailed-event loss, malformed/partial rows, non-monotonic timestamps, capture coverage, failed/status presents, dropped draw/dispatch work, pipeline/shader compilation, and memory/upload pressure. Missing telemetry remains **unknown**. Queue depth and memory pressure are gauges; they are not summed as per-frame events. GPU/CPU phase times can overlap and have asynchronous sampling, so adding them together does not give a valid total frame time.

The report has an explicitly declared *practical near-60 host-cadence screen*: at least 1,000 samples and 60 seconds, a valid capture with at least 97% interval coverage, average host rate ≥59, p95 ≤17.5 ms and p99 ≤20 ms. This is a review aid, **not a locked-60 claim**. The strict fraction within the 16.667 ms budget is shown separately. A passing time distribution with missing objects/textures, different scene work, wrong output resolution or dropped draws is not an acceptable optimization.

The CSV cannot establish the number of generated frames that were actually displayed, physical display refresh, unique simulation-frame rate, input latency, or image quality. `displayedFps` stays null. In particular, the kit never multiplies an observed 30 FPS by two and calls it 60 rendered FPS, or multiplies 60 by two and labels 120 display FPS as measured.

The engine's `--fg-type fsr4` selects its PC FidelityFX integration. That selector is not proof that an ML FSR 4 provider is active on RDNA3. Inspect the runtime's `PC FidelityFX upscaler created`, first-host-upscale, and frame-generation transition records. An initial successful message is evidence of activation, not proof that it stayed active for the entire capture. Check the log for failures and transitions and retain screenshots from the marked route.

## A useful first comparison

1. Keep the same build, driver, source save and graphics settings. Start with **DiagnosticUncapped**, FG off. Warm the route, then capture 120 seconds that include the busy street/driving workload you care about. Record average host FPS, p95/p99 frame times, compilation/drop warnings and obvious visual errors. Do not use a stationary sky/menu view as the only result.
2. Repeat that same route in **DiagnosticUncappedFG** to see the real-frame cost of enabling 2× FG. Keep the preset, upscaler, resolution, traffic and other settings unchanged. The host CSV reports the application's cadence in both runs; displayed FPS still requires an independent presentation measurement. If FG-off is already far below 60, FG will not supply the missing real frames.
3. Inspect output/render dimensions and provider logs; visually inspect textures, lighting, geometry, HUD, motion and pacing. Record the monitor's actual mode/refresh and any in-game/driver VSync or external cap. A flat FPS ceiling can be a limiter rather than workload saturation. The manifest's `--fps 1000` request alone does not prove all other limiters are absent.
4. Once the uncapped results show enough real-frame headroom, test **Baseline60** and **Target120** for the intended capped 60-rendered / 120-displayed experience. Review tails and image quality as well as averages; retain the uncapped evidence separately.
5. For code changes, compare baseline build **A** and candidate build **B** in the **same mode and the same explicit RT selection**. Use Software RT for the primary comparison. Warm both caches independently. Run A-B-B-A and repeat at least twice per important route. Compare per-run median/mean and p95/p99 distributions, compilation/drop/error counts and visible scene work. An optional RT Off run answers a different workload question; it is not a Software RT optimization gain. Alternating order limits temperature/background/order bias; it does not create deterministic OS/GPU scheduling.
6. Accept a change only when the gain persists beyond ordinary run-to-run variation, the slow route improves, and rendering/correctness remains equivalent. Keep the full raw evidence and separate cold-start from warm-route conclusions. A benchmark scalar alone does not identify a cause or prove safety of a code change.

For a display-rate check, capture a separate PresentMon trace of the actual runtime process. PresentMon's frame-type features depend on app/driver instrumentation; verify its supported columns and distinguish application, generated, dropped and displayed events before computing display cadence. A monitor/overlay number is useful context but does not replace the host interval distribution and visual review. The kit intentionally does not invent a parser for unknown PresentMon versions or label a requested FG multiplier as a measured display result.

## Why this profile

AMD documents Quality as a 1.5× scale per dimension, corresponding to 2560×1440 → 3840×2160. AMD recommends roughly 60 FPS before frame generation for quality/latency. FG itself has GPU and CPU/pacing cost, so the real-frame target must also be checked with FG enabled. FSR can reduce rendering work; it cannot guarantee removal of a serialized CPU/driver/synchronization limit. A 60-real-FPS target has about 16.667 ms per frame, while 120 displayed frames have about 8.333 ms display spacing.

Primary references:

- [AMD FSR 3.1 release and integration guidance](https://gpuopen.com/learn/amd_fsr_3_1_release/)
- [AMD FSR 3.1 integration overview, including Quality scaling](https://gpuopen.com/download/FidelityFX_Super_Resolution_3-1_Release-Overview_and_Integration.pdf)
- [AMD frame interpolation swapchain and pacing guidance](https://gpuopen.com/manuals/fsr_sdk/techniques/frame-interpolation-swap-chain/)
- [PresentMon console application documentation](https://github.com/GameTechDev/PresentMon/blob/main/README-ConsoleApplication.md)

## Validation of the kit

Run the deterministic analyzer fixtures without the game:

```powershell
pwsh -NoLogo -NoProfile -File .\Test-Analysis.ps1
```

Windows PowerShell also works with `powershell.exe -NoProfile -File .\Test-Analysis.ps1`. Fixtures cover script syntax (including `build-performance.ps1` when present), all four modes' actual launch arguments and recorded FPS/FG settings, both RT selections, all eight combinations of the three experimental controls in every mode, texture prerequisites, authoritative switch precedence without duplicate arguments or caller-dictionary mutation, Windows argument quoting, asynchronous stdout/stderr draining and removal of inherited experimental controls, exclusion of startup and boundary-crossing intervals, count/time FPS, percentile calculation, missing values, sample loss, failed presents, incomplete CSV writes, no invented display FPS, HTML escaping, legacy/updated manifest reports, optimization activity/failure log extraction, atomic JSON replacement and the standalone analyzer. They validate the argument/evidence-processing code; they do not measure game speed or certify the Windows/game integration.
