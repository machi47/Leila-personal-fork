# Marina gameplay crash: second personal-build report

## Finding and scope

The second report confirms another GPU hang followed by device removal, this
time during sustained gameplay. The user reports completing the first Donnie
mission, landing the plane, and freezing while bringing it into the marina.
The report does not timestamp that mission event or identify the GPU command
that stopped. The failure therefore needs investigation beyond the introductory
cutscene skip; a common underlying defect is possible but unproved.

This is a sanitized analysis. The private ZIPs, raw logs, game files, shader
payloads, process addresses and account paths are not committed here. Evidence
references identify filenames and line numbers **inside the supplied archives**.
`M` denotes the marina report and `S` the earlier skip report. Times are UTC
on December 7, 2026; America/Denver local time is seven hours earlier.

## Evidence and build identity

| Archive | Bytes | SHA-256 |
|---|---:|---|
| M: `session-000001a25176e3a2-00001ae8-00000001.zip` | 300,387 | `314959572ee4dfbcb085d14fa357d54f1aea274b04a881b6bb1f4bf648029ecf` |
| S: `session-000001a25165f3b1-00001ae8-00000000.zip` | 481,506 | `7f2aa64a1618084c33503262f772c45610166059749b6e0237828b8ac05c015a` |

The hashes above were computed directly from the supplied ZIP bytes. Both
reports have identical build manifests, engine and launcher identities, command
arguments, saved settings, and display-driver records. This is a second run of
the same release, not validation of the later capture correction.

| Identity | Value |
|---|---|
| Source commit | `6e87875f4695522371f07fb1288ed39900d00cf8` |
| Build | Release, clean source, 84 listed source patches; built `2026-12-07T13:17:58.0100580Z` |
| Launcher SHA-256 | `d5c52b31b1bac12ff3f41530b3e301b8456d0ad036a69f23f9e83d7ace4657ed` |
| Runtime SHA-256 | `8ce7639b043fd5e29a51f73e2680ac5ef3cfbf854d9a5cd762db1fa40aa0631b` |
| Translator key | `cc1da8e75a703e91d72db55b51a71f00176a2f63ae7023bc4fa4aae6487c45d3` |

Identity evidence: M `metadata.json:88-96`, `:434-435`, `:455-460`,
`:592-597`; same fields compared against S.

## Actual profile matches the target

The hardware is the Ryzen 7 7800X3D and RX 7900 XT, with reported VRAM
20,421 MB and system RAM 61,088 MB, on Windows 11 build 26300. Saved choices
are Series X, 4K, custom graphics, FSR frame generation x2, asynchronous FSR
workloads off, ray tracing off, and no user frame cap. These match the fork's
Series X / 4K / FSR Quality target; no reduced-quality comparison was made.
M `metadata.json:563-573`, `:649-694`; repository `README.md:8`.

The `dlss=off` setting does **not** mean the title rendered natively at 4K.
Startup reports a 0.6666667 scene scale through the title's FidelityFX Quality
path, and the runtime records 2560 x 1440 input, 3840 x 2160 output, SR provider
4.1.2. M `stdout-000.log:2-7`, `stderr-000.log:176`. The startup request for
experimental FSR 4 frame generation is a request, not proof of an actual FG
provider version; that initialization record is absent from M's surviving tail.
S did record FG provider 3.1.6 (`stderr-002.log:2536`).

## Timeline and comparison

| UTC | Marina observation | Evidence |
|---|---|---|
| 17:04:35.830 | Game launch. | M `events.jsonl:2` |
| 17:23:03.541538 | Last cumulative FSR counter sample: 14,135 prepared, attempted and generated dispatches; zero reported generation failures; 39,360 host presents accepted. | M `stderr-000.log:163` |
| 17:23:04.420819 | Last frame-time window: 18 frames, median 54.7 ms, p95 80.7 ms, longest 81.9 ms; no frame above 100 ms in that window. | M `stderr-000.log:198-199` |
| 17:23:04.895316 | Latest FSR admission observation remains eligible, with one retained input slot; asynchronous workloads off. | M `stderr-000.log:255-256` |
| About 17:23:05.006 | Inferred start of the final interval between submissions, by subtracting 7,851.1 ms from the removal-context timestamp. This is not an input-event timestamp or a direct measurement of GPU stall onset. | M `stderr-000.log:264` |
| 17:23:05.278041 | Compiler-memory sample: zero compiles running; 4,388 started and 4,388 finished; no compilation pressure. | M `stderr-000.log:258` |
| 17:23:11.945810 | Periodic pipeline-library save finishes after the inferred submission stall. | M `stderr-000.log:261-262` |
| 17:23:12.857273 | Device lost before fence 410854. Removal reason `0x887A0006` / `DEVICE_HUNG`; last finished 410853, started 410873, with 20 submissions outstanding. | M `stderr-000.log:263-264` |
| 17:23:36.136 | Process exit, outward code `0x887A0005` / `DEVICE_REMOVED`. | M `events.jsonl:3`, `metadata.json:558-561` |

GPU removal occurred 18 minutes 37.027 seconds after launch; process exit was
19 minutes 0.306 seconds after launch. The new entry is the fourth record in
M `crashes.log:10-11`; its other three records are historical.

S ended with the same removal reason, before fence 62302, but its submitting
thread was preparing one list for 2,705.5 ms with three submissions reported
outstanding (`stderr-003.log:2316-2317`). It also captured an AMD compiler
exception at `amdxc64.dll+0xd9f1ac`, 18.585 seconds before that hang; the guard
omitted the pipeline (`stderr-002.log:2387`). That earlier exception is a real
lead, not proof of the cause of either GPU hang. No corresponding compiler
exception survives in M, and the final M compiler sample is idle. Missing early
and middle log ranges prevent claiming that the entire second run had no such
exception.

## Performance, memory and resource observations

The last frame window corresponds to roughly 18.3 frames per second at its
median interval. It is a short host-frame sample, not a complete-session FPS
measurement, a measured physical display rate, or evidence for 60 rendered /
120 displayed FPS. The matching present window accepted 18 attempts over
1.0157681 seconds without reported present failures. Completed GPU meter work
averaged 39.5 ms per frame in title lists and present copies; the submitting
thread also waited 23.9 ms per frame for GPU work. These timings overlap and
must not be added to derive a frame budget. M `stderr-000.log:198-199`,
`:207-210`, `:225-227`.

The final compiler-memory sample reports 37,856 MB private, 28,093 MB resident,
21,358 MB system memory free, and 224,202 MB commit headroom. The latest GPU
memory sample reports 15,924 MB local use against an 18,406 MB budget, plus
11,495 MB shared use. This is greater memory use than S's final samples, but
does not establish system-memory exhaustion or a failed allocation. Values
retain the runtime's MB labels; process, local GPU and shared GPU accounting
are different scopes. M `stderr-000.log:247`, `:258`; S
`stderr-003.log:1888`, `:2314`.

Texture admission pressure is real: at 17:23:01 the weighted texture-room
estimate was 15,815 MB against a 14,723 MB policy line, while the driver budget
was 18,404 MB. That policy threshold explains the frequent "no room" messages;
they do not mean the card's physical capacity was exhausted. There were 1,322
MB of live parked textures in 2,880 MB of shared blocks, plus separate shared
buffer and upload pools. The entire 11,495 MB shared total cannot be labeled
texture spill. M `stderr-003.log:1860-1863`, `:1869-1870`.

The remaining ownership and streaming observations do not localize a defect:

- Upload and heap ordering reported zero timeouts. The texture queue contained
  partially mapped and stale views, with counters describing their handling;
  these are not proof that invalid descriptors reached the GPU.
  M `stderr-003.log:1866-1868`.
- Direct-table stale-note count remained 39 through the retained tail, with
  zero ownership refusals. In the exact patched engine, `descriptor/host.rs`
  `late_table_copies` rejects notes when the current slot/key or buffer no
  longer matches; the counter is not a count of GPU faults.
  M `stderr-003.log:1669`, `stderr-000.log:187`.
- The last physical-view interval reports substantial page-backed reads and
  deferred views, but zero newly materialized native fault views and zero
  GPU-requested materializations. It does not prove that every mapping or
  alias lifetime was correct. M `stderr-000.log:260`.
- Pipeline-library removal context shows no active call and zero zero-filled
  mapped pages. The last save happened approximately seven seconds after the
  inferred submission stall. Its proximity to removal does not establish that
  saving caused the freeze. M `stderr-000.log:261-264`.

FSR repeatedly alternates eligible generation with ordinary presentation when
matching HUDless color is unavailable. The latest counters show 25,225
fallbacks, 14,135 generated dispatches, and zero reported failures. API success
does not prove completion or correct GPU execution. Unlike S's final
missing-input fallback, M's latest admission is eligible. Both reports show
zero Bink/movie-plane gating activity in their final window, so neither
identifies the movie-gate path as the failing operation.
M `stderr-000.log:163`, `:240-256`, `:224`; S `stderr-003.log:1731-1732`,
`:2012`, `:2036`.

## Missing evidence and correction status

DRED retained fault-address information but no command breadcrumbs. No GPU
page fault was recorded; this does not certify all GPU accesses as valid.
M `stderr-000.log:362`.

The archive has no completed workload capture or shader index, and no frame
summary or usable frame CSV. The collection explicitly reports
`no_completed_frame_manifest`. M `evidence/collection.json:11`, `:25-29`;
`manifest.json:9-17`, `:36-53`, `:73-79`.

Stderr wrote 29,448,955 bytes and wrapped to generations 25-28. Only the latest
four ring segments remained, and archive collection further shortened each of
the older three one-MiB segments to 512 KiB head/tail excerpts. Consequently,
the retained tail begins around 17:20:50 and has three additional gaps of about
21-22 seconds. It is not a complete history of the 19-minute run.
M `stderr-summary.json:8-34`, `manifest.json:234-260`.

At this report's preparation checkpoint, Windows packaging of capture-fix
commit `8db292171a3a7f9a08add9d04d715d30c88faee5` was in progress. That correction
transports managed capture controls through startup, requests release-runtime
DRED breadcrumbs, and retains full log-ring segments. See
[the first investigation](CUTSCENE-SKIP-2026-12-07.md) for the demonstrated
environment-filtering defect and regression scope. This second report predates
that corrected build. No GPU-specific repair, gameplay acceptance, or FPS gain
is claimed here, and another shader rebuild is not supported as a remedy by
this evidence.

## Launcher corrections following this report

Source inspection confirmed defects independently of the GPU hang:

- The original recommendation heuristic classified every non-RTX card as a
  low/Series S machine. The detected 7800X3D / RX 7900 XT / 64-GB-class target
  now receives a coherent personal profile: Series X, 4K FSR Quality, FSR 2x
  requested generation, a 60 rendered-FPS cap, and the existing RT-off,
  high-like graphics settings. This is the user's target configuration, not
  a claim of measured 60/120 FPS. Other hardware keeps its existing policy.
- Existing saved options are preserved when opening a replacement EXE.
  **Settings > Your PC > Use suggested settings** explicitly applies the new
  profile. Independent texture, readback, streaming and async switches remain
  separately controlled; their original defaults are off.
- The frontend's 350-ms delayed save could race Launch. A serialized save
  queue now makes Launch and Build Shaders wait for the latest visible choice;
  failed writes block the action and remain available for retry. Old save and
  refresh responses cannot replace newer choices. Folder changes and shader
  reset also wait for pending saves.
- Backend configuration writes now share the launch ownership gate, preventing
  active-run shader receipt saves and user settings writes from overwriting
  one another. Settings-file application errors are reported, with diagnostic
  checkpoints recording how many existing XML values matched. That count is
  not proof the running title consumed every requested value.
- The Play page no longer calls the AMD Quality upscaling path "Native".
  Requested FSR generation is distinguished from actual provider activation;
  the UI exposes 30/60/unlocked rendered-frame caps and a performance scale
  of at least 60, with generated frames kept conceptually separate.
- The persisted slow-load watchdog choice now reaches the engine through its
  explicit title-watchdog setting. This does not change Windows GPU recovery
  or establish a remedy for device-hung errors.

The corrected target matcher and profile pass five portable tests, including
wrong-card exclusion and preservation of independent controls. Eight
deterministic frontend tests cover serialization, launch barriers, stale
responses, failed saves/retry and the starter choice. TypeScript and the
production frontend build pass. The evidence is in
`evidence/2026-12-07/marina-launcher/`; native Windows packaging and live Radeon
acceptance are separate gates. The engine patch set and translator features
are unchanged by these launcher corrections.

## Official AMD driver lead

The report's RX 7900 XT driver is `32.0.23027.2005`, with registry date
February 17, 2026 (M `metadata.json:446-450`). AMD's official
[GPUOpen version table](https://gpuopen.com/version-table/) maps that exact
store version to **Adrenalin 26.2.2 WHQL**, internal version `25.30.27.02`.

AMD's [26.6.4 release notes](https://www.amd.com/en/resources/support-articles/release-notes/rn-rad-win-26-6-4.html),
dated June 29, list a fix for intermittent application crashes in some games
using FSR Upscaling 4.1 on RX 7000 cards. As checked on December 7, the
[official RX 7900 XT download page](https://www.amd.com/en/support/downloads/drivers.html/graphics/radeon-rx/radeon-rx-7000-series/amd-radeon-rx-7900-xt.html)
offered **26.11.2 WHQL Recommended**, released November 18; its
[release notes](https://www.amd.com/en/resources/support-articles/release-notes/RN-RAD-WIN-26-11-2.html)
include RX 7900 support.

The installed driver predates a published fix relevant to this card and active
upscaler, so a controlled later-driver comparison is justified. The notes do
not name Leila, this native compiler exception, or this marina hang. They do
not establish a driver update as the repair. Keep the current rendering
profile and obtain corrected evidence before attributing an outcome to a
specific engine, FSR, resource-lifetime, or driver defect.
