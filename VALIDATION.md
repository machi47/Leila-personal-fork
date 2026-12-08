# Validation of the current performance candidate

Updated 7 December 2026. Target: Ryzen 7 7800X3D, RX 7900 XT 20 GB, 64 GB RAM,
Windows 11, Series X profile, 3840×2160 output, FSR Quality and Software RT.
The authoritative source identity and ordered patch count are in
[performance-provenance.json](performance-provenance.json).

## R6 session repair — qualified 126-patch Windows GUI candidate

**[Download the complete candidate launcher](https://github.com/machi47/Leila-personal-fork/actions/runs/47979993372/artifacts/16132579731).**
The workflow artifact contains `leila.exe` and its validation metadata. Extract
the ZIP, close the existing launcher/game, then open this EXE with the same
Windows account and keep the existing game/install folders. The runtime and
diagnostics helper are embedded; no separate compiler or helper is needed.

Source **`9956ae7b049e45201b2bcc1770ac62b237eda7cc`**, engine tree
`56433a1a322db0cbda58a2be68429495e4bf24b9` (126 patches), passed **all 68 required
R5 tests, all 40 required R6 tests, the SM 6.6/DXIL preflight and all four required
shader/texture replay tests** in
[Windows run 47979993372](https://github.com/machi47/Leila-personal-fork/actions/runs/47979993372).
Downloaded native receipts, transcripts and archive digests were independently
checked and retained in [the verification record](engineering/r6-session-audit/windows-native-126/verification.json).
The full optimized engine, diagnostics helper and GUI subsequently built, and
the separate qualification job passed all 26 promotion regressions and verified
the actual candidate. Local verification also checked the downloaded archive,
GUI PE/size/hash, full source recipe and packaged native receipts. A read-only
check of the GUI's embedded resource descriptors confirmed the actual main
engine, helper and metadata bytes match the build manifest.

The GUI is **154,442,240 bytes**, SHA-256
`b013b100cb59ca77389a0e496d872fa4fbedb8ee61875e23ec17649ff7e0a67e`.
The artifact ZIP is 81,358,932 bytes, SHA-256
`9661fcf562fbcc5a2fc5525c977d49a5a223bc5c3be3755cc4f3b7afe9140903`.
This is a qualified workflow candidate, not a newly published release.
Radeon/gameplay acceptance remains unmeasured. The archive's original validation
document is a source-time snapshot; this section and the retained receipts record
the subsequent completed results. Report-only follow-up commits do not change
the candidate's exact implementation source above.

The active continuation is `dev/r6-session-repair`, on the latest exported fork
head `db390069dee12070c1e0d9c99d62c08913c65ee9`. The canonical runtime preserves
all 106 inherited patches and the complete 14-patch `9259a4c` engine export,
then appends the reviewed repair commits. The newer 18-patch M1 experiment and
profiling tools are retained. M1 shared memory remains outside the canonical
recipe after its sibling copy reproduced a stale-byte overwrite and its physical
ownership/generation/admission paths failed review. See the
[session report](engineering/r6-session-audit/REPORT.md) and
[M1 review](engineering/r6-session-audit/m1-candidate-memory-review.md).

Implemented repairs cover transactional UI registration/fallback, provider and
snapshot ownership, recorded-list resubmission, real submission-order write
invalidation, render-target state restoration, letterbox reset, exact alias
publication, and guarded opt-in completed-landing snapshot reuse. The snapshot
cache requires `LEILA_ALIAS_SNAPSHOTS=1`; it remains off by default pending target
cost measurement. Separate title UI requires `LEILA_FPS_LINE=0` and no visible
host overlay; otherwise the original composite is preserved. These limitations
are part of the implemented behavior, not visual qualification.

The R6 native manifest requires **40 tests across eleven selectors**, including
four explicitly selected opt-in production snapshot tests and one actual D3D12
capture/state/pixel test. The latter uses the shared production Host, which
requires SM 6.6 directly indexed heaps even though its pixel assertions do not
dispatch a translated shader. Three additional tests check the test-EXE Agility
exports and explicit WARP location contract. Exact test counts, required process
environment and fork source commit are recorded. All 59 R5 selectors covering
68 tests, the prior native CPU/DXIL gates and release checks remain required.

The prior Windows run `47898794825` stopped at an immutable receipt hash after
Git changed line endings on checkout. The repair preserves that directory's
original bytes with `-text`; a real forced-CRLF checkout regression confirms the
fix. Locked hashes and their validator remain strict.

The [first R6 run](https://github.com/machi47/Leila-personal-fork/actions/runs/47974323350),
at source `98be81f6350aee2db4b591b04fe079edb9fe833d`, verified the immutable-input
fix on Windows and completed 49 of the required 68 R5 tests. It then stopped
before descriptor-ownership assertions because the runner's inbox WARP exposed
SM 6.2. No R6 selector or candidate build ran. Its
[retained receipt](engineering/r6-session-audit/windows-first-attempt/attempt.json)
records that partial result.

The follow-up installs hash-pinned, Microsoft-signed WARP 1.0.23 and Agility
1.614.1. Opted-in unit-test executables export SDK 614 and use a verified D3D12
sidecar; an explicit full-path loader selects WARP before device creation.
It refuses conflicting DLLs and retains the image for process lifetime. The
SM 6.6 capability check, required native selectors and exact counts remain.
Package integrity/extraction and cross-linked PE exports are local checks;
successful Windows loading and execution were subsequently established by the
126-patch run above.

The [125-patch run](https://github.com/machi47/Leila-personal-fork/actions/runs/47978722626)
passed installation, all 29 Windows sidecar-deployment checks, and native core
tests/type checks. Its shader-cache coverage test then found the new
`LEILA_WARP_DLL` missing from the switch inventory. Patch 0126 explicitly
classifies that runtime location beside `LEILA_WARP` in the existing
non-translation list; device-sensitive translation settings remain keyed.
The real scanner and exact coverage assertions reproduced the failure before
the addition and passed after it. The [attempt receipt](engineering/r6-session-audit/windows-second-attempt/attempt.json)
records that R5, R6 and WARP device validation were not reached.

Executed portable checks include 29 tests from the actual Rust UI/publication/
snapshot modules, 24 performance-comparison tests, 26 release-qualification
tests, nine immutable-input tests, one RGP interval regression and 28 native-gate
mock checks. The separate M1 counterexample passes by confirming the rejected
candidate's corruption, not by certifying it. The 866 PowerShell analysis checks
use synthetic runs. Linux MSVC-target checks type-check Windows code and tests;
none of these executions is a native Windows, Radeon or gameplay pass.

The completed Windows workflow retains exact-source R5/R6 receipts with the
candidate. Its independent qualifier passed; publication was skipped by the
repair branch's condition.
No 60-rendered-FPS result, generated-image cure or cutscene-skip crash fix is
established. The older published GUI below remains a historical checkpoint.

## Historical R5 integration source checkpoint

The integration branch contains **106 ordered patches**, reconstructed from a
fresh directory by the production PowerShell preparation script to exactly
`68f04360a4098fe02b9b28afc3e352e18d2d1402`. All eight immutable worker handoffs,
114 delivery files, hashes, namespaces and Git-parsed source paths were checked.
Their original partial receipts remain unchanged. The full
[integration report](engineering/parallel-r5/delivery/09-integration/REPORT.md),
[test results](engineering/parallel-r5/delivery/09-integration/test-results.json)
and [activation matrix](engineering/parallel-r5/delivery/09-integration/feature-matrix.json)
state the accepted scope and exclusions.

Executed portable checks: 375 shader tests passed (8 existing ignored and one
unchanged exhaustive oracle explicitly filtered); 58 actual audio/async module
tests passed; 8 descriptor helper tests and 35 asserted component workloads
passed. Research models/oracles were rerun. The immutable-input validator has
8 passing regression tests and the native gate has 22 passing mock refusal tests
(zero native executions). Required native setup can no longer silently return
a passing descriptor result; new standalone/chain half gates require DXIL.

The final Windows-target Rust checks cover production/test targets and the
diagnostics/record helper, with `blake3/pure` and a mimalloc build-script/link
override in Linux. They establish type correctness, not native linking,
Windows test execution, DXIL validation, Radeon/gameplay or a released EXE.
The unchanged native C/ASM configuration and all existing native gates remain
required in CI, plus 59 R5 selectors covering exactly 68 tests. Lane 10 owns
those native runs, packaging and publication.

Audio/async and descriptor fixes use ordinary guarded production paths. IOCP
is experimental/default-off. Half representation and semantic cache wiring are
integrated, but native-half lowering has no qualification receipt and remains
disabled. Producer-fed heap runtime is excluded because lane 01 supplied no
production patch/attachment. Saved settings and all launcher/performance-kit
source files are byte-identical to the campaign anchor. No crash cure or FPS
gain is established. Published baseline evidence below remains historical.

## Published 84-patch Windows GUI

**The complete new GUI `leila.exe` is built, verified and published from source
`6e87875f4695522371f07fb1288ed39900d00cf8`.**

**[Download the new leila.exe](https://github.com/machi47/Leila-personal-fork/releases/download/performance-6e87875f4695/leila.exe)**
from the [84-patch preview release](https://github.com/machi47/Leila-personal-fork/releases/tag/performance-6e87875f4695).
The [exact Windows run](https://github.com/machi47/Leila-personal-fork/actions/runs/47823385354)
completed both build and publication successfully. All required native core,
pipeline/cache, shader/DXIL, host/capture, memory alias/guard, DirectStorage and
evidence-fixture gates passed. Both optimized embedded executables and the GUI
compiled successfully; all 13 release-promotion tests passed.

The GUI is **152,653,312 bytes**, SHA-256
`d5c52b31b1bac12ff3f41530b3e301b8456d0ad036a69f23f9e83d7ace4657ed`.
The [candidate artifact](https://github.com/machi47/Leila-personal-fork/actions/runs/47823385354/artifacts/16062569696)
is 80,835,721 bytes, SHA-256
`593e46d6fa3b4470e0e2f12dc7f66bc846433267d5709d448e7224873b3d6e9a`.
Verification checked the actual AMD64 PE32+ Windows GUI/non-DLL header, exact
clean source, all 84 ordered patch identities, reconstructed engine tree, bundled
helper metadata and GUI content hash. All nine published asset sizes and digests
match their candidate/prepared files. The actual Git tag points directly to the
source commit above. Release `472336428` is published as a prerelease.

**SM 6.6 WARP replay remains unavailable:** the capability probe executed and
reported an SM 6.2 software adapter. It is not a replay pass. Radeon gameplay,
cutscene-skip behavior, capture overhead and 60-rendered/120-displayed FPS remain
unmeasured. The native CPU/DXIL success does not establish those results.

Records: [candidate verification](evidence/2026-12-07/round4/windows-84-candidate.json),
[selected native/build log](evidence/2026-12-07/round4/windows-84-complete-build.txt),
[native capability metadata](evidence/2026-12-07/round4/windows-84-native-replay.json),
[publication receipt](evidence/2026-12-07/round4/windows-84-publication.json), and
[release-promotion log](evidence/2026-12-07/round4/windows-84-publication-log.txt).
The release's attached validation document and provenance booleans are source-time
snapshots; this section records the subsequent completed build and publication.

## Source-time checks for round 4

The new **84-patch source** implements streamed-title-memory generation safety,
real pending DirectStorage cancellation, lazy scatter-decode reuse, bounded
optional scheduling bypass, shader-analysis work removal and bounded first-use
PSO retention. The exact engine tree is
`b0823df7f44df05c771124b520a733542162b979`.
See [the complete mechanism/activation report](engineering/IMPLEMENTATION-ROUND-4.md).

Executed local results: 368 shader tests passed, 8 ignored and one explicitly
filtered exhaustive unchanged arithmetic oracle; 14 DirectStorage ownership tests,
5 physical-view index tests and 6 retention-policy tests passed. All 13 release
promotion tests passed. Component timings and limitations are retained in the
round-4 reports. Initial local Windows cross-checks were blocked by missing native
MSVC tools, then parallel Rust checks were killed for resource use. Those attempts
are not passes. The final single-job integrated Windows-target Rust check passed
for `leila`, `leila-gpu` and `leila-hle`, including test sources, with bench-remote.
That check used `blake3/pure` and a Cargo mimalloc build-script/link override to
avoid unavailable MSVC C/ASM tools, with development debug output/incremental
compilation disabled. It is a Rust type-check, not native linking or execution.
Normal native Windows CPU/DXIL/build gates retain their ordinary SIMD/C/ASM
configuration; release metadata records their exact result. No new EXE or
target-game FPS result is implied by this source-time status.

## Native attempt and test-runner correction

The [first round-4 Windows attempt](https://github.com/machi47/Leila-personal-fork/actions/runs/47812131728)
at source `519f2d85c57d99610c04c4e27b419b68a9915578` passed the selected shader,
pipeline, view-generation and guard tests through the beside-write/copy test.
The next exact selector used `watch::tests` for a test that is actually in
`watch::many_askers_tests`. It selected zero tests; the required-count assertion
correctly rejected the run before packaging. Later tests are unvalidated, not passes.
The [selected native log](evidence/2026-12-07/round4/windows-83-native-failure.txt)
records the result. It also shows repeated roughly 92-second rebuilds of the
GPU test executable, explaining the long stage without establishing a runtime hang.

The revised CI uses the correct names, named time-limited stages and compiler-reported
test executables reused for multiple selectors. All original checks and exact-count
assertions remain. Patch 0084 separately replaces a panic-sensitive test barrier
with an unwind-safe channel and ten-second handoff deadline; that test had not run
in the failed attempt. The integrated Windows-target Rust check passed again in
119 seconds after this test-only correction. The subsequent corrected 84-patch
native run completed the required gates and release builds recorded above.
The additional portable pipeline suite passed 25 tests, with one existing benchmark
ignored and one Windows-specific sharing test excluded by platform configuration.

## Previously published 76-patch baseline

**The complete 76-patch Windows GUI candidate is built and verified at source
`0686ce042d347970a7163e0a883ec15570f579fd`. Native CPU/DXIL checks, both embedded
engine builds and GUI packaging passed. SM 6.6 WARP shader replay was unavailable.
No Radeon gameplay FPS gain or cutscene repair has been measured.**

[Download the previous 76-patch leila.exe](https://github.com/machi47/Leila-personal-fork/releases/download/performance-0686ce042d34/leila.exe)
from the [preview release](https://github.com/machi47/Leila-personal-fork/releases/tag/performance-0686ce042d34).
The [exact Windows run](https://github.com/machi47/Leila-personal-fork/actions/runs/47747604155)
completed both build and release publication successfully. The original
[candidate artifact](https://github.com/machi47/Leila-personal-fork/actions/runs/47747604155/artifacts/16031615324)
is also retained.
Its `leila.exe` is the GUI launcher, 152,567,296 bytes, with SHA-256
`7a11e550ea717106e1e942907a1dac3a88c650afd52d680623184829433ee7d6`.
The artifact ZIP is 80,793,486 bytes with SHA-256
`bc7aec319533ba2edea8b1d1679f5a28fbf4c76fe8c01a2957c78924d4d5798e`.
Exact source, all 76 patch identities, the clean build, helper metadata and actual
AMD64 PE32+ GUI/non-DLL header were verified. See the [candidate verification record](evidence/2026-12-06/automatic-evidence/windows-76-candidate.json).
Release `471838900` is published as a prerelease, with all nine assets uploaded.
The actual tag `performance-0686ce042d34` points directly to the exact source
above; GitHub's EXE asset digest and size match the locally verified binary.
The release's bundled validation document is the source-time snapshot; this
branch document records the subsequent completed build and publication.
The [bounded native/build log](evidence/2026-12-06/automatic-evidence/windows-76-complete-build.txt)
and [publication receipt](evidence/2026-12-06/automatic-evidence/windows-76-publication.json)
retain the completed results and exact release assets.

## Automatic workload evidence checkpoint

The new source adds actual original/host shader bytes, bounded raw GPU workloads,
exact decoded operands, a bundled local analysis helper and streamed ZIPs capped
at 448 MiB. Live reports are requested every 15 minutes after actual game spawn;
the final report follows exit/Stop. The newest two live reports per session are
retained. See [the complete implementation contract](engineering/AUTOMATIC-WORKLOAD-EVIDENCE.md).

Executed portable checks: **40 archive/lifecycle tests, 12 shader-export tests,
30 integrated workload/replay tests, 6 launcher-policy tests, 11 runtime-control
tests and 13 release-promotion tests passed**. Replay fixtures include bounded
decoding/serialization, retained captures after a late publication failure,
structural references and exact per-loop alpha/HDR output comparison. Live ZIP
fixtures cover scheduling, ownership, cancellation, source changes, completion
markers, failure recovery and retention. Release tests verify the actual x64
GUI PE headers, producer-attempt artifact selection, annotated tag targets and
no publication after failed uploads. These checks do not execute the game or
establish Radeon performance.

The [71-patch checkpoint run](https://github.com/machi47/Leila-personal-fork/actions/runs/47739113650)
reconstructed its exact source and passed the performance-kit checks, then
failed in the loader CPU suite. The CLZERO invalid-page test released its
address before emulation, allowing another parallel fixture to reuse that
address. Patch 0073 keeps the reservation while decommitting its contents and
releases it only after the original refusal assertion. No assertion was removed
and tests remain parallel. That first correction was itself wrong: the
[73-patch run](https://github.com/machi47/Leila-personal-fork/actions/runs/47741112592)
passed the breakpoint fixture and all 110 formats tests, then exited with
`STATUS_ACCESS_VIOLATION`. The runtime deliberately admits reserved pages so the
title's fault handler can commit them; this fixture had already removed its
handler. The follow-up uses a verified `MEM_FREE` address below Windows' minimum
application allocation address, which another parallel fixture cannot reuse.
Production lazy-commit handling and all existing guard/byte assertions remain.
The [recorded failure](evidence/2026-12-06/automatic-evidence/windows-73-loader-fixture-failure.txt)
is retained; the subsequent 76-patch native run validated the corrected fixture
and new GPU modules.

The [74-patch run](https://github.com/machi47/Leila-personal-fork/actions/runs/47741935765)
then passed all **102 loader tests** (including the corrected guard and memory
fixtures), all 110 formats tests and 26 pipeline tests, with existing ignored
benchmarks unchanged. Windows engine checking found a syntax error in
`evidence_metadata`: the JSON macro treated an array expression as a JSON array
before its Rust method chain. Patch 0075 calculates the unchanged truncation
predicate before constructing the JSON object. No runtime policy or validation
gate changed. The later 76-patch run completed the collector/helper builds.

The [75-patch run](https://github.com/machi47/Leila-personal-fork/actions/runs/47742770726)
compiled the production GPU library. Its test target then found 12 numeric
empty-collection assertions whose element type became ambiguous after adding
`serde_json` (18 compiler diagnostics). Patch 0076 uses equivalent `is_empty()`
assertions in descriptor, page-buffer and write-watch tests. No test condition,
production behavior or validation gate was removed. The following 76-patch
native run passed these checks.

The [76-patch run](https://github.com/machi47/Leila-personal-fork/actions/runs/47743763555)
passed core (36), formats (110), loader (102) and pipeline (26) native tests, the
Windows engine/test checks and diagnostics-helper check. It executed the required
basic-WARP capture-timeout test, 12 shader-export tests and 30 replay/reference/
parity tests. The Windows launcher fixtures passed 38 archive/live-export tests
and 5 evidence-policy tests. Both optimized engine executables built, and the
fresh helper passed its replay CLI capability probe. SM 6.6 WARP shader/texture
replay was separately unavailable. GUI compilation then failed because one
`ChildPoll::Failed` arm assigned an `io::Error` to `Option<String>`; it now uses
`error.to_string()`, matching the neighboring termination-error path. No runtime
policy or test gate changed. See the [bounded exact-source evidence](evidence/2026-12-06/automatic-evidence/windows-76-native-and-gui-result.txt).
No complete candidate GUI artifact was produced by that failed run. The workflow
now uses the official split cache restore/save actions to preserve compiled
outputs after non-cancelled failed attempts. Cache publication alone is optional;
all correctness, packaging and release gates remain mandatory.

The new Windows workflow checks both the ordinary runtime and diagnostics
helper, requires real WARP execution of the live-device capture-timeout test,
and packages both executables. That fence test needs only a D3D12 device;
shader-model-6.6 replay availability remains a separate gate. The helper CLI
capabilities are verified during packaging. An older release does not include
this collector.

The previous checkpoint is [c2f6761](https://github.com/machi47/Leila-personal-fork/commit/c2f676199699e8de675e6bb809adc9f9bc8d6c93):
[native run 47716049524](https://github.com/machi47/Leila-personal-fork/actions/runs/47716049524)
succeeded, including CPU/DXIL gates and full launcher packaging. Its artifact is
[16016428745](https://github.com/machi47/Leila-personal-fork/actions/runs/47716049524/artifacts/16016428745),
SHA-256 `ab82114e128660b0c3a7cc41e3ed4768e4fed53987f771ce1c94f6a99035b302`.
WARP SM 6.6 replay was unavailable and the corresponding GPU step was skipped.
The following phase-four results are preserved as the preceding implementation
record, not as validation of the new collector.

See [Round 3 implementation](engineering/IMPLEMENTATION-ROUND-3.md), the
[109-item crosswalk](engineering/SPACE-CHECKLIST-CROSSWALK.md), and
[32 further proposals with updated implementation status](engineering/NEXT-OPTIMIZATIONS.md).
The new work preserves the requested image workload and extends the existing
report flow; it does not add another profiling subsystem.

## Preceding phase-four checks

| Check | Result | Meaning and boundary |
| --- | --- | --- |
| Ordered patch replay | Passed for all 63 patches | The actual PowerShell preparation script reconstructed exact tree `a30bee5c1d2e3d49dbe7af8a55528f8840a63010`, including both final native-fixture and immutable-source caller corrections. |
| Formats library | 110 passed; 7 existing ignored | Complete-output differential checks for row-band copying/detiling, including padding, sparse/dense writes, tiled/linear layouts, arrays, rebasing and conservative XOR/tail fallback. |
| Pipeline library | 25 passed; 1 benchmark ignored | Bounded cache reclamation, concurrent identical/different work, failures, panics, expiry and lifetime checks. |
| Shader library | 361 passed; 6 existing ignored; 1 unchanged exhaustive oracle filtered | Real decoder/lowering/optimizer gates and emitted-IR arithmetic tests. The filtered whole-u32-domain `legacy_mul_forms_are_exact` test is unchanged. |
| Arithmetic detail | 213,122 wide-MAD and 224,898 normalization cases passed | Independent integer references checked before and after the IR optimizer; these are not driver/GPU executions. |
| Immutable shader-source fixture | 3 passed; 1 benchmark ignored | All 2,048 combinations of the 11 classification patterns, immutable contents, shared twins and concurrency. |
| Sparse-refresh production fixture | 10 passed | Exact interval union, owner separation, gap preservation, fragmentation bounds, proven-ahead coverage and ordered writes. |
| Texture/transfer production fixture | 27 passed | Includes immutable row-upload ledger/packing and reusable readback-copy plans. The isolated upload helper suite also passed 23 cases. |
| Performance kit | 864 checks passed | New row-band flag follows the existing explicit bundle in launch, override, isolation, manifest and HTML output. Synthetic analysis only. |
| Integrated Windows engine/GPU/HLE test targets | Passed | `cargo check --locked -p leila -p leila-gpu -p leila-hle --tests --features bench-remote --target x86_64-pc-windows-msvc` completed for the final source with Rust 1.98.1, clang 19.1.7 and Windows SDK 10.0.22621. This checks real Windows modules and test bodies; it does not execute them or link a release. |
| Native Windows CPU/release | Passed at c2f6761 | Run 47716049524 passed native CPU/DXIL gates and full release packaging for the 63-patch source. |
| Native WARP/GPU parity | Not yet established | Workflow preflight records runtime unavailability explicitly. If WARP is available, shader replay and immutable row-copy readback failures block packaging. WARP is separate from Radeon/game acceptance. |

Raw results and benchmarks are in [phase-four evidence](evidence/2026-12-06/phase4/).
The [historical phase-three record](engineering/validation-phase3-checkpoint.md)
retains prior capture/FSR/storage/descriptor checks and older failed/successful
native checkpoints. Those earlier results do not execute this round's changes.

## First native phase-four run and report-handle correction

[Run 47715613237](https://github.com/machi47/Leila-personal-fork/actions/runs/47715613237)
reconstructed all 63 patches on Windows and found the installed x64 DXIL validator.
It then stopped in the required performance-kit test: `ReadAllLines` could not
open a completed child log while `LoggedProcess` retained its write handle.
The process output had already drained; the reader and writer sharing modes
were incompatible on Windows. The production runtime help probe had the same
read-before-disposal pattern.

`LoggedProcess.Finish` now releases both writers after draining output, while
retaining the process exit code until disposal. Completion/disposal are serialized
and disposal is idempotent. The original 1,000-line stdout/stderr assertions stay
in place. No retry or ignored failure substitutes for a closed writer. The
follow-up native run must establish this correction and execute the engine gates;
the failed run produced no candidate executable. Engine tree and all 63 patches
are unchanged. See [the exact failure](evidence/2026-12-06/phase4/native-63-report-handle-failure.txt).

## Measured component reductions

These measurements describe isolated CPU work or generated compiler output.
They do not predict an FPS gain on the target machine.

| Workload | Before → after | Scope |
| --- | --- | --- |
| Sparse 4 KiB write in initialized 2048² RGBA, 64 KiB tiled layout | 16 MiB → 1 MiB for each source copy, detile, frozen snapshot and planned GPU upload | Byte coverage established by production helpers. Actual GPU transfer duration is not measured. |
| Same source-copy/detile CPU benchmark | 3.917 ms → 0.136 ms median | Linux CPU benchmark; no Windows tracking, mapped upload-memory timing or game execution. |
| Saturated 16,384-slot compiler membership, 10,000 misses | 244.615 ms → 7.979 ms | Weak checks fall from 163,840,000 to at most 320,000; required work still runs when sharing capacity is full. |
| Repeated full digest for one 256 KiB source, 10,000 lookups | 417.613 ms → 8.162 microseconds | Retains the already-calculated full digest; excludes initial source hashing and all remaining PSO work. |
| 4,096 disjoint readback pieces | 20.301 → 13.490 microseconds median | Reused owner-local scratch; warmed allocations 5,632 → 0 over 512 runs. |
| Decoded BVH32 / BVH64 kernel | 715 → 697 / 719 → 701 live IR instructions | Common bounds loads 25 → 22. Actual Radeon ISA, spills and duration remain unknown. |
| Decoded 11-bit normalized-buffer kernel | 94 → 76 live IR instructions | Exact normalization shift preserved. |
| Wide MAD low / high / carry kernels | 42 → 35 / 43 → 41 / 51 → 45 live IR instructions | No Int64Ops requirement from this operation; its small DXIL container may grow because it adds an intrinsic declaration. |

Dense texture cases are retained: about 6% slower for linear and 4% slower for
4 KiB tiled layouts in the measured CPU benchmark, with the 64 KiB tiled case
approximately unchanged. Distant changes may span the whole mip. Benefits depend
on the actual title's eligible patterns; reduced work in one component is not a
whole-frame result.

## Release identity and download

The **50-patch** source at
[`f52be29`](https://github.com/machi47/Leila-personal-fork/commit/f52be2923a4c191474ccfda69c392f976e6d4c00)
passed native CPU gates and full launcher/release-engine packaging in
[run 47702772386](https://github.com/machi47/Leila-personal-fork/actions/runs/47702772386).
Its [artifact](https://github.com/machi47/Leila-personal-fork/actions/runs/47702772386/artifacts/16011706001)
is 68,302,707 bytes and has archive SHA-256
`2808460350fa81694b4ff39a3fc84305726485f017b2299e0c779e3ec4504bdb`.
That executable is a runnable preceding checkpoint and contains none of this
round's subsequent patches. Artifact retention ends 20 December 2026.

For the new source, follow the matching commit in
[Windows candidate runs](https://github.com/machi47/Leila-personal-fork/actions/workflows/windows-candidate.yml).
Only successful jobs package a launcher. The package records source and executable
hashes, Windows CPU validation, separate native replay status, and false
Radeon/game-validation flags until those tests actually happen.

## Remaining acceptance

The new default paths are bounded compiler membership, immutable source/digest
reuse, sparse refresh/proven coverage and the three exact shader rewrites.
The existing Incremental texture updates option now enables row-band work with
its parent flags, and remains default off. Readback-plan reuse follows the
existing readback-join experiment. Those paths retain their ownership, first-use,
remap, unsupported-format and dense/fragmented fallbacks.

Still required: native shader/row-copy replay, RX 7900 XT image and timing parity,
actual title resource remapping and aliases, the reported intro/cutscene-skip
crash, and a matched route using the unchanged 4K/Series X/FSR Quality/Software RT
workload. No cutscene-crash cure or 60-rendered/120-displayed result is established.

The launcher produces bounded live ZIPs about every 15 minutes and a final ZIP
after exit/crash/Stop. Periodic packaging does not run GPU replay during play.
Host presents, title updates, requested FG factor and physical displayed frames
remain separate measurements. `GPU QUEUE EST` can overlap CPU waits. Dropped or
erased work, disabled lighting and target multipliers cannot establish an
equivalent-work performance gain.
