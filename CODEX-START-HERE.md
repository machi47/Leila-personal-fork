# Codex: start implementation here

> Current campaign (R6): read `engineering/R6-HARDWARE-RECONSTRUCTION.md` (spec) and `engineering/R6-STATE.json` (machine state) first; update the state at every checkpoint.

The session repair continues on `dev/r6-session-repair`, descended from
`db390069dee12070c1e0d9c99d62c08913c65ee9`. It preserves the complete 106-patch
baseline and the actual 14-patch export of engine head `9259a4c`, then appends
repairs. The later 18-patch M1 export and profiling tools are preserved too;
M1 remains isolated after concrete ownership and CPU-coherence failures. Read
`engineering/r6-session-audit/m1-candidate-memory-review.md` before activating it.
The authoritative continuation is the ordered, hashed recipe in
`performance-provenance.json`; do not substitute the older 84-patch experiment
or the unexported `5c38309` reference in historical notes. Read
`engineering/r6-session-audit/REPORT.md` for corrected causal claims, implemented
paths, validation and remaining hardware work. Both R5 and R6 native manifests
are required by the Windows candidate gate. This supersedes historical branch
and patch-count directions below for the active campaign.

## R5 integration handoff

For this campaign, start lane 10 from the exact committed
`parallel/r5/09-integration` handoff. The candidate has 106 ordered patches and
engine tree `68f04360a4098fe02b9b28afc3e352e18d2d1402`; all original 84 entries
and worker receipts are preserved. Read
`engineering/parallel-r5/delivery/09-integration/REPORT.md`, `inputs.lock.json`,
`integration-ledger.json`, `feature-matrix.json`, `native-tests.json` and
`test-results.json`. All eight incoming receipts were partial. Bounded repairs
and actual portable execution are recorded; native Windows execution remains
lane 10's gate. Do not infer production heap feeding or native-half activation
from the presence of reference/prototype/test code. The R5 native manifest adds
59 selectors covering 68 tests and reuses the compiled-once native harness;
all prior required gates remain. Publish only after independent qualification.

## Assignment

Continue the user's `machi47/Leila-personal-fork`, branch `performance/7900xt-4k`.
Target Ryzen 7 7800X3D / RX 7900 XT 20 GB / 64 GB RAM, Windows 11, Series X,
3840×2160 output, FSR Quality and Software RT. Work toward 60 rendered FPS and
separately measured 120 displayed FPS with 2× FG. Preserve the requested image
quality and do source work; measurements prioritize and validate the work.

## User delivery contract

The current published build is the **[84-patch GUI leila.exe](https://github.com/machi47/Leila-personal-fork/releases/download/performance-6e87875f4695/leila.exe)**,
source `6e87875f4695522371f07fb1288ed39900d00cf8`, release
[`performance-6e87875f4695`](https://github.com/machi47/Leila-personal-fork/releases/tag/performance-6e87875f4695).
Its native Windows CPU/DXIL gates and full GUI packaging passed. WARP SM 6.6
replay was unavailable; Radeon/game performance and cutscene-crash repair are
still unverified.

The user wants a downloadable **GUI `leila.exe`**, opened under the same Windows
account against the existing installation and game folder. Do not make a
terminal, Codex session, compiler, manual capture control or token part of normal
use. The EXE bundles the runtime and analysis helper; Play installs their updates.
It does not require another game unpack or rebuild.

The saved configuration is `%APPDATA%\Leila\config.json`; the default installation
is `%LOCALAPPDATA%\Leila`, and a saved custom path is reused. Preserve its cache
and game data. Normal shader preparation follows translator identity. A changed
translator causes automatic compatible preparation. Round 4 includes shader-analysis
changes, so compatible preparation may run after this update. Do not promise that
the new translator reuses an older shader cache unchanged. This is automatic
shader preparation, not another manual game unpack or rebuild.

Normal Play requests its first background ZIP after **15 minutes**, then about
every 15 minutes while playing, plus a separate final ZIP after exit and local
analysis. Each finished ZIP is capped at **448 MiB**. Show diagnostics must stay
usable during gameplay; a later publication failure must preserve the previous
file. Live publication keeps the active session/process ownership intact, marks
concurrent stream excerpts partial and admits only completed raw evidence groups.
It does not run GPU replay or trigger another intrusive GPU snapshot every
15 minutes. Retain the latest two live ZIPs per session, at most 16 across
sessions, alongside eight completed final sessions.

The release workflow and implemented source are distinct from an available
validated binary. Check `VALIDATION.md` and the matching release metadata before
giving the user a download; do not substitute an older artifact or claim a
pending native build passed. Developer build commands below are for maintaining
the fork, not steps the user must perform to collect evidence.

Read these current records before editing:

1. `performance-provenance.json` and `VALIDATION.md`: authoritative patch/tree
   identity, executed tests, Windows checks and release status.
2. `engineering/SPACE-CHECKLIST-CROSSWALK.md`: all **109 historical items**,
   including duplicates, incomplete implementations and native gates.
3. `engineering/IMPLEMENTATION-ROUND-2.md`: the formal ticket matrix;
   `engineering/IMPLEMENTATION-ROUND-3.md`: actual phase-four work removal,
   activation, sparse/dense measurements and native gates;
   `engineering/NEXT-OPTIMIZATIONS.md`: **32 tracked source-grounded proposals**,
   including the exact implemented subsets of N09, N14, N16 and N25.
4. `WINDOWS-PERFORMANCE-HANDOFF.md`: contracts, source entry points, build and
   measurement protocol. Read the relevant phase-two/phase-three/phase-four reports
   under `engineering/`, also retained in resolved-engine `docs/`.
5. `engineering/IMPLEMENTATION-ROUND-4.md`: default-active generation-qualified
   physical aliases, pending-stream cancellation, scatter-decode retention,
   shader-analysis algorithm changes and bounded first-use pipeline retention.
   The detailed reports and raw component evidence are linked there. Complete
   producer-announced heap feeding remains unported.
6. [CNF/Larp source comparison](engineering/CNF-LARP-COMPARISON.md): pinned
   prior-art differences, existing overlap and next experiments. This audit does
   not import another runtime or transfer its reported FPS results to this fork.

`ASYNC-FG-DESIGN.md` preserves the original design and baseline source audit. Its
historical assertions that async flags/ownership/fixtures are absent are
superseded by the implemented source. Do not reimplement work already integrated.

## Developer workflow: establish the exact source and executable

Inspect status and preserve unrelated changes. The upstream input is
`82424d15e4933df258169c953ff1a9598ddd549a`; the original baseline comprises 20
patches. The candidate is every additional ordered, hash-checked manifest entry.
Do not hard-code a candidate patch count or build only `engine/base-d`.

On Windows, `scripts/build-auto-capture.ps1` builds the full updated launcher and
embeds the manifest's engine and helper. Normal Play then publishes bounded live
and final reports without further user setup. For isolated engine A/B work,
`scripts/build-performance.ps1 -Variant Both` retains separate baseline/candidate
sources, binaries, logs and manifests. A changed GitHub source tree does not
change the user's installed executable.

A historical 63-patch checkpoint at `c2f676199699e8de675e6bb809adc9f9bc8d6c93`
completed native Windows CPU/DXIL tests and full release packaging:
[run 47716049524](https://github.com/machi47/Leila-personal-fork/actions/runs/47716049524),
[artifact 16016428745](https://github.com/machi47/Leila-personal-fork/actions/runs/47716049524/artifacts/16016428745).
WARP GPU replay was explicitly unavailable, not passed. No Radeon/title test or
measured FPS gain follows from that result.

The current source adds [automatic workload evidence](engineering/AUTOMATIC-WORKLOAD-EVIDENCE.md):
actual original/host shader payloads, bounded raw resource/command capture,
readable exact operands, a separate local analysis helper, background 15-minute
ZIPs and a final exit ZIP, each capped at 448 MiB. Each attachment contains the
retained payloads and explicitly reports missing coverage. This is separate from
ordinary shader compilation/preload.
Read `VALIDATION.md` for the new collector's exact native result. Initial capture
selection is elapsed-time based, not adaptive hotspot selection; capture
instrumentation makes the live session ineligible for FPS acceptance. Do not
promote structurally incomplete or output-divergent replay into a performance claim.

The earlier published 76-patch checkpoint is source
`0686ce042d347970a7163e0a883ec15570f579fd`, release `performance-0686ce042d34`.
The current 84-patch release adds the eight Round 4 patches and has its own
successful [Windows run 47823385354](https://github.com/machi47/Leila-personal-fork/actions/runs/47823385354).
Its exact source is `6e87875f4695522371f07fb1288ed39900d00cf8`; its prepared engine
tree is `b0823df7f44df05c771124b520a733542162b979`. Native acceptance and GUI hash
are recorded in `VALIDATION.md` and the matching candidate/release metadata.
The 76-patch binary remains history and does not contain the Round 4 changes.

## Preserve the integrated work

| Area | Implemented scope | Remaining boundary |
| --- | --- | --- |
| Texture/memory | Atomic 4 KiB journal projection, cached immutable geometry, controlled row-band source copy/CPU detile/frozen GPU uploads, local mapping history, sparse shadow refresh/dependency ranges, CPU-only prelude parallelism, reusable adjacent-readback plans and exact placed-view coverage. Round 4 adds generation-qualified physical aliases, replacement-safe views, inline single-alias page entries and streaming-write alias visits without per-page temporary vectors. | Native row/readback acceptance, incremental GPU detile, direct frozen detile, first-CPU-consumer readback deferral, general GPU-version forwarding, wider selective-upload eligibility and the full CNF producer-announced GPU heap feed remain open. |
| Shader/compilation | Exact integer/BVH address lowering, shared bounds reads, word MAD/normalized scan lowering, retained immutable source digests/classification, shorter registry lock scope, bounded saturated-cache sweeps, immutable XOR plans, panic-safe modes and full-key shader/PSO sharing/scheduling. Round 4 adds immutable wave/workgroup fact reuse, scheduled changing control-flow facts, set-backed shader-support checks and bounded ready first-use pipeline retention. | Native phase-four replay, N01 live-range shortening, native-half chains, new wave32 promotion, faithful complete hardware RT, driver ISA/spill analysis and route-demand scheduling remain open. |
| FSR | API serialization, bounded actual input owners, safe retirement, matched HUD/color association, erased-list rejection, default-off async flags, native fixture, explicit SR outcomes/history resets and observed provider/status labels. | Actual provider/image/overlap tests remain open. Pre-provider spatial fallback is owned; arbitrary failure after the provider may mutate state has no proven rollback. |
| Runtime/storage | Immutable HLE lookup, initialized scratch reuse, RAII live capacity accounting, separate opt-in staging reservations/decode replay and exact success/conservative failure write notices. Round 4 adds exact tag/mask cancellation of pending reads, successful scatter-decode scratch retention across remaps, bounded optional fitting-request bypass and reuse of page-list storage during waits. | General hot-shim replacement, shared CPU admission, completion-driven file I/O and complete codec/native-workspace budgeting remain open. |
| Descriptors/settings | Same-frame synchronous late writes to direct read-only buffer SRVs retain owners and refresh before preparation; F1 preserves external exclusions and saved controls across restart. | Background raw writes, UAV/CBV cases, arbitrary cross-frame list reuse and native settings/descriptor tests remain open. |
| Modifications | Exact-build manifests, transactional non-executable data edits, declared DLL/shader payload contracts and read-only equal-length outer-file overlays. | No optimized title shader, arbitrary instruction detour, RPF9 internal-resource layer or host-ready immutable-asset cache is supplied. |
| Evidence | 119-column bounded frame recording, independent phases/process samples, producer-fence sampled GPU retirement, close/empty-recovery counters, original/host shader bytes, exact workload operands/resources, guarded post-run analysis, nonterminal 15-minute ZIPs and a separate exit/recovery ZIP, each capped at 448 MiB. | No actual game trace, repaired cutscene crash, measured capture overhead or 60/120 result is established. |

The main launcher and capture kit expose independent default-off texture,
readback-join and async-FG experiments. `-TextureDirtyMips` in the kit selects all
six texture feature flags, including `LEILA_TEXTURE_ROW_BANDS`, plus `LEILA_RANGE_LOCK=1` and
`LEILA_PRELUDE_UPLOADS=1`; the parent flag alone is not the complete bundle.
The main launcher also exposes the separate default-off DirectStorage live
reservation and decode-replay options. Record actual switches and compare an
isolated path off/on before combining experiments.
The phase-four shader, sparse-shadow and compiler/source improvements use the
ordinary paths by default. Shader lowering retains independent restoration
switches; do not confuse those changes with the controlled texture/readback
experiments. Round 3 lists exact activation and conservative fallbacks.
The Round 4 memory, shader-analysis, pending-cancellation, eligible scratch-reuse
and pipeline-retention changes also operate through their normal paths. Its
optional fitting-request bypass keeps the existing scheduler switch. See the
[Round 4 mechanism report](engineering/IMPLEMENTATION-ROUND-4.md) before changing
any of these ownership, coverage or pressure-release contracts.

## First developer working session

1. Build or identify the correct current candidate and retain the baseline.
   Run focused semantic/concurrency checks; require actual Windows DXIL/device
   completion where the test needs it. Do not count a compiled GPU test as run.
2. Reproduce the cutscene transition using normal Play and the same source save.
   Retrieve a live ZIP while the game remains running, or the final exit ZIP.
   Correlate phase/thread/frame identity, child exit,
   provider errors and available crash/device-removal evidence. A phase snapshot
   is not a native call stack, and an engine-rendered cutscene need not activate
   the movie-plane detector.
3. Record matched `DiagnosticUncapped`/`DiagnosticUncappedFG` routes, then capped
   pacing runs. Keep explicit Software RT, Series X/4K/Quality, actual provider
   and render/output dimensions. Warm each variant's cache. Keep slow intervals,
   loss and dropped/erased work; old RT-Off captures are different workloads.
4. Select an outstanding row from the full crosswalk or a numbered proposal from
   `NEXT-OPTIMIZATIONS.md`. Implement a bounded mechanism with a discriminating
   test and exact fallback. Missing target captures do not block sound dataflow,
   ownership or contract fixes, but do block a measured FPS claim.
5. Split independent source ownership among agents; coordinate shared `host.rs`,
   pipeline, descriptor and presentation integration points. Integrate coherent
   changes into one manifest-driven candidate and rerun only necessary gates.

## Evidence and interpretation

The versioned validation record retains the earlier 34 FSR/settings/SR checks,
22 recorder checks, four interval-index checks, 11 DirectStorage checks and five
descriptor-handshake checks with their exact commands. Round 3 evidence includes 110
formats tests, 25 pipeline tests, 361 shader tests, 27 texture/journal/upload/
readback helper tests, 10 sparse-range tests and 864 kit checks; explicit ignored
and filtered cases are recorded in Round 3 and `VALIDATION.md`. The current
84-patch native run also passed the Round 4 alias/guard concurrency, DirectStorage,
shader-analysis and pipeline-retention gates. Use its exact Windows run and
matching validation records rather than combining counts from different source
versions. Native provider/gameplay acceptance remains separate.

The earlier dirty-mip CPU experiment measured **2.139248→0.580288 ms** for a tail
write on a shared Linux EPYC host. Both paths copied the same whole source;
the all-dirty case was about **4.4% slower**. This predates selective source
copying and immutable uploads. It is historical evidence of one removed CPU
cost, not a current candidate benchmark or a predicted Radeon FPS increase.
Synthetic shader IR reductions likewise need driver and GPU evidence.

Read `engineering/SCREENSHOT-PRIORITIES.md`: the supplied Software-RT screenshots
support investigating dependency/readback work, faithful traversal/shader work
and memory duplication. The old GPU BUSY value is a queue-empty estimate, now
labeled GPU QUEUE EST. It overlaps CPU waits; the allocation-band RT means render
targets. Bounded GPU samples are not a calibrated, exclusive whole-frame budget.
The FG HUD labels target 2x instead of inventing displayed FPS.

## Contracts that must survive optimization

- Replace ordering/visibility before removing a wait. Failed registration,
  device removal or an unverified wake is not successful completion.
- Retain actual immutable FSR/texture contents until their consumer finishes;
  COM references alone do not prevent overwrite. Preserve quarantine on failure.
- Require initialization, mapping generation and coverage for partial work;
  first use, remap and ambiguity retain conservative fallback.
- Never label incomplete PSOs ready or erased/dropped commands as equivalent
  faster rendering. The report must invalidate that comparison without deleting
  the measured intervals.
- Keep exact float/lane/traversal semantics; no unproven FP16, wave32, fast math
  or synthesized RT misses may masquerade as an equivalent optimization.
- Distinguish host presents, title updates, interpolation dispatch and physical
  display. A configured multiplier does not measure generated frames.
- Key game edits and replacements to exact builds/contracts, preserve originals
  and reject mismatch. RAGE prior art supplies hypotheses, not verified layouts.

## Deliverable for each session

Produce the implementation, focused tests, reproducible source/binary/provider
identities, explicit incomplete scope and updated crosswalk/validation. Keep a
baseline and independent experiment controls. Continue authorized work to a
reviewable result. If a required input is inaccessible, name the precise missing
item and finish useful work that does not depend on it. A validated 60-real /
120-displayed result remains the goal; generating more code does not prove it.
For user delivery, complete the matching native build/release gates and provide
the single packaged GUI EXE. The user should be able to press Play and obtain
periodic and final reports without running these developer workflows.
