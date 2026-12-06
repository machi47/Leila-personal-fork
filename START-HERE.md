# Leila 4K performance branch

This branch contains implemented source changes and a concrete continuation
plan for a Ryzen 7 7800X3D / RX 7900 XT 20 GB / 64 GB Windows PC. The target is
Series X, 3840 × 2160 output, FSR Quality and Software RT, with 60 rendered FPS
and separately verified 2× frame generation toward 120 displayed FPS.

**Start an implementation session with [CODEX-START-HERE.md](CODEX-START-HERE.md).**
The complete source map, commands and 22 engineering tickets are in
[WINDOWS-PERFORMANCE-HANDOFF.md](WINDOWS-PERFORMANCE-HANDOFF.md).

## What is implemented

The engine patch series includes immutable XOR copy-plan reuse, exact integer
simplification/native high multiply, native bitfield extraction, packed-i16
arithmetic simplification, optional dirty-mip CPU refresh, FSR transition/history
and retirement fixes, and checked GPU fence waits. The launcher changes correct
preload completion, process identity/ownership, abnormal exits and Stop handling.
The capture and crash tools preserve build/settings identity and failure evidence.

The full Windows-target engine, launcher and Windows shader-test code **type-check**.
Portable suites and fault tests pass. The texture benchmark demonstrates less
CPU work for partial writes; it does not establish game FPS. See
[VALIDATION.md](VALIDATION.md) for exact results and execution boundaries.

## Normal Play with automatic diagnostics

The updated full launcher records a bounded session automatically. After exit,
crash or Stop, **Show diagnostics** selects one ZIP capped at 16 MiB for attaching
to chat. Recovery on the next launcher start preserves incomplete sessions.
No GitHub token or manual profiling hotkey is needed. Build it on Windows with:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-auto-capture.ps1
```

Run `target/launcher/release/leila.exe`. This builds both the updated GUI and its
embedded candidate engine. The upstream EXE already downloaded is a separate
binary. See [automatic diagnostics](engineering/AUTOMATIC-DIAGNOSTICS.md) for
capture contents, bounds, interpretation and native-validation limits.

## Build both engines on Windows

Install Git, Rust/rustup and Visual Studio C++ Build Tools with a Windows SDK.
From this repository's root, run:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-performance.ps1 -Variant Both
```

The script verifies the ordered patch hashes, builds matching baseline/candidate
CLI engines and retains resolved sources, logs and binary manifests under
`performance-build/<build-id>/`. Baseline applies the original 20 patches;
candidate adds six patches, 0021 through 0026. Node is needed for the separate
GUI launcher build, not this engine-only build.

Do not build only `engine/base-d`: it is the vendored input to the patch series.
`performance-provenance.json` identifies the source, patches and final engine
tree. The upstream revision is `82424d15e4933df258169c953ff1a9598ddd549a`.

## Exercise the prepared changes

Open `performance-kit/Run-Leila-Performance.cmd`, select the built **CLI runtime**,
the game directory, source save/data directory and AMD SDK directory. Preserve
Software RT for the primary comparison. Choose the explicit experimental
dirty-mip checkbox to exercise that new path; it is off by default.

The kit isolates save/settings copies and persistent caches. Start with matched
`DiagnosticUncapped` and `DiagnosticUncappedFG` runs, then use capped `Baseline60`
and `Target120` modes for pacing. See [performance-kit/README.md](performance-kit/README.md)
for commands, paths and off/on comparison. Logs measure host presents; displayed
120 FPS requires presentation evidence rather than multiplying a configuration.

The separate `performance-kit/Collect-Leila-Stall.cmd` collects bounded logs and
runtime identity during a stall or after a crash. It includes title-specific
`crashes.log` and can identify the installed engine after its process exits.

The code is ready for native build/validation and continued implementation.
Windows game execution, target-GPU parity/performance and the reported cutscene
skip crash remain to be validated. No fixed FPS improvement is promised.

Original upstream notices, README content and licenses are retained.
