# Validation of the integrated candidate

Updated 6 December 2026. The target remains a Ryzen 7 7800X3D, RX 7900 XT
20 GB and 64 GB RAM, with the Series X profile, 3840×2160 output, FSR Quality
and Software RT. The current manifest contains **49 ordered patches**: 20
baseline patches and 29 candidate patches. Its resolved engine commit is
`7cd1d99019157289a8c33bde25a6d0ba344ad3f8`, with source tree
`3910b6551eb6810727ff2e588ef432005e2a5454`.

Source implementation, portable execution, Windows compilation, Windows release
linking, GPU execution and gameplay acceptance are separate results. **No game
FPS improvement or repaired cutscene crash has been measured here.** See the
[complete 109-item status crosswalk](engineering/SPACE-CHECKLIST-CROSSWALK.md),
[22-ticket implementation matrix](engineering/IMPLEMENTATION-ROUND-2.md), and
[32 further optimization proposals](engineering/NEXT-OPTIMIZATIONS.md).

## Current checks

| Check | Result | Exact scope |
| --- | --- | --- |
| Integrated Windows engine, GPU and HLE test targets | **Passed** | `cargo check --locked -p leila -p leila-gpu -p leila-hle --tests --features bench-remote --target x86_64-pc-windows-msvc --jobs 2`. Rust 1.98.1, clang 19.1.7, Windows SDK 10.0.22621, normal native dependencies. Compiles all newly merged code and Windows-only tests; does not execute or link a release. |
| Windows launcher test targets | **Passed** | Full Tauri launcher, Windows process/capture code and the new streaming controls compile. Compiler-family probe and existing unused-code warnings are retained in the log. |
| Frontend | **Passed** | TypeScript and Vite production build, including all new controls. No Windows visual test. |
| Automatic frame capture | **22 passed** | Real production recorder, complete 119-column schema, independent phases, queue loss, rotation, bounded first/worst rows and idle checkpointing. No filtered schema assertion remains. |
| FSR/settings/SR helpers | **34 passed** | Ownership, missing/repeated/erased inputs, settings merge policy, deferred provider errors, stale-input prevention and concurrent history-reset preservation. No native FidelityFX DLL execution. |
| Placed-view coverage | **4 passed** | Large views, boundaries, gaps, duplicates, overflow/unknown coverage and 32,768 comparisons against an independent exhaustive oracle. |
| DirectStorage transfer helpers | **11 passed** | Initialized scratch reuse, capacity accounting, concurrent leases, short/failed decode, exact write coverage and bounded decode-once remap replay. Native module tests compile; live title streaming remains open. |
| Descriptor handshake | **5 passed** | Reader/writer races, frame identity, more than 64 writes, ownership/expiry and repeated prefix replacement. The D3D12 fixture compiles but has not executed on a GPU. |
| Capture analysis kit | **796 synthetic checks passed** | Launch identity, RT/optimization controls, loss/unknown handling, interval statistics, logs and report output. Erased command-list recovery invalidates an apparent equivalent-work speedup without deleting measured intervals. |
| Archive/recovery suite | **19 passed at the preceding integration** | ZIP final-size cap, allowlist, redaction, metadata, recovery identity and retention. Its source is unchanged in this final seven-patch extension. |
| Core/formats/loader/pipeline/shader libraries | **39 / 105 / 22 / 21 / 357 passed at the preceding integration** | Those library implementations are unchanged in this extension. Seven existing format tests and six shader tests remain ignored; one unchanged exhaustive legacy float oracle was filtered. These are CPU/translation correctness results, not GPU timings. |

Current raw logs and source identity are in
[evidence/2026-12-06/phase3](evidence/2026-12-06/phase3/). The preceding combined
library run, texture/prelude, fence/query-retirement and other focused checks
are retained in [phase2 evidence](evidence/2026-12-06/phase2/). The ordered patch
replay must reproduce the manifest's exact final tree, not merely apply without
conflicts.

## Windows release workflow

The native Windows workflow reconstructs the hash-checked source, runs CPU
correctness gates, compiles engine/test targets and builds a full launcher with
its embedded release engine. Only successful builds upload a candidate with
source commit and executable SHA-256. A build artifact is not a gameplay pass.

- The older **26-patch candidate** at `3bd126e47b4a18123d41a08782addfe9f800f62c`
  passed its native Windows workflow and release build in
  [run 47696273674](https://github.com/machi47/Leila-personal-fork/actions/runs/47696273674).
  It does not contain the later changes.
- The **42-patch checkpoint** at `47c0bc9ae19deebec9e2e7b64b8e09366eb85079`
  passed reconstruction and compilation, then its two CPU scheduling tests
  accidentally initialized the production GPU backend and exited with code 3 in
  [run 47699155831](https://github.com/machi47/Leila-personal-fork/actions/runs/47699155831).
  No release artifact was produced for that checkpoint.
- The current source isolates the tests' driver policy while exercising the
  actual queue construction, age and promotion logic; production policy is
  unchanged. A third fixture verifies the injected policy/identity contract.
  **The new native workflow is required to establish the fix and current release
  link.** Its live result is visible under [Windows candidate runs](https://github.com/machi47/Leila-personal-fork/actions/workflows/windows-candidate.yml).

The precise diagnosis is in
[phase-two-native-queue-fixture.md](engineering/phase-two-native-queue-fixture.md).
Do not label the older successful artifact as the current candidate.

## What the source checks establish

The candidate removes or guards specific repeated work and invalid state:
complete-key compilation sharing, conservative selective CPU texture copies and
uploads, local mapping observations, CPU-only prelude parallelism, adjacent
readback-copy joins, exact integer/BVH address lowering, producer-fence query
retirement, bounded diagnostics outside submission locks, DirectStorage scratch
reuse/accounting/replay, exact placed-view overlap queries and late direct-SRV
preparation. FSR changes retain actual owners, distinguish recording from native
provider success and prevent erased/failed inputs from being reused for FG.

Heavier new texture, readback-join, async-FG, complete staging-reservation and
decode-replay paths remain explicitly selectable. Their fallbacks preserve work;
combining the code does not make an untested path a default quality setting.
Exact-build mod manifests support guarded data patches, declared DLL/shader
payloads and equal-length read-only file overlays. They do not supply an optimized
game-specific shader or a general executable detour system.

## Historical isolated measurements

The earlier dirty-mip benchmark copied the same 11,272,192-byte source in both
paths, then performed full or selected CPU detiling of a 2048×1024 RGBA8 texture
with ten mips. Seven alternating-order samples of sixteen refreshes on a shared
Linux AMD EPYC host produced these medians:

| Write pattern | Full copy + detile | Selected detile | Scope |
| --- | ---: | ---: | --- |
| Packed tail page, five affected mips | 2.139248 ms | 0.580288 ms | 3.69× within that isolated CPU workload |
| First mip only | 2.046083 ms | 1.468330 ms | 1.39× within that workload |
| All mips dirty | 2.126102 ms | 2.219039 ms | About 4.4% slower in that shared-host sample |

Checksums matched. These measurements predate selective source copying and
immutable uploads and include no Windows tracking, GPU upload or gameplay.
They cannot be used as performance measurements of the later path. Raw evidence
is in `evidence/2026-12-06/dirty-mip-refresh/`.

The BVH u32-limb lowering passed 482,944 arithmetic/IR comparisons. Synthetic
BVH32 IR changed 719→715 instructions and DXIL 7,628→7,600 bytes; BVH64 changed
724→719 and 7,652→7,620 bytes. Earlier native-BFE/packed-integer reductions are
preserved in the shader evidence. Driver optimization, register pressure and GPU
time determine whether these representations improve performance.

## Acceptance still requiring the target machine

The reported intro/cutscene-skip crash, repeated transitions, normal exit, Stop
while hung, launcher restart, long-running report rotation, image parity and
actual capture overhead need Windows/title execution. Native shader, selected
texture readback, descriptor, FSR provider and queue-overlap fixtures need a GPU;
Radeon acceptance specifically needs the RX 7900 XT.

After a native SR provider returns an error, it may have partially modified the
command list. The candidate records failure, blocks stale FG and requests a
history reset. It does not claim a safe rollback of unknown provider state; base
output may remain stale or partial until a successful dispatch.

Host-present intervals, title-present deltas, requested FG factor and physically
displayed frames remain separate. `GPU QUEUE EST` is an occupancy estimate;
CPU waits can overlap it. Shared allocations alone do not establish eviction.
Earlier captures with RT Off are different workloads from Software RT. No
omitted draw, empty recovery, disabled lighting or invented 2× counter establishes
60 rendered / 120 displayed FPS.
