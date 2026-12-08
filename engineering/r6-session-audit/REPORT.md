# R6 session audit and runtime repair

Campaign: `leila-r6-session-repair-2026-12-07`. Branch: `dev/r6-session-repair`.

**Completed:** the 126-patch Windows GUI candidate built and passed independent
payload qualification after all required native gates. The
[candidate download](https://github.com/machi47/Leila-personal-fork/actions/runs/47979993372/artifacts/16132579731)
contains the full launcher with its runtime and diagnostics helper embedded.
Exact build source: `9956ae7b049e45201b2bcc1770ac62b237eda7cc`.

This continuation preserves the latest exported implementation and addresses
specific source defects. It does not establish a 60-rendered-FPS result, a cure
for the cutscene-skip GPU hang, or visually correct frame generation. Those
outcomes require execution on the target PC with the title and retained evidence.

## Source continuity

The fork parent is `db390069dee12070c1e0d9c99d62c08913c65ee9`. The earlier
`fa7f2f8405c1c41a5bbf0286b6c60258cd0548aa` export contains the actual engine head
`9259a4c`, including the UI test-fixture correction after
`5c38309`. All 106 inherited recipe entries remain byte-identical. The 14 exported
R6 patch payloads are copied byte-for-byte into recipe entries 0107–0120; new
repairs are appended. The older `r6-base84` experiment is not the integration base.

The later profiling tools, RGP observations and complete 18-patch M1 candidate
are also preserved. The M1 candidate remains in `engine/candidates/r6-m1-14cbff4`;
its unsafe shared-memory changes are excluded from the canonical build for the
specific reasons in [the M1 review](m1-candidate-memory-review.md). Its overlay
patch `e96e2c1` is superseded by the guarded overlay fallback described below.

| Stage | Exact engine tree |
| --- | --- |
| Complete 106-patch baseline | `68f04360a4098fe02b9b28afc3e352e18d2d1402` |
| Baseline plus all 14 actual exported R6 patches | `dd7f5f6a3307f21f84356aa2a3a331c06c1040e4` |
| First 124-patch repair candidate | `b440602b28ebf6837a60903c3ac626c75202e93a` |
| 125-patch native runtime bootstrap | `da741d00c739914476953280a82af21f56d468d6` |
| 126-patch candidate with runtime-switch inventory | `56433a1a322db0cbda58a2be68429495e4bf24b9` |

The release qualifier now permits appended patches while hashing the complete
ordered 106-entry prefix. R6 qualification also pins the full 120-entry inherited
recipe. It requires a separate exact-source R6 native receipt in addition to all
68 required R5 tests, checks every selector/count/result and binds receipt hashes
to the candidate. Portable tests and mocked gate results cannot qualify a native
Windows build. The repair branch builds a candidate; it does not publish a release.

[Source-time results](source-checks.json) record the fresh reconstruction,
Windows-target production/test type check and portable executions. The complete
[FG contract review](fsr-ui-contract-audit.md) gives the adapter-level details.
[Native-bootstrap follow-up checks](native-bootstrap-checks.json) record the
appended runtime setup and its separate source-time validation.

## Findings from the supplied session

Transcript line references below refer to the attached `Pasted text(6).txt`.
That private attachment is not copied into the repository. Historical numbers
are retained as reported observations, not independently reproduced measurements.

| Issue | Supported finding | Disposition |
| --- | --- | --- |
| Missing latest implementation | The state file named local `5c38309`; the original pushed source did not include it. The user then supplied the complete `9259a4c` export. | Preserve and reconstruct the actual 14-patch export, including its correction, before adding repairs. |
| Camera pose blamed for shredding/wobble | Lines 201–213 claimed the cause was fixed; lines 268–278 retracted that diagnosis after the iguana remained corrupted. Camera-match admission is not proof of correct motion. The bundled analytical provider does not feed pose fields into its interpolation core. | Preserve valid camera information for compatible providers, withdraw the causal claim and validate actual depth/motion/color contracts. |
| UI disappearing or becoming stale | Exported code marks the UI capture ready before replay completes, substitutes HUD-less color before UI registration is known to succeed, and retains the source only with a host list in some fallback paths. | Repair capture completion, registration/fallback and provider ownership together; add fault and sequencing tests. |
| Unproven frame identity | Lines 254–265 infer generated frames from visual damage and assumed alternating screen captures. DXCam sampling and duplicates do not establish provider frame identity. | Use provider diagnostic markers or a verified present trace; do not grade a frame as generated because it looks broken. |
| Desktop capture | The r58 capture at line 19 recorded the desktop. The external `capture.py` is not part of this fork. | Reject it as game evidence. No claim that the unavailable external script was repaired. |
| Letterbox rectangle | A smaller rectangle is valid when it represents the actual upscaler output composited into a larger backbuffer. Cropping full-frame output without corresponding depth/motion remapping violates the API mapping. | Validate dimensions and reset observation history; do not infer geometry from dark pixels alone. |
| Claimed lazy-back speedup | The roughly 34 FPS result did not repeat; the later scene reported about 18.8 FPS. No matched route established a gain. | New comparison guard checks saved scene, settings, launch, cache/warm counters and exact evidence bytes, and retains rejected measurements. |
| Own-shadow echo theory | Lines 639–691 correct the claim: own-shadow landing already merges the held bytes. Physical aliases still incur separate publication/refresh work. | Fix actual alias invalidation and eligible alias refresh; do not reimplement the existing own-shadow shortcut. |
| Broad alias invalidation | A 4 KiB landing previously widened invalidation to the entire 64 KiB alias block; the bounded alias enumerator could omit a large fanout. Mixed alias producers could stamp held bytes current despite missing another producer's contribution. | Exact mask propagation through the uncapped physical view table; refuse the incomplete held-source shortcut. |
| M1 described as progress | Lines 1618–1636 were design and inspection. The later `2eb12e8` export supplies actual M1 code and a reported local r64 result. | Preserve the newer implementation, but isolate it: an exact-body counterexample demonstrates CPU-byte corruption, and shared-resource ownership is incomplete. |
| GPU timing called translation overhead | r61 reports 36.2 ms card-list time, 23.1 ms CPU wait, 32.7 ms relay copyback and 13.0 ms prep. These have overlapping intervals and attribution boundaries. | Do not add them or call the 36.2 ms pure translation cost. Attribute shader, copy, barrier and idle work with a GPU trace. |
| 27 FPS ceiling | 1000 / 36.2 is a conditional rate for an unchanged serialized workload. It is not an observed ceiling for a different architecture. | Keep 60 rendered FPS as the objective; require critical-path evidence rather than a ceiling inferred from overlapping counters. |
| FSR feature assumptions | `fsr4` in a CLI is a requested selector. ML upscaling and ML frame generation have separate provider/hardware support. | Read actual provider/version/capability logs. The source does not justify forcing RX 7000 to legacy upscaling merely because ML FG support differs. |
| Wrong binary after custom build | Lines 598–606 describe an external build helper copying an old target path. That script is not in the repository. | Build this candidate using the tracked preparation/build scripts and embed exact source, ordered patches, tree and executable hashes. Do not claim the external helper was patched. |
| Early cutscene-skip hang | A compute dispatch was reported not to finish, but no exact failing shader/resource/state trace is available here. | Remains open. Neither a save workaround nor a passing CPU test proves a hang fix. |
| Stale instructions/state | The state still claimed camera causality and deferred work that had already been exported. The 12-hour stop remained after the user removed it. | Correct current state and continuation directions; preserve the historical observations and proposals as history. |
| Latest Windows build stopped | Run `47898794825` failed because Git converted an immutable R5 report's line endings on Windows before its byte-hash check. | Preserve original receipt bytes with a scoped `-text` attribute and test an actual CRLF checkout. Keep the strict integrity gate. |

## Frame-generation and HUD repair

The repair makes the UI path transactional. A capture becomes eligible only
after its replay completes into a valid render target. FSR must accept that
specific UI resource before the original presented image is replaced by its
HUD-less counterpart. Registration failure keeps the original composite.
Failure to clear a stale provider binding blocks that present and retains the
owners instead of presenting with a dangling or mismatched interface.

The source resource has ownership independent of whether interpolation is
admitted for that frame. Retirement follows the provider's internal buffering
contract. Submitted writes are journaled in actual submission order, including
draw, mesh, clear, copy, resolve and UAV writes. A later write invalidates the
earlier capture. Reset clears recording metadata; closed-list resubmission
retains it. Tracking is not limited to the four recent displayed targets.

A second hazard survives ordinary reference counting: rerunning a closed list
can overwrite its recorded depth, motion or HUD snapshot while a provider still
reads it. The replay guard drains the actual owning work and provider use before
those recorded copies execute again. Holding an `Arc` alone cannot make mutable
GPU contents immutable. Waits are ordered outside the provider locks, and failed
handoffs take the existing host-error path rather than dropping title work.

HUD capture also now restores the target to `RENDER_TARGET` immediately after
its copy. Previously the target could remain in `COPY_SOURCE` when cached
bindings made `prepare()` skip its normal transition. The next original title
draw could therefore execute with the wrong resource state, with or without
separate UI replay enabled.

Replay is restricted to the two known pure interface-composite shaders and
rejects draws with unsupported side effects. Geometry admission checks the
actual output dimensions. Invalidation resets held letterbox observations;
dark pixel rows alone cannot establish a valid depth/motion remapping. The
mirror-fill heuristic is not applied on top of an explicit UI layer.

**Host overlays are a deliberate fallback.** When the FPS line, menu or panel is
visible, the original composite is preserved and the existing SDK difference
path is used. Clearing rectangular holes in the title UI is not valid for
transparent host overlays, and a full-screen menu rectangle can erase all title
UI. The newer M1 overlay patch is preserved but not activated. The FPS line is
on by default; set `LEILA_FPS_LINE=0` and close host overlays to exercise separate
UI composition. This work repairs specific correctness defects; it does not
establish that default HUD artifacts or every generated-frame defect are cured.
For a direct `leila play` launch, pass this as `--set LEILA_FPS_LINE=0`;
the play command deliberately clears inherited experimental environment settings.

The latest other-session checkpoint, `db39006`, reports active UI registration,
no AMD checker violations and the user's confirmation that hat ghosting improved
on r63. It also reports that the Chapter card is drawn into the scene rather
than the identified interface composite. Those observations are preserved as
reported evidence of the preceding build; they are not a visual acceptance run
of this new candidate, and an input checker alone cannot certify image quality.

## Memory publication repair

`watch::landing_publication::Plan` projects the actual 16-bit set of written
4 KiB subpages through each 64 KiB physical alias. It propagates only original
sources, so aliases cannot recursively widen a mask. The production
`inplace::visit_other_view_blocks` retains both source and destination under the
physical view-table lock and has no `MANY_VIEWS` cutoff. Journal, descriptor and
write-epoch publication use the same exact ranges after that lock is released.

When two virtual sources write different subpages of the same physical block,
neither source's private held copy is automatically assumed to include the
other producer. The existing full refresh remains the fallback. This is a
correctness change as well as an opportunity to avoid unnecessary refresh work.

The six tests include all 65,535 nonempty masks, duplicate/unsorted input,
128-way fanout, mixed origins and a separate randomized per-page oracle. Native
integration tests exercise the actual watch journal. Telemetry reports published
subpage coverage, not measured avoided PCIe bytes. Refresh savings depend on the
existing `LEILA_PAGE_PARTS` path and later consumers; the counter alone proves no
transfer reduction or frame-time improvement.

A preexisting boundary remains between releasing the mapping read guard in
`land::piece_at` and discovering current aliases in deferred `Notes::flush`.
The exact mask fix is not a proof of general remap-safe GPU forwarding. Any
new fast path must independently reject changed mapping generations and CPU
writes and preserve the ordinary path when identity cannot be established.

## Opt-in completed-landing snapshots

`LEILA_ALIAS_SNAPSHOTS=1` connects the actual `land::piece` merge, deferred watch
publication and `Shadow::copy_stale` refresh to a bounded cache of owned CPU
snapshots. The cache key includes the physical section, allocation generation
and byte offset. Only complete 4 KiB merged pages with exact predecessor and
current publication stamps are eligible. Replaying those immutable bytes can
avoid a later alias read/compare against guarded title memory.

CPU writes, remaps, incomplete captures, competing producers, uninitialized
held copies, unsupported shadow modes, alias fanout above the cache limit and
eviction all use the existing refresh path. A small replay gate excludes an
unpublished landing batch and prevents a new mutator entering during the owned
copy; it is never held across a GPU wait. Acquired snapshot leases survive cache
eviction. Payload capacity is 4,096 pages, at most 16 MiB, with 256 cached blocks.

The experiment remains off by default because capture costs a copy/allocation,
and replay dirties complete 4 KiB pages, potentially increasing upload coverage
relative to a word-level diff. It keeps GPU completion waits and upload ownership
intact. Counters distinguish captured bytes, replayed dirty coverage and live
storage; none is labeled saved GPU transfer time. Seven portable cache tests
include a real concurrent mutation/replay exclusion case. Four required native
tests exercise the production merge/publication/refresh adapters with the option
explicitly enabled, including partial writes, CPU changes and remapped generations.

For title execution through `leila play`, opt in with the existing explicit
`--set LEILA_ALIAS_SNAPSHOTS=1` argument; use `--set LEILA_ALIAS_SNAPSHOTS=0` for
the control. Setting only the parent shell's environment is insufficient because
`play` clears unkept switches, and the performance runner also clears inherited
`LEILA_*` values. A custom experiment must pass the explicit setting through the
recorded launch arguments and verify eligible capture/replay counters. The
tracked performance GUI has no new snapshot toggle in this change.

## Why a shared allocation is not automatically a shared-memory solution

The relevant dependency is producer GPU work → completed landing → CPU memory
publication → alias refresh/upload → consuming GPU work. Removing repeated
alias materialization is useful, but removing the GPU completion dependency
requires a different ownership contract. Copying from a mutable producer later
can race its next write. Two D3D12 resources placed over the same heap require
the API's aliasing and data-inheritance rules; tile mappings alone do not make
arbitrary simultaneous resource use legal.

The target GPU's memory capacity makes retained immutable representations worth
investigating. It does not remove mapping generation, layout, resource-state,
CPU partial-write and queue-completion obligations. The newly exported M1 code
does not meet those obligations: it discards allocation generation, bypasses
sibling mirror locks and allocation admission, and creates overlapping reserved
buffers without integrating their alias activation. A deterministic exact-body
counterexample overwrites a sibling's newer byte `0x91` with stale `0x19` outside
the completed GPU delta. The full export and reproducer remain available in the
repository; see [the detailed review](m1-candidate-memory-review.md).

## Measurement and comparison

`performance-kit/compare-runs.py` consumes the existing kit's retained
`manifest.json`, `analysis.json` and `engine-frames.snapshot.csv`. It verifies the
snapshot against both recorded hashes, rejects missing integrity and warm-cache
counters, requires completed runs, checks the requested and actual launch,
and compares machine/driver/SDK, save/scene/profile and settings identities.

An intentional implementation A/B control can be declared explicitly with
`--changed-control LEILA_NAME`; both actual values must exist and differ.
Rendering, upscaling, ray tracing, FG and evidence controls cannot use that
exception. Rejected comparisons retain raw metrics and reasons. Accepted
metadata means the recorded comparison protocol matches; it does not prove
equivalent images, unique rendered FPS, physical display cadence or 60 FPS.

`Analyze-LeilaRun.ps1` hashes the input before and after processing and records
the bytes it actually analyzed. If the input changed, it refuses publication and
keeps earlier reports. The comparison guard has 24 adversarial tests, including
its real CLI, stale inputs, missing data, dropped work and controlled A/B changes.

The r61 historical baseline is 20.02 title FPS, mean 49.9 ms, p50 53.1 ms,
p95 83.5 ms and p99 90.6 ms. A 60 rendered-FPS target requires a sustained
16.67 ms interval. No result in this repair session establishes that reduction.

The newer reported RGP frame is 44.96 ms with 48.99% GPU idle and a CPU-bound
label. It also reports 3,527 application barriers, 829 graphics command buffers
and 62 graphics submissions. Those observations direct the next investigation
toward CPU/queue dependencies and translated barriers; they do not substantiate
the earlier claim of a fixed 36 ms pure-GPU ceiling. The 204 MB capture remains
on the target machine and was not independently replayed here. Summed barrier
durations overlap and cannot be subtracted as an attainable whole-frame saving.

The preserved `rgp_queues.py` now computes a queue window using the maximum
interval end, so nested intervals cannot produce a negative idle time. It no
longer prints the withdrawn CPU-to-GPU lag estimate: the clock mapping was not
validated. A synthetic RDF fixture exercises those two defects without claiming
validation of every capture format or the unavailable target capture.

That checkpoint also proposes relay/main-queue serialization as a contributor.
Source inspection confirms that the non-copy-queue path places its readback
behind already enqueued work. However, `ahead = line().target` is fetch-history
metadata, not the fence wait target; changing that variable is not a scheduling
repair. The exact-relay cap waits for the count to fall below its limit, rather
than necessarily draining all work. That count includes CPU landing completion.
The AMD launcher override predates this session. The [relay review](relay-critical-path-review.md)
explains the mutable-source race and the producer-owned capture needed before
changing that default; matched traces must still establish its critical-path cost.

For a developer A/B build against the actual pre-repair export, use
`scripts/build-performance.ps1 -Variant Both -BaselinePatchCount 120`.
The baseline tree is verified as `dd7f5f6a3307f21f84356aa2a3a331c06c1040e4`,
and the candidate uses every recipe entry. Without that explicit parameter,
the historical `Baseline` selection still means the original 20-patch base;
it must not be reported as the immediate pre-repair control. Both variants use
the same compiler options and get independent binary/tree/patch metadata.

## Native validation contract

The normal Windows workflow retains every previous gate and adds the R6
manifest in this directory. The runner lists each selector, requires the exact
expected count, executes it and rejects ignored tests, missing setup and
unavailable required fixtures. A receipt must match the exact fork source commit.
The launcher package includes both R5 and R6 receipts and their SHA-256 values.
R6 now requires 40 tests across eleven selectors, including two assertions of
the running unit-test EXE's Agility exports and the explicit WARP path guard.
The four opt-in snapshot tests use explicit `--ignored` selection and a recorded
`LEILA_ALIAS_SNAPSHOTS=1` requirement; they must execute with four passes and zero
ignored results. A missing environment or silently skipped fixture fails the gate.

The R5 receipt directory is marked `-text` in `.gitattributes`. This preserves
its original bytes on Windows rather than weakening any locked hash. The
regression creates a real Git checkout with `core.eol=crlf`: the old attributes
change the receipt bytes, while the corrected attributes retain them exactly.

The [first Windows attempt](https://github.com/machi47/Leila-personal-fork/actions/runs/47974323350)
at `98be81f6350aee2db4b591b04fe079edb9fe833d` confirmed all immutable inputs and
completed 49 of 68 required R5 tests. The next descriptor selector reached the
shared Host's SM 6.6 capability check and exited because inbox WARP reported
SM 6.2. Its ownership assertions did not execute. R6 execution and candidate
packaging were never reached; the [retained receipt](windows-first-attempt/attempt.json)
states those boundaries. The shared Host also makes SM 6.6 a prerequisite for
the new capture/state/pixel test, even though that test does not dispatch a
translated shader; the earlier narrower prerequisite claim was incorrect.

Patch 0125 supplies a process-lifetime, thread-safe full-path WARP loader and
opt-in unit-test Agility exports. CI separately acquires Microsoft WARP 1.0.23
and the existing Agility 1.614.1 pin, verifies archive and DLL hashes plus
Microsoft signatures, and deploys the matching Core/SDKLayers beside each
Cargo-reported test executable. The WARP DLL stays in a separate directory.
Explicit selection errors and conflicting already loaded DLLs fail; no fallback
or reduced capability requirement substitutes for the requested runtime.
The installation receipt reports zero loaded runtimes and zero executed tests:
only the later native run can establish successful device creation and assertions.

Run `47978722626` verified runtime installation and all 29 Windows deployment
checks, then completed native core tests and linked/executed the GPU harness.
Its existing shader-cache coverage assertion caught the new `LEILA_WARP_DLL`
missing from the environment inventory. Patch 0126 adds exactly that name to
the existing `NOT_TRANSLATION` list alongside `LEILA_WARP`: it selects a runtime
path; actual host settings and native-half identity remain in the translation
key. Both scanner and assertions are unchanged. The exact test, using the real
build-script scanner's 97 discovered names, failed before the addition and passed
after it. See [the follow-up check](cache-inventory-followup.json) and
[second attempt](windows-second-attempt/attempt.json). R5/R6 and actual WARP device
qualification were not reached in that run.

Linux checks use the Windows MSVC Rust target with `blake3/pure` and a mimalloc
link/build override because this host lacks MSVC C/ASM tools. They validate Rust
production and test types; they do not execute Windows code. Native CI uses the
ordinary production configuration without those overrides. Software WARP, if
available, is separate from actual Radeon/title qualification.

## Completed native validation of the 126-patch engine

Run [47979993372](https://github.com/machi47/Leila-personal-fork/actions/runs/47979993372)
executed source `9956ae7b049e45201b2bcc1770ac62b237eda7cc`, engine tree
`56433a1a322db0cbda58a2be68429495e4bf24b9`. Its downloaded artifacts were checked
against GitHub's archive SHA-256 values and the receipts' runtime-installation
hashes. The retained files preserve their original bytes.

| Native gate | Observed result |
| --- | --- |
| Inherited R5 ownership/semantic gates | 68 passed across 59 selectors; zero failed or ignored |
| R6 repairs and runtime bootstrap | 40 passed across eleven selectors; zero failed or ignored |
| Opt-in production snapshot adapters | All four explicitly selected tests passed |
| Actual capture/state/pixel oracle | Passed after the log confirmed the pinned WARP image was loaded |
| Unit-test Agility ABI | Both running test EXEs exported SDK 614 and the expected runtime path |
| Shader Model 6.6 and DXIL preflight | Passed |
| Shader/texture replay | All four required tests passed, including shared bounds, exact normalized loads, wide MAD and RGBA/BC7 readback |

The raw installation receipt records valid Microsoft signatures for WARP,
D3D12Core and SDKLayers. This is actual Windows software-adapter execution.
Radeon image quality, title progression, the cutscene-skip hang and measured
frame-time improvement remain unqualified. Candidate build/qualification status
and artifact hashes are recorded in [the verification receipt](windows-native-126/verification.json),
alongside the original R5/R6 and replay receipts and transcripts.

The full optimized main engine, diagnostics helper and launcher completed.
The independent qualification job `147203767332` passed all 26 promotion
regressions and verified the actual payload. The downloaded artifact ZIP
(`16132579731`) is 81,358,932 bytes, SHA-256
`9661fcf562fbcc5a2fc5525c977d49a5a223bc5c3be3755cc4f3b7afe9140903`.
Its GUI is 154,442,240 bytes, SHA-256
`b013b100cb59ca77389a0e496d872fa4fbedb8ee61875e23ec17649ff7e0a67e`.
All five packaged native evidence files match the earlier native artifacts
byte-for-byte. Local execution of the same payload qualifier also passed.

To address the earlier stale-binary concern at the packaged-byte level, a
read-only examination decoded the GUI's named embedded resource descriptors.
The actual main engine slice hashes to
`ace701453042e3273d3fce58e408a066d44a8fd784c9ea2c09829ec69d41f98f`;
the diagnostics helper hashes to
`0a7a9a9fd23c850ccfccc3b4c4945e4f048b839002ca97e5ff8d757829bd94ae`.
Their descriptor lengths also equal their valid PE file extents. Embedded
`performance-build.json` is identical to the downloaded build metadata, and
`engine.txt` agrees with both executable hashes and the translator key.
See [the embedded-payload check](windows-native-126/embedded-payload-verification.json).

The [completed job results](windows-native-126/workflow-results.json),
[qualification log](windows-native-126/payload-qualification-log.txt) and
[identified build-log excerpts](windows-native-126/selected-build-log.txt) are
retained. Publication was skipped by the repair branch's workflow condition.
The archive's original validation document remains its source-time snapshot;
these later report-only commits record completed evidence for the unchanged
implementation source `9956ae7`. Active control/build/analysis directions in
`engineering/R6-STATE.json` now point to tracked scripts; the other session's
external commands and old 84-patch control remain explicitly historical.

## Original save-file request

An available candidate is [Chapter 1 – Jason House.zip](https://raw.githubusercontent.com/isaac-btw/AmericasLauncher/8deba90a463d9b07321fd629a3d9e9fbbf51bc1e/saves/Chapter%201%20-%20Jason%20House.zip),
from the AmericasLauncher repository pinned to the commit above. The archive is
283,092 bytes, SHA-256
`1b36fc7855f8a4429cc8fbe0da952e5031c3bed8e61a2ad4ad4bfd30aaaf17d7`.
The ZIP CRC check passed, and its save container hierarchy matches Leila's
existing importer. Both readable autosave headers say `(自動儲存) 出門獵魚`,
approximately “(Autosave) Going out fishing.” This identifies the mission vicinity
beyond the filename, but not a completed-mission/free-roam flag or spawn location.
The exact state and game-version compatibility have not been verified by loading
it. See `checkpoint-source.json`.

Place the ZIP, still compressed, in the game folder's `Saves` directory, then
open the in-game F1 menu and choose `IMPORT SAVE (PICK FROM SAVES)`. Leila stages
the selected ZIP and restarts to apply it. The existing importer excludes the
incoming settings container, retains current settings and backs up existing
saves before replacement. Keep that backup and use a stable copy of the starter
save for repeatable tests. A save that bypasses the intro is a testing workaround,
not a repair for the intro hang.

For repeated performance-kit launches, also set **Source data folder** (the
`-SourceDataDirectory` parameter) to the populated Leila data root containing
the title directory `7952987A`. The runner copies this root into each new
run's isolated `data` directory and records `save-seed.json`. A blank or
unprogressed source therefore starts every run from that same early state;
importing into one isolated run does not update the source of the next run.
After verifying a desired checkpoint and exiting the game, preserve that
populated data root as the seed. The launcher's normal data root is
`<install directory>/data`; a completed isolated run also has a `data` root.
This describes the tracked performance runner; it does not establish the
effective paths of the other session's external launch helpers.

### The user's own Xbox Series S save

[Save Garage](https://github.com/NotHGM/save-garage) has an experimental Windows
Xbox-cloud download feature and a VIctory import-ZIP export. Save and quit on
the Xbox, let its save sync, then use the same account in the Windows Xbox app.
In Save Garage select **Xbox Series X|S**, check/select the account, and download
the saves. Keep its untouched timestamped backup, export a VIctory import ZIP,
and import that copy through Leila's existing F1 flow. No Xbox sign-in or save
download was performed in this session. Actual compatibility of that exported
save with the user's Leila/game version remains a load-time check.

## Primary technical references

- [AMD frame-generation API: input geometry, lifecycle, thread safety and UI resource lifetime](https://gpuopen.com/manuals/fsr_sdk/techniques/frame-interpolation-api/).
- [Bundled SDK v2.4.0 analytical provider, pinned source](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/blob/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX/framegeneration/fsr3/internal/ffx_provider_fsr3framegeneration.cpp): the PrepareV2 case constructs `FfxFrameInterpolationPrepareDescription` without pose fields. The near/far/FOV/scale fields are distinct and still matter.
- [AMD June 24, 2026 SDK 2.3 support announcement](https://gpuopen.com/learn/amd-fsr-sdk-2-3-blog/): RX 7000 ML upscaling support is separate from RX 9000 ML frame generation.
- [Microsoft D3D12 memory aliasing and data inheritance](https://learn.microsoft.com/en-us/windows/win32/direct3d12/memory-aliasing-and-data-inheritance).
- [Microsoft redistributable WARP loading and deployment requirements](https://devblogs.microsoft.com/directx/warp-is-now-redistributable-with-your-windows-applications/).
- [Microsoft Agility SDK exports and app-relative runtime setup](https://devblogs.microsoft.com/directx/gettingstarted-dx12agility/).
- [Leila upstream issue 37](https://github.com/tshadofr/Leila/issues/37): a user's save workaround for a coffee-shop crash, not proof of a runtime fix.

The source paths in this document refer to the resolved engine produced by the
recipe. The fork stores those changes as ordered patches so later sessions can
reconstruct the same executable inputs rather than relying on a local worktree.
