# FSR transition and retirement changes

> Integration update, December 6: the full Windows-target engine type-check passed. Windows-specific shader tests also type-check. Target GPU execution and title validation remain open. See [current validation](../VALIDATION.md) for the integrated results.

Status: implemented source changes with seven GPU-independent regression tests.
Windows compilation, actual FidelityFX DLL execution and target-game validation
remain required. No measured FPS gain or confirmed cutscene-crash cure is claimed.

## Changed behavior

1. `before_present` uses the movie flag supplied by the host instead of replacing
   it with `false`. This restores the existing movie-entry retirement and ordinary
   presentation path. The upstream `LEILA_MOVIE_GATE` control and its detection
   heuristics are unchanged. A game-rendered cutscene is not necessarily a movie
   plane, so this is not a general detector for every cinematic camera cut.
2. An entering-movie host submission wait is performed before taking the FSR
   state mutex. The movie transition is marked complete only after successful
   retirement, allowing a returned failure to be retried on a subsequent frame.
   A transition log records the movie flag, frame identity and provider class.
3. Integration-side history resets apply to both the legacy and ML providers.
   The first frame, a context retirement, and frames following absent input,
   disabled generation, failed preparation or failed configuration request a
   reset. The game's camera-reset flag remains effective too.
4. Retirement runs disable, drain and destroy in order. Any returned API failure
   stops subsequent operations and retains the actual callback owner. Destruction
   errors are now checked. An absent generation context is a successful no-op.
5. Normal `ResizeBuffers` is reached only after successful FSR retirement. A
   retirement failure uses the host's existing one-second swap-chain retry
   backoff. Settling and retirement are inside that backoff too, avoiding repeated
   expensive attempts on every incoming frame while a returned failure persists.
6. Diagnostic shutdown retains the swap-chain/presenter and callback storage
   when retirement or swap-chain destruction fails. It does not continue to
   drop the presenter or shut down Streamline underneath retained callbacks.

## API contract

The packaged provider is pinned by the launcher build to FidelityFX SDK 2.4.0.
The integration already uses `ffxDispatchDescFrameGenerationPrepareV2` and its
version structures. AMD documents that `PrepareV2.reset` is used by the frame
generation implementations; the older `unused_reset` field was ignored. Thus the
existing ML-only restriction is not required for this API.

AMD also requires disabling generation/UI composition and draining consumers
before destroying the generator. Its documentation identifies unsynchronized
context calls as a source of access violations, artifacts and destructor waits.

- [Frame Generation API: reset, shutdown, thread safety and lifetime](https://gpuopen.com/manuals/fsr_sdk/techniques/frame-interpolation-api/)
- [Frame Generation proxy swap chain](https://gpuopen.com/manuals/fsr_sdk/techniques/frame-interpolation-swap-chain/)

The patch preserves `allow_async_workloads = false`. Enabling optical-flow and
interpolation overlap requires a separate, proved resource-content lifetime
contract and matched context-creation flags. Object retention alone does not
prevent overwriting or aliasing the depth, motion and HUD-less color inputs.

## Portable regression fixture

The fixture includes the same `fsr/lifecycle.rs` module used by the production
adapter. It requires Rust, but no GPU, Windows libraries or third-party packages.

```sh
rustc --edition=2024 --test tests/fixtures/fsr-lifecycle.rs -o fsr-lifecycle-tests
./fsr-lifecycle-tests
```

Seven tests pass. They cover ordered disable/drain/destroy, failure at each API
stage, retained callback-owner identity and drop timing, a successful retry, an
absent context, initial and resumed history, camera cuts and explicit retirement.

These tests exercise returned failures. They cannot bound a foreign provider call
that never returns. The one-second backoff is between returned failures; it is
not a timeout for `ffxConfigure` or `ffxDispatch`. No cross-thread cancellation of
a running provider call has been introduced.

## Required Windows acceptance run

Use matching baseline and candidate builds, game build, save, shader cache,
graphics configuration and driver. Keep the ordinary game rendering unchanged.

1. Check the engine with the normal and diagnostics/bench-remote features, then
   build against the pinned provider DLLs. Run the existing swap-chain retry test
   and the new lifecycle tests on Windows as well.
2. Exercise ordinary gameplay, a detected movie plane, movie exit/skip, a missing
   input frame, resumed gameplay, FG off/on, camera cuts and swap-chain
   size/format changes. Record FFX prepare/configure return codes and context /
   input frame identities. Check legacy FSR as well as the ML path where available.
3. Confirm a failed disable/drain/destroy does not permit `ResizeBuffers`, drop the
   presenter or release callback storage. The portable helper covers ownership
   and ordering; a Windows fault-injection boundary must also cover the host
   call sites and real API bindings.
4. Verify reset is asserted on the first eligible frame after a discontinuity,
   then clears after successful enabled configuration. Compare captured images
   through the transition and confirm matching depth/motion/color frame identity.
5. Collect the real crash report and DRED/device-removal evidence if the reported
   skip still fails. Record render-cutscene versus detected movie-plane state;
   the former may follow a different path.

## Follow-on work

- Verify and, if needed, unify external context synchronization across all direct,
  published and worker presentation paths. A mutex must not be held while waiting
  for a worker that needs that same mutex.
- Audit the pre-existing stale-context path, which still settles host work while
  holding the FSR state mutex. This patch moves the newly restored movie wait
  outside that mutex, but does not claim to complete every lock-order audit.
- Capture actual resource-content ownership: the FSR input path may retain an
  object whose aliased contents can be overwritten before Prepare consumes it.
  Compare preparing at input production against correctly fenced snapshots.
- Extend failure reporting to preserve the actual error/phase, provider version,
  shader/input identities, child exit status and GPU removal details. A generic
  host failure exit code is not sufficient to infer device removal.
- Build an FSR-specific transition/performance probe. The existing DLSS-focused
  probe with a settle on every frame does not measure async FSR overlap.

These corrections target lifetime safety and temporal continuity. Any improvement
in real-frame time, displayed pacing or cutscene stability must be measured on
the Windows/Radeon system before being presented as a performance result.
