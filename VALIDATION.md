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
| Patch reproduction | See `evidence/2026-12-06/patch-reproduction.json` | Fresh ordered application of all 25 hash-checked patches reproduces the complete tested engine git tree. |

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
