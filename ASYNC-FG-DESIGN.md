# FidelityFX asynchronous frame generation: implementation design

> **Historical design, preserved 6 December 2026.** The baseline audit below was
> written on 5 December. Its statements that async flags, retained input owners
> and an FSR-specific fixture are absent describe that earlier source, not the
> current candidate. `LEILA_FSR_ASYNC=1` now supplies both creation and per-frame
> permission, keyed into context identity, with bounded frame-associated
> resources and API serialization. Synchronous mode remains the default.
>
> Integrated follow-ups protect actual depth/motion/HUD/color owners, quarantine
> failed presents, reject erased inputs, and require checked provider retirement.
> Explicit native SR outcomes reject stale FG inputs and preserve history resets;
> only pre-provider failure has a defined owned spatial fallback. Arbitrary
> post-provider partial-state recovery remains unproven. Correctness and overlap
> fixture modes exist, but have not established native image parity, overlap or
> physical display cadence on the user's Radeon.
>
> Current scope and gates are in [phase2-fg.md](engineering/phase2-fg.md),
> [the 109-item crosswalk](engineering/SPACE-CHECKLIST-CROSSWALK.md),
> [VALIDATION.md](VALIDATION.md), and the manifest-resolved engine's
> `docs/phase3-settings-and-upscale.md`. The
> [32 next proposals](engineering/NEXT-OPTIMIZATIONS.md) include additional FSR
> resource/presentation work. `performance-provenance.json` is authoritative for
> the current source. This historical design is not a measured performance result.

Target: Ryzen 7 7800X3D, RX 7900 XT 20 GB, 64 GB RAM, Windows 11;
3840×2160 output with FSR Quality and one generated frame per real frame.
Verify actual rendering dimensions and provider; the design's 2560×1440 input
was a target assumption. No 60-real/120-displayed result is established.

**The remaining sections retain the original baseline observations and proposed
contracts for reference. Use the current reports above to decide what still
needs implementation.**

## 1. Scope and verified sources

Audited engine: `/workspace/scratch/26b3efab91b4/leila-engine`, commit `465f94b7c1a46f336e5958e6a5863ae7059ea36e`. Local anchors below are relative to that directory. Public source links pin Leila V2 commit `82424d15e4933df258169c953ff1a9598ddd549a`; its `engine/base-d` contains the relevant integration. Applied patches shift some `host.rs` line numbers; function names identify corresponding code.

| Verified local anchor | Observation | Pinned public source |
|---|---|---|
| `crates/leila-gpu/src/streamline/fsr.rs:806`, `before_present` | Active configuration sets `allow_async_workloads: false`. | [FSR integration][leila-fsr] |
| Same file:869, `create_context`; :922, `create_flags` | Creation flags omit async support. | [Creation][leila-create] |
| Same file:575–618, `drop_swap_chain` / `retire` | Retirement checks disable/drain, but the caller ignores its result. | [Lifecycle][leila-retire] |
| `crates/leila-gpu/src/streamline.rs:1170–1205`, :1337–1430, :1475, :1629 | Input association and optional depth/motion snapshots already exist. | [Input handling][leila-input] |
| Same file:2051, `hudless_texture`; :2099, `hudless_for` | Two HUD-less textures selected by capture ID modulo two. | [HUD-less copies][leila-hud] |
| `crates/leila-gpu/src/host.rs:15652`, :14362, :8481, :13841 | Prepare/submission, direct Present, published Present, and presentation-worker paths. | [Host presentation][leila-host] |
| `crates/leila-gpu/src/streamline/probe/fg.rs:40`, :148 | Existing fixture disables FSR and settles the GPU every frame. | [Existing probe][leila-probe] |

AMD references pin SDK commit `7539ae8b6568ad29ed78a753404351daf3b5cca7`: [API contract][amd-api], [swapchain contract][amd-swap], and [header flags][amd-header]. These establish intended contracts; the installed DLL/provider versions still require identification and validation.

## 2. Distinguish the three asynchronous mechanisms

Leila's `LEILA_ASYNC_SUBMIT` moves submission preparation to a CPU worker (`queue/behind.rs:790–830`; `queue.rs:452`). Normal GPU graphics/compute scheduling is another mechanism. FidelityFX's flag specifically allows optical flow/interpolation to overlap the next rendered frame. UI composition and presentation already use a provider queue even when that flag is false. The FidelityFX proxy owns its interpolation queue, presentation queue, and synchronization resources.[^queues]

Keep the proxy and callback architecture. Adding another independent FG scheduler would create unnecessary ownership and pacing problems.

## 3. Required API changes and frame handoff

Implement a startup opt-in mode, initially off. Make two coordinated changes:

1. Add `FFX_FRAMEGENERATION_ENABLE_ASYNC_WORKLOAD_SUPPORT` (`1 << 0`, verified in the pinned header) to context creation when requested.
2. Set `ConfigureFrameGeneration.allow_async_workloads` for eligible active frames. Leave retirement's disabled configuration separate. Include async support in context identity; recreate through the safe lifecycle when changing it.

Preserve the existing sequence: record Prepare on the host presentation list; close and submit that list; call proxy Present; dispatch interpolation from `generate` using the provider-supplied parameters. `before_present`, `host.rs:15652`, and `generate` at `fsr.rs:620` are the integration points.

Introduce a retained frame record containing frame ID, submission ID, matched camera/jitter/time/reset data, render/display dimensions, resources/states, and reuse conditions. Prepare, configure, and generation must describe the same frame. Define skipped/duplicate-present behavior explicitly. Missing or mismatched inputs should produce an ordinary present with history reset, not stale interpolation.

## 4. Resource lifetime and fences

The existing `Resource` wrapper contains raw pointers. Cloning a COM resource retains its allocation but does not prevent the game from overwriting its pixels. Both lifetime and write exclusion need proof.

| Resource | Proposed ownership condition |
|---|---|
| Depth and motion vectors | Retain through Prepare's actual GPU reads. Preserve direct-queue ordering; snapshot only where aliasing or later writes invalidate it. |
| HUD-less color | Retain unchanged through interpolation; use frame-associated slots for both copied HUD-less and direct two-plane scene inputs. |
| SDK internal history/intermediates | Let the async-enabled provider manage its internal buffering. |
| Context/callback storage | Keep stable until disable and all relevant work/callbacks have drained. |

AMD requires double-buffered application HUD-less inputs for async interpolation.[^lifetime] Current modulo-two selection lacks an explicit completion condition and capture-to-present identity. Multiple captures, discarded submissions, and repeated presents must not prematurely recycle a slot. The two-plane path at `fsr.rs:645` directly references the scene texture and needs the same protection.

The existing eight-entry depth/motion snapshot pool is gated by native/DLSS FG in `upscale`. Its direct-queue fence is not evidence that a separate provider queue has finished. Do not reuse that fence as an interpolation-completion signal without a demonstrated dependency.

Use the proxy's documented previous-frame completion guarantee to gate bounded slot reuse, or a verified provider completion mechanism. Audit the exact installed provider first. An unavailable slot must defer admission or fall back safely; it must never be overwritten. Reserve full drains for transitions and diagnostics, rather than every steady-state frame. Assert legal resource states and retain owners until the corresponding completion condition holds.

## 5. API serialization and teardown

Use one documented serialization rule for context creation, Prepare/configure, callback-bearing Present, and destruction. The existing `LIVE` mutex does not span host Present. Default presenter locking may cover some paths; audit `Presenter::show`, `show_published`, and `present_aside` together. Until proven safe, reject unsupported combinations of separate presentation workers with async FG. Avoid acquiring the same non-reentrant lock inside `generate` while its caller owns it. AMD documents context races across these operations.[^threading]

Retirement should return a meaningful result distinguishing no context, successful drain, and failure. Stop new admissions, disable generation/callbacks, drain, then release FG resources and swapchain state. Currently `drop_swap_chain` ignores `retire(false)` and destroys the swapchain context; dropping `Live` can also release callback-address storage. Preserve ownership after failed drain and propagate a failed transition. Resize must not proceed blindly after failure. Use bounded error reporting and an explicit device-lost shutdown policy instead of an indefinite wait or unsafe release.

## 6. Provider-neutral fixture and execution modes

Refactor the existing probe to select FSR without requiring DLSS `FG_READY`; separate provider selection from shared fixture production and result collection. Log requested and actual provider IDs, versions, DLL hashes, GPU/driver, dimensions, and modes. An unsupported provider must report unavailable, not silently count ordinary presentation as successful FG.

Use deterministic moving geometry, depth, motion, camera, jitter, and a sharp HUD. Include occlusion/disocclusion, camera cuts, missing inputs, skipped/repeated presents, pause, resize, toggles, and shutdown. Record original frames and generated-frame evidence where capture supports it; SDK dispatch success alone is not a visual oracle.

**Correctness mode:** enable D3D12/SDK checks, controlled waits/readbacks, lifetime assertions, and injected configure/drain failures. Exercise slot exhaustion and presentation-worker interleavings. Require matched inputs, bounded memory, clean lifecycle, and no device-removal or validation errors.

**Overlap mode:** remove the probe's unconditional per-frame `settle_for_fence()`. Keep dependency/admission waits. After warmup, capture queue timelines and CPU/display timing without intrusive readbacks. Compare FG off, synchronous FG, and async FG using identical scenes, quality, caps, cache state, and provider versions. Test the combined CPU/shader candidate only after isolated cases pass.

## 7. Telemetry and acceptance

Record per-frame IDs, slot acquisition/release, fallback/reset reasons, API-lock wait, CPU submission time, Prepare duration, interpolation duration, graphics duration, queue overlap, slot waits, Present blocking, drain failures, and VRAM residency. GPU timestamps from different queues need frequency/calibration alignment or a profiler timeline. Report real-frame and displayed-frame intervals separately, including p50/p95/p99, repeated/dropped frames, and generated-frame evidence.

`fsr::shown_per_frame()` returns configured 2× intent; it is not measured output. Extend generated-dispatch accounting beyond the current ML-only diagnostic and reconcile it with presentation observations.

Acceptance requires: passing correctness/lifecycle cases; observed interpolation overlap; bounded memory across repeated toggles/resizes; no visible regression in original frames or HUD; and a repeatable improvement exceeding run-to-run variation without unacceptable tail latency. Record thresholds before A/B collection. If overlap loses to contention, retain synchronous FG as the default.

## 8. Expected gain and remaining unknowns

Use a measured critical-path model:

`saved_ms ≈ overlapped_FG_ms − added_copy_ms − added_wait_ms − contention_penalty_ms`

`new_real_FPS ≈ 1000 / (baseline_real_frame_ms − saved_ms)`

This approximation applies only to time actually on the limiting path. CPU limits, pacing, or saturated bandwidth can erase the benefit. No FPS improvement is established here. Sixty real FPS requires a sustained 16.67 ms budget; 120 displayed FPS additionally requires successful generation and pacing.

Implementation order: identify providers and baseline; fix ownership/teardown; add both API switches; validate fixtures; measure overlap; test combined changes. Hardware/provider behavior, scene-input lifetimes, and contention remain open until the RX 7900 XT runs these tests. An overnight implementation candidate is plausible; a validated 60/120 result is not promised.

[^queues]: AMD [swapchain documentation][amd-swap], “Additional Information”; [API documentation][amd-api], “Configure frame generation.”
[^lifetime]: AMD [API documentation][amd-api], “Resource Lifetime”; [swapchain documentation][amd-swap], “Backbuffer Count.”
[^threading]: AMD [API documentation][amd-api], “Thread safety” and “Shutdown.”

[leila-fsr]: https://github.com/tshadofr/Leila/blob/82424d15e4933df258169c953ff1a9598ddd549a/engine/base-d/crates/leila-gpu/src/streamline/fsr.rs#L806
[leila-create]: https://github.com/tshadofr/Leila/blob/82424d15e4933df258169c953ff1a9598ddd549a/engine/base-d/crates/leila-gpu/src/streamline/fsr.rs#L869
[leila-retire]: https://github.com/tshadofr/Leila/blob/82424d15e4933df258169c953ff1a9598ddd549a/engine/base-d/crates/leila-gpu/src/streamline/fsr.rs#L575
[leila-input]: https://github.com/tshadofr/Leila/blob/82424d15e4933df258169c953ff1a9598ddd549a/engine/base-d/crates/leila-gpu/src/streamline.rs#L1170
[leila-hud]: https://github.com/tshadofr/Leila/blob/82424d15e4933df258169c953ff1a9598ddd549a/engine/base-d/crates/leila-gpu/src/streamline.rs#L2051
[leila-host]: https://github.com/tshadofr/Leila/blob/82424d15e4933df258169c953ff1a9598ddd549a/engine/base-d/crates/leila-gpu/src/host.rs#L15653
[leila-probe]: https://github.com/tshadofr/Leila/blob/82424d15e4933df258169c953ff1a9598ddd549a/engine/base-d/crates/leila-gpu/src/streamline/probe/fg.rs#L32
[amd-api]: https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/blob/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX/docs/techniques/frame-interpolation-api.md
[amd-swap]: https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/blob/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX/docs/techniques/frame-interpolation-swap-chain.md
[amd-header]: https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/blob/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX/framegeneration/include/ffx_framegeneration.h#L42
