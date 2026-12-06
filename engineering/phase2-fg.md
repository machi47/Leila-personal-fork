# Phase 2: FidelityFX frame ownership and presentation

Base: engine commit `373953a700754f7cf0f0be375c05e8dfcb711e97`.
Implementation date: 2026-12-06.

This is an implemented source candidate. The portable lifetime suite passes 21
tests and the Windows engine typecheck passes. The FidelityFX DLLs, RX 7900 XT,
display pacing and title cutscene skip have not been executed in this workspace.
No measured FPS improvement or crash cure is claimed.

## Implemented behavior

### Input pixels and frame identity

`streamline::upscale` and `record_host_upscale` now snapshot depth and motion at
the actual upscaling pass when FSR generation is requested. The existing shared
snapshot pool stays bounded at eight entries. Its fast reuse path also checks
the retirement fence; device removal (`UINT64_MAX`) is not successful fence
completion. FSR additionally holds the snapshot's actual `Arc` until its own
provider completion condition permits reuse. A graphics-queue fence is not used
as a substitute for interpolation-queue completion.

`Inputs` carries the upscale ID and the actual shared snapshot owner. The
production FSR adapter refuses mutable `Source::Host` / `Source::Fixed` inputs
without that ownership proof. Missing snapshots produce an ordinary present and
history reset. No new snapshot or HUD copy is requested while FSR is disabled.
Cached allocations are retained for reuse, so turning FG off does not imply
immediate return of all cached VRAM.

FSR HUD captures use a four-slot ownership pool, replacing capture-ID modulo-two
reuse on the FSR path. A host command list retains each capture owner. At the
capture point it records the most recent upscale already recorded in that list;
when no such upscale exists, submission associates it with the preceding
submitted list's input. An upscale recorded *after* the HUD copy cannot relabel
that copy. Presentation selects the latest capture with the same target and
input ID. A missing association falls back rather than reusing stale color.
This is translator submission identity, not a reconstruction of the game's
semantic frame boundaries.

The adapter retains at most two admitted provider frames. Each retains camera,
jitter, frame interval, reset state, depth, motion, optional HUD-less color, and
their actual owners. Async direct/two-plane color is copied to a separate
two-slot pool unless it already comes from an owned HUD capture. The SDK's
documented successful-Present guarantee releases only the **previous** frame's
interpolation/UI inputs. Current-frame pixels remain protected after Present
returns. Full pools refuse admission without overwriting a live slot.

Returned Present errors, positive/ambiguous DXGI status, retries after a failed
Present, callback failures and host/provider identity mismatches quarantine the
owners. Even a later successful Present does not release quarantined inputs;
successful disable/drain/destroy must establish retirement first. This favors
bounded retention over unknown resource reuse.

### API order, serialization and transitions

The supported lock order is host presenter, FSR API guard, then FSR live state.
Creation, configuration, Prepare, callback-bearing Present and destruction are
serialized by the API guard. The provider's `generate` callback does not
recursively acquire that guard: it runs inside the guarded Present call.

Both movie and stale-size/format retirement settle host work **before** taking
FSR API/live locks. The old stale-context branch could settle while holding the
live-state mutex. FSR bypasses Leila's independent presentation worker; the
provider retains its own interpolation/presentation queues and scheduler.
`Host::drop_presenter` preserves the presenter when provider retirement fails.

The adapter now follows the pinned SDK's Configure-then-PrepareV2 order, using one
provider frame ID for both. If Prepare fails, it explicitly disables generation
for that frame before ordinary presentation. If the disabling/configuration
call fails, it defers Present and keeps the owners. Missing input, disabled FG,
camera reset and movie transitions preserve the existing history-reset rules.
Successful retirement invalidates bar-detector readback layouts without dropping
their allocations: a failed, unsubmitted presentation list must not later be
decoded as a completed bar sample.

Presentation also checks whether `HostList::close_with_status` preserved its
recording. The existing soft recovery may reset a failed command list and close
an empty one; that is not proof that FSR's recorded Prepare commands will execute.
When this happens, the host omits Execute and proxy Present, invalidates history,
and retains/quarantines admitted provider owners until verified retirement.
Ordinary callers keep `HostList::close()` and their existing recovery behavior;
a successfully closed empty helper list is not treated as a failed recording.
The native fixture checks its producer recordings for the same distinction.
Successful empty recovery also discards that command list's pending upscale,
HUD capture and camera annotations. Its producer copies did not execute, so
submission cannot publish them as valid inputs. Reset, replacement and Drop
remove pending HUD captures as well; otherwise discarded recordings could
strand all four ownership-pool slots. This only removes unpublished annotations.
Submitted captures and provider-held owners retain their existing completion
requirements, including failed-recovery quarantine.
Submitted HUD captures whose input IDs are already consumed are expired across
all targets, including when a frame has no fresh input. Newer IDs survive even
for the same target. This prevents missing-input/target-change sequences from
stranding the bounded pool; producer-list and provider owners independently
retain allocations still in GPU use.

The API cannot cancel a provider call that never returns. Returned failures are
handled conservatively; this patch does not turn a driver/provider hang into a
bounded native call. Automatic launcher process samples and runtime logs remain
necessary evidence for that failure class.

### Async mode and performance changes

`LEILA_FSR_ASYNC=1` is a startup opt-in. It requests both the context creation
support flag and per-frame `allow_async_workloads`. Default operation remains
synchronous. A frame still requires eligible immutable inputs and matched color
where HUD-less mode is requested. No new independent compute queue is created.
The context identity includes its creation flags.

The previous ML-provider diagnostic performed a full provider drain after a
small number of dispatches merely to print counters. That steady-state drain is
removed. Diagnostics now query counters without flushing provider queues. Native
validation must establish whether asynchronous overlap saves more time than the
extra copies, contention and pacing cost on the 7900 XT.

The new data ownership is also used by synchronous FSR. It fixes identified
reuse/association hazards but adds depth/motion snapshots where the previous
implementation referenced mutable title resources. Those copies have a cost;
they are not represented as a demonstrated FPS win.

### Automatically captured evidence

Normal tracing records requested async mode, actual queried provider ID/version,
context dimensions, frame/input IDs, Prepare error or long-call duration,
configuration and callback failures, admission state changes and periodic raw
counters. Admission reason strings include:

- `disabled`, `movie`, `paused`, `submission_line_unavailable`;
- `missing_or_repeated_input`, `immutable_inputs_unavailable`, `unmatched_camera`;
- `matching_hudless_color_unavailable`, `frame_slots_unavailable`,
  `color_snapshot_unavailable`, `input_admission_refused`;
- `provider_context_unavailable`, `prepare_failed`.

These normal runtime logs enter the launcher's existing automatic diagnostic
capture. No hotkey or extra capture step is required. No provider query result is
inferred from a DLL filename. The launcher records installed-file hashes; the
runtime reports the provider it actually created.

Counters distinguish successful prepares, interpolation dispatch attempts and
successes, dispatch failures, host Present attempts, accepted host calls,
fallbacks and API-lock wait time. `GetLastPresentCount` is explicitly a proxy API
observation. None of these is physical display cadence or a count of visually
correct generated images. The overlay's FSR 2x remains requested intent.

## Reproducible validation

### Portable ownership/fault suite

```sh
cargo test --locked --manifest-path tests/fsr-lifetimes/Cargo.toml -- --test-threads=2
```

The fixture includes the production `fsr/lifecycle.rs` and `fsr/ownership.rs`
modules, with no Windows or third-party dependencies. All 21 tests pass:
successful Present retains current pixels; failed/ambiguous work stays retained;
slot exhaustion returns the unused owner intact; duplicate/reordered identities
are refused; disabled/failed preparation resets history; retirement failures at
disable, drain or destroy retain both callback and input owners; and successful
drain does not make an old input ID fresh again. Drop counters check actual owner
lifetimes instead of only checking requested settings. Two additional tests
distinguish a lost Prepare recording from a successfully closed empty helper,
and verify that a later valid Close cannot free the quarantined owner.
Three capture-selection tests cover obsolete other targets, newest exact match
with future captures preserved, and independent GPU-owner lifetime after expiry.

Windows typecheck used:

```sh
cargo check --locked -p leila --features bench-remote --target x86_64-pc-windows-msvc --jobs 2
```

The native FSR probe and engine integration passed this check. A final combined
branch check is required after the independent phase-2 work is merged. Compilation
does not execute FidelityFX or validate GPU scheduling.

### Native FSR fixture

`upscaler-check --validate-framegen` selects the dedicated FSR fixture when
`LEILA_FSR_FRAMEGEN=1` (or `4`) is present. It no longer requires DLSS capability
or an NVIDIA device for this path. `--combined` remains a separate DLSS SR +
DLSS FG probe and explicitly refuses the FSR environment rather than silently
testing a different provider.

```powershell
$env:LEILA_FSR_FRAMEGEN = '1'
$env:LEILA_FSR_ASYNC = '0'
$env:LEILA_FSR_CHECK_OVERLAP = '0'
$env:LEILA_FG_RECT = 'off'
.\leila.exe upscaler-check --validate-framegen --lifecycle --output 3840x2160 --frames 90 --focus-wait 20

$env:LEILA_FSR_CHECK_OVERLAP = '1'
.\leila.exe upscaler-check --validate-framegen --lifecycle --output 3840x2160 --frames 90 --focus-wait 20

$env:LEILA_FSR_ASYNC = '1'
.\leila.exe upscaler-check --validate-framegen --lifecycle --output 3840x2160 --frames 90 --focus-wait 20
```

Each command launches a separate process because async mode is fixed at startup.
The fixture owns its phase changes; unset `LEILA_FRAMEGEN_CYCLE`. It limits sizes
to 128..4096, frames per phase to 30..600 and focus wait to at most 60 seconds.

The original synthetic image contains a scrolling colored background, a fixed
foreground occluder, matching immutable depth/motion fields, and a sharp HUD
marker only in the composed image. Lifecycle phases cover off/on, absent input,
repeated Present without a new input ID, skipped Present, a pattern jump with
camera-reset flag, movie entry/exit, resize/back, recreation and off again.

Correctness mode waits for direct-queue completion and drains the provider after
each Present. Overlap mode omits that unconditional drain/wait and waits only
when a three-slot command-allocator ring must be reused. Provider Present may
still wait as required by its own contract. Cleanup always checks provider
retirement and direct-queue completion; uncertain fixture resources are retained
until process exit. Its explicit direct-fence wait has a five-second timeout.
This does not impose a timeout on foreign provider API calls.

The fixture logs GPU/driver identity, size, installed SDK-file BLAKE3 hashes,
actual provider IDs/versions in the runtime log, API counters, dependency waits,
CPU Present latency, iteration latency and memory observations. Hashing is
streamed with a 512 MiB cap per known SDK file; no game assets are scanned.

An unavailable provider, ordinary-only rendering, failed dispatch, missing
accepted Present, removed device or failed shutdown fails the fixture. A passing
run is API/lifecycle evidence. It does not validate generated image quality,
actual scan-out, optical flow correctness, title-specific cutscenes or 60/120 FPS.
The FSR fixture does not currently validate combined title upscaling or native
fault injection inside the foreign DLL; the portable suite covers returned
failure ownership decisions.

## New source-grounded optimization work after this candidate

These are additional implementation candidates identified in the current engine,
not estimated FPS awards. The source anchors are functions, so line shifts across
the reconstructed patch stack do not invalidate them.

| Candidate | Concrete source evidence and proposed change | Required dependency and acceptance test |
|---|---|---|
| FSR-specific two-buffer proxy | `host::BUFFERS=8` and `swap_buffers_for` force eight buffers for an FSR proxy even when the existing buffer override requests fewer. AMD documents that two application backbuffers suffice because Present completes the previous interpolation/UI work. Add a separately validated FSR buffer count. At 3840x2160 RGBA8, six fewer nominal images represent about 190 MiB before allocation alignment or provider-internal storage; this is potential memory saving, not a measured usage reduction. | Verify each actual provider with resize/off/on/tearing/occlusion and unchanged latency/quality. Count committed memory before/after; do not apply the rule to DLSS by analogy. |
| Bound presentation-list growth | `Host::present_placed` appends to `p.ahead` whenever `late_free_present` sees no finished slot. That container has no local size bound. A slow GPU can turn queue pressure into more allocators and retained resources. Add a small bounded ring and explicit dependency wait/fallback. | Reuse only after the list's real producer fence completes, including device-loss handling. Stress a delayed GPU and assert peak list count, retained bytes and p99 latency; never use frame count as completion. |
| Replace full bar-detection readbacks | `fg_rect::Bars::copy` copies full depth and motion surfaces to three readback slots, while `read` only searches edge rows for bar boundaries. In auto-rectangle mode, a GPU reduction to a small per-edge result could replace these transfers. | First give the reduced result explicit completion/epoch identity and retain format/depth conventions. Compare the exact selected rectangle against the current CPU algorithm for cuts, dynamic sizes and zero/nonzero motion; measure bytes and copy/readback time. Defaults currently leave this experiment off. |
| Use provider UI composition for genuine two-plane input | `Host::present_placed` composites scene + overlay, and async FSR then snapshots HUD-less scene color. The pinned SDK exposes UI-texture composition with internal UI double buffering. For a verified separate overlay, feed scene and UI through that supported mode to remove redundant full-resolution composition/copy work. | Prove overlay alpha convention, scale, output color space and lifetime; implement provider UI configuration with the documented buffering flag. Image-compare HUD and translucency in sync/async mode. Never substitute a guessed HUD mask. |
| Retire obsolete bar-work buffers after a verified transition | `Bars::copy` and `clear_rows` move replaced buffers into `Bars::kept`; the `Bars` object lives in `Live` across generator recreation. Repeated size/layout changes can retain obsolete readback/upload buffers until swap-chain destruction. Clear or epoch-retire them after host completion plus successful provider drain. | Establish that no unsubmitted host list still refers to them. Cycle resolution/rectangle changes repeatedly and assert memory returns to a stable bound with no deleted-in-use validation error. |
| Make provider refusal caching identity-complete | `Live::refused` caches only `(display_size, render_size)` although context creation also depends on formats, flags and selected provider. A failure is otherwise sticky for those sizes. Use a complete creation key and bounded/backed-off retry for returned transient failure. | Inject returned create failures and change HUD format/provider/flags; ensure one eligible recovery instead of per-frame allocation retries. Preserve callback-owner safety on partial creation failures. |
| Cache immutable resource descriptions with frame owners | `before_present`, `copy_color`, the HUD pool and bar preparation repeatedly call `GetDesc` for the same retained resource. `FgSnapshot` already stores both descriptions. Carry known descriptors through the frame record to remove redundant driver/API lookups and repeated validation. | Key cache by owned resource identity/generation and invalidate on replacement; demonstrate reduced calls/CPU time without weakening format or size checks. Low priority unless CPU samples attribute meaningful cost. |
| Make velocity-camera capture reuse generation-aware | `fsr::camera::record` reads 208 bytes, validates 52 floats and decodes axes for every qualifying 480-byte constant-buffer binding before deduplication. Reusing a decode for an unchanged buffer-write generation could avoid repeated reads/validation on an ML-capable path. | Requires a reliable write epoch, viewport/jitter key and command-list association; raw address reuse is insufficient. Mutate/reuse the same address between frames and ensure poses never remain stale. This is irrelevant when the ML provider is inactive. |

The strongest immediate memory experiments are the FSR-specific buffer count
and bounded presentation-list ring. The strongest copy-reduction experiment
depends on whether the title's overlay is available as a genuine separate
plane. The existing default-off bar detector is a specific transfer hotspot
only when enabled; it cannot explain a run where that mode was off.

## Pinned SDK contracts

- [Frame-generation API, frame IDs, Configure/Prepare order, thread safety and resource lifetimes](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/blob/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX/docs/techniques/frame-interpolation-api.md)
- [Proxy swap chain, previous-frame completion and backbuffer count](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/blob/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX/docs/techniques/frame-interpolation-swap-chain.md)
- [Frame-generation API flags/header](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/blob/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX/framegeneration/include/ffx_framegeneration.h)

These contracts justify the candidate's lifetime rules. Installed provider,
driver and actual GPU execution remain part of the Windows acceptance gate.
