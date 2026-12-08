# Frame generation UI and input contract repair

This repair is based on the exported `r6-dev-9259a4c` engine work, reconstructed
at `609b92de458c002bfd29e67e4919ff70786cd22e`. It preserves its camera matching,
input snapshots, provider selection and diagnostics. It also reviews the later
overlay patch `e96e2c1b6094738b54f3e0f36a3f7b8f020a5bef`, exported in
`r6-m1-14cbff4`; its overlay-removal approach is superseded for the reason below.

The fixes establish source-level admission, fallback and ownership rules. They
do not establish that the game's rubber banding, cutscene skip crash or native
frame rate is fixed. Those outcomes still require the game, its pinned runtime
DLLs, Windows and the target GPU.

## Confirmed defects and resulting behavior

### A capture was declared usable before its UI draw existed

The imported code set `Copied.ui = true` when it allocated a UI texture. The
subsequent draw could fail preparation, use a different RTV format, or return
before recording the replay. The present path could then use a previous frame's
pixels or an uninitialized layer.

Captures now start in `Recording`. A successful original composite and validated
replay are required to publish `Ready`. If replay is refused, the title's
complete original image remains available; a valid HUD-less capture can still
serve the SDK's difference-based UI handling. A failed original draw or a later
write invalidates the capture. Finishing a replay cannot resurrect an invalid
capture. The actual RTV is checked after `prepare` binds it.

The snapshot copy also restores the source to `RENDER_TARGET` immediately.
Previously it left the resource in `COPY_SOURCE`, assuming the next draw would
transition it back. A previous draw to the same target can leave
`State.targets_synced = true`, so `prepare` legitimately skips that transition.
The original UI draw could consequently execute in the wrong D3D12 state even
when separate UI replay was disabled. Restoration belongs to the capture helper;
it no longer depends on whether cached bindings are prepared again.

Replay is restricted to the identified VS/PS pair, with all of these conditions:

- Premultiplied `ONE / INV_SRC_ALPHA / ADD` for both RGB and alpha, with every
  channel written; no logic operation or alpha-to-coverage.
- One ordinary, single-sample render target, no depth/stencil, generated
  geometry or stream-output stage, and the complete sample mask.
- No declared shader stores, image stores/atomics, or root UAVs, including
  instrumentation UAVs. Unknown resource addressing also refuses replay.
- A matching resource and mip-zero, plane-zero RTV in SDR RGBA8/BGRA8 UNORM;
  formats without an alpha channel, 2-bit alpha, HDR and sRGB reinterpretations
  are not treated as equivalent UI surfaces.
- The exact direct fullscreen draw, no active query mode, and resolved resource
  accesses that neither write external resources nor read the output target.

The native draw path does not predicate title draws. Its temporary upload
predicate is explicitly removed before returning to draw recording. If that
architecture changes, replay eligibility must also change. The rules deliberately
refuse unproved cases rather than duplicating arbitrary game shader side effects.

### Registration failure could remove the HUD from the real image

The old `scene_for_present` helper substituted the HUD-less image before the SDK
accepted the UI resource. Registration failure merely logged an error, so the
frame could present without its HUD. The helper also passed a match between two
calls through thread-local state keyed only by a resource pointer.

The host now records the title's original image first. Input matching, registration
and substitution are one presenter transaction. Only a successful registration
permits the HUD-less replacement. Registration failure attempts to clear the
binding and leaves the original image intact. If clearing is also uncertain,
the host does not call Present and retains the potential consumers until a
verified retirement. No thread-local cross-call match remains.

SDK UI composition can run when frame generation is disabled or its generator
context could not be created. A separate bounded UI owner queue therefore
retains the source snapshot independently of generation-input admission.
Owners are retained before entering the foreign configure call, including an
attempt that returns an error. Failed Close, a callback error, a host-frame
mismatch, a failed or retried Present, and an unsuccessful drain quarantine
owners. Retirement clears UI registration and drains the proxy even if there
was no generation context. The registered descriptor has ABI size/offset checks.

Internal UI double buffering is requested. AMD permits UI reuse after successful
Present returns in that mode; this implementation is deliberately more
conservative and retains the current owner through a subsequent successful
Present, or a verified clear-and-drain.

In the pinned analytical proxy, `copyUiResource` clears the application resource
pointer after its synchronous internal-buffer copy. It is therefore inaccurate
to say that this pointer necessarily persists after every successful Present.
The adapter tracks a binding conservatively until explicit replacement/clear,
because a failed registration or ambiguous Present is not proof that the normal
consumption path occurred.

### Subsequent writes could leave a stale reconstruction

Capture invalidation now follows actual submission order. A recording journals
concrete render-target/copy/resolve/UAV-clear writes and retains each written
resource identity. Draw, indexed, mesh and indirect paths also cover cached
bindings. Unknown addressed shader writes invalidate all earlier submitted
captures. The four-entry `SHOWN` discovery ring is not used as the complete set
of live captures. A target that has left that ring is still invalidated.

The observer uses an already-created host resource and does not allocate a new
GPU texture merely to inspect a dropped draw. The journal survives closed-list
resubmission and is cleared when the recording resets. Switching FG off clears
unconsumed captures, so disabled rendering cannot leave an old capture eligible
on re-enable. GPU ownership remains separate from these CPU observations.

FSR and native Streamline HUD-less selection now both require the latest usable
capture for the matching target and input identity. The synthetic fixtures were
updated to provide their actual input IDs.

### Closed-list replay could overwrite an immutable snapshot

An Arc lease prevents pool reuse, but does not stop a closed command list from
executing its already-recorded `CopyResource` into the same snapshot again.
Producer recordings are now distinguished from consumers. Re-execution,
including the same producer twice in one submission batch, synchronizes the
complete presenter transaction before those writes are queued again.

Published Present completion is awaited without the presenter or FFX locks.
The presenter lock is then obtained with a pending-work recheck. The separate
aside worker is awaited while holding presenter; that worker never acquires
presenter. Both waits occur outside FFX API/LIVE.
Host submission settlement and a checked queue fence occur before entering FFX
API/LIVE. FSR consumers are retired and drained, old input observations are
invalidated, and the repeated title work reaches the actual queue before the
presenter lock is released. Deferred publication is disabled for this replay.
A failed fence or provider retirement reports a host error; it does not silently
discard the title's work or execute over resource contents still in use.

The native Streamline route uses the same queue behind its presentation proxy
and sets `DLSSGQueueParallelismMode = 0`. NVIDIA documents that this mode blocks
the presenting client queue until DLSSG work completes. The checked fence after
the actual Present therefore supplies the bound for re-execution on this queue.
This reasoning does not authorize writes on another queue, or a future
`eBlockNoClientQueues` mode; those require the provider's input-completion fence.
`slFreeResources` is not used as a substitute for GPU completion.

### Host overlay ordering needs a guarded fallback

The proxy draws registered UI after the backbuffer. Drawing Leila's menu or FPS
line into a HUD-less backbuffer first would put title UI on top of those overlays.
The later `e96e2c1` patch tries to fix this by clearing rectangles out of the title
UI texture. That only preserves the intended image if the host overlay is fully
opaque at every pixel in each cleared rectangle. Translucent margins lose the
title UI beneath them. Its Leila panel marks the entire screen, so clearing that
rectangle can remove all title UI from the final image.

This repair preserves the complete original image while host overlays may draw,
and clears any prior SDK UI binding. An admitted capture refused for this reason
is counted and logged as `host_overlay_visible`; placement/composition refuses
it as `composed_image`. The existing SDK HUD-less difference path remains
available. This is a correctness fallback, not a claim that all title UI is now
isolated from interpolation.

**The FPS line defaults on.** Separate UI composition therefore requires
`LEILA_FPS_LINE=0`, closed host panels, and expired splash/notice overlays, in
addition to all replay guards. Composing host overlays into the same registered
premultiplied UI layer remains a separate change requiring alpha and layout
tests. This patch neither clears rectangular holes nor silently reorders UI.

### Letterbox state and generation rectangle were different issues

`Letterbox::invalidate` previously discarded readback layouts but retained its
held band and shrink timer. A new shot could inherit the old band's mirrored
rows for up to `BAR_HOLD` observations. Invalidation now clears the observation,
timer and logged band while retaining allocations. Camera/history resets also
invalidate those observations before using them again.

The rectangle's width and height must equal `Camera.output`, not an estimated
visible region painted over a full-size upscale. An invalid or mismatched
rectangle disables generation for that frame, preserves ordinary presentation
and reports `generation_rect_output_mismatch`. A genuinely smaller upscaler
output placed within a larger display is permitted when dimensions agree.

Mirrored letterbox fill is not applied when explicit UI composition is used:
otherwise generated pixels could expose mirrored scene rows where that UI
texture does not actually provide bar coverage. Guarding an invalid rectangle
and forgetting stale observations are not proof that bar-edge interpolation
artifacts have been solved.

## Claims checked against the bundled providers

The launcher pins FidelityFX SDK **2.4.0**, commit
`7539ae8b6568ad29ed78a753404351daf3b5cca7`. Its analytical FSR3 provider copies
the PrepareV2 pose vectors into local arrays for diagnostics but does not pass
them to `FfxFrameInterpolationPrepareDescription`. The analytical interpolation
core does not consume those pose fields. The earlier claim that a frozen pose
was the demonstrated cause of FSR3 rubber banding is therefore not supported
by this provider's implementation. The matched pose plumbing remains relevant
to the ML provider and is preserved.

Motion-vector scale is copied from the title's actual FSR upscale dispatch.
The analytical core normalizes the supplied scale by the selected render/display
dimensions. A `[1, 1]` scale alone does not prove an incorrect motion-vector
contract. Texture contents, active extents, direction, jitter and frame identity
still need capture validation.

FSR upscaling and FSR frame generation also have different hardware support.
AMD's SDK 2.3 announcement explicitly supports ML FSR Upscaling 4.1.1 on RX7000,
while its ML frame-generation requirement remains RX9000. SDK 2.4 extends ML
upscaling further. This fork already asks the SDK to select its upscaler and
logs the provider identity. A GPU model alone is not evidence of the selected
provider, and no extra GPU-name denylist is introduced here.

## Primary sources

- [Pinned AMD frame-generation API, UI, resource lifetime, thread safety and rectangle contract](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/blob/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX/docs/techniques/frame-interpolation-api.md), blob `df8b9ea7d892c1e98d4b254e626cae4f86d880dd`.
- [Pinned analytical provider PrepareV2 adapter](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/blob/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX/framegeneration/fsr3/internal/ffx_provider_fsr3framegeneration.cpp), blob `5df09b9e95089b8f28e255c1a3b1654d05faa461`.
- [Pinned analytical interpolation implementation](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/blob/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX/framegeneration/fsr3/internal/ffx_frameinterpolation.cpp), blob `45668249af3acee34cee23f53f653186a623973e`.
- [Pinned analytical proxy UI registration and synchronous UI copy](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/blob/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX/framegeneration/fsr3/dx12/FrameInterpolationSwapchainDX12.cpp), blob `0796cd1207db5d5fbb909df6662b8aeb82782ff0`.
- [AMD SDK 2.3 RX7000 ML upscaling support announcement](https://gpuopen.com/learn/amd-fsr-sdk-2-3-blog/).
- [Streamline 2.14.16 DLSSG queue contract](https://github.com/NVIDIA-RTX/Streamline/blob/v2.14.16/include/sl_dlss_g.h), blob `67ba0a0505e4df314aeb9695f61ea3787dc26132`.
- [NVIDIA DLSSG programming guide](https://github.com/NVIDIA-RTX/Streamline/blob/v2.14.16/docs/ProgrammingGuideDLSS_G.md), input lifetime and queue synchronization.

## Validation and remaining native checks

The portable fixture compiles the same production module:

```sh
rustc --edition=2024 --test tests/fixtures/fsr-ui.rs -o fsr-ui-tests
./fsr-ui-tests
```

It covers incomplete/failed replay, permanent invalidation, all blend fields,
shader/state rejection, target discovery-ring eviction, submission ordering,
producer replay/reset, valid and invalid rectangles, register/clear failures,
bounded owners, failed Close/Present, identity mismatch and UI operation without
a generator. The native module also tests full letterbox observation reset.

Native selectors are `streamline::ui::tests::` (16 tests) and
`streamline::fg_rect::tests::letterbox_invalidation_forgets_held_shot_without_releasing_allocations`
(one test). The additional native pixel/state test is
`streamline::ui_state_tests::hudless_copy_restores_cached_render_target_and_preserves_capture_pixels`:
run it explicitly with `--ignored --exact --test-threads=1`. It uses the production
capture helper, omits a second prepare, and checks every captured pixel remains
red while every pixel of the subsequently modified target becomes green. It
also checks the D3D12 validation log and fails if a native host is unavailable.
Cross-target type-checking exercises the Windows adapter but does not execute
D3D12, FidelityFX or game code. The final integration receipt records the exact
tree, commands and test counts.

On Windows, compare original-image fallback and successfully registered UI with
the exact title composite, including transparent edges. Exercise registration
failure and failure to clear, FG off/on, missing generator, a failed recovered
Close, callback failure, retried Present, resize, movie entry/exit, producer
resubmission and reuse of a target outside the discovery ring. Run both overlay
states and verify the expected admission log. Preserve the D3D12 debug-layer
and provider-validation output.

The existing pre-Present source/backbuffer screenshots do not show the proxy's
generated frames or its final UI composition. Validate those with an actual
post-composition capture and display/presentation evidence. Dispatch counts and
accepted Present calls are not monitor frame counts. Rendered-FPS acceptance
continues to require frame generation disabled.
