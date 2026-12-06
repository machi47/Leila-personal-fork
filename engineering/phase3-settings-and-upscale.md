# Settings ownership and native upscale completion

## Settings corrections

The F1 lighting row `FACE RELOCATION AND HEAT HAZE` previously assigned all of
`LEILA_LEAVE_OUT`, although the row owns only two built-in shader hashes. Its
toggle and save now change only those two hashes. Saving re-reads the latest
file, preserving externally added quarantines and intentional external removals
of unrelated hashes. An unrelated custom hash no longer adds a misleading
third on/off choice. A partially enabled built-in pair remains a custom choice.

`play::set_restart` preserves the original CLI in `LEILA_MENU_ARGS`. On an F1
restart, old `--set LEILA_BVH_BUILDER=1` and `LEILA_HW_RT=0` formerly applied
after the newly saved `LEILA_MENU_RT=hardware`, silently undoing it. Restart
settings now yield to explicitly saved controls for their concrete switches.
Fresh command-line launches retain `--set` priority; unrelated diagnostic and
performance switches survive the restart. Explicit saved empty values remain
intentional unsets.

This is a source fix, not a change to the player's selected quality. The
launcher companion change belongs to the main application patch: it emits
explicit off/software RT state and clears its own old F1 RT key on a fresh
launcher start.

Verification: the portable FSR/settings fixture has 26 passing tests, including
five new ownership tests. Two additional Windows regression tests exercise
the actual menu file merge and `play::settings_for_start` integration; they
require the Windows test run. Native gameplay has not been measured here.

## Native FidelityFX SR completion

`list::external` returns acceptance of work into a title recording. Its callback
returns whether the translator must restore the title's D3D state. Neither
boolean is a native provider success result. The previous native SR wrapper
reported acceptance as `FFX_OK` and had no submitted failure marker. A previous
unconsumed depth/motion pair could therefore remain eligible after a newer
native SR dispatch had failed.

The replacement carries separate **Queued, Recorded, Fallback, Failed, and
Discarded** outcomes. A synchronous native error returns its actual error code;
a deferred acceptance remains queued until the recording worker runs it.
The worker publishes an output only after successful native recording or the
explicit spatial fallback. Each command list retains all native SR outcome IDs,
including multiple contexts or multiple upscales on one list. Normal submission
consumes the records, while reset, drop, and recovered-empty Close mark erased
recordings discarded. Superseding the FG annotation does not discard native
commands that remain in the list.

Submitted failed/fallback inputs invalidate older unconsumed FG inputs. The next
valid frame resets interpolation even if no Present occurred during the gap.
Native SR also forces its own history reset after missing, dropped, or failed
work; its actual reset flag is carried into the FG camera metadata. Reset
consumption uses an atomic swap before dispatch so a concurrent invalidation
cannot be overwritten by a successful provider return.

When the translator cannot prepare SR inputs **before calling the provider**, it
can record a bilinear color-to-output fallback using its known resource states.
That path never publishes temporal FG inputs. The fallback previously reused a
modulo-32 descriptor heap without a completion fence. Each fallback now retains
its tiny descriptor heap, input, and output through the existing command-list
retirement mechanism, eliminating descriptor overwrite while work remains in
flight. The pipeline/root signature remain cached.

An error returned after entering the native provider is different: it may have
already changed command-list or resource state. This patch does not append an
unproven fallback to those commands. It records the error, publishes no new SR
output, disables interpolation for that input, and requests a reset on the next
provider dispatch. The existing base output may consequently remain stale or
partial. Proving recovery from arbitrary provider failure would require an
isolated recording/rollback contract or verified provider error semantics; that
is a remaining native validation issue, not a claimed FPS improvement.

The normal automatic log records provider identity, input/output dimensions,
periodic outcome samples, failure counts, and specific FG refusal reasons.
Dimension changes cannot create a per-frame logging flood: the submission
sample is rate-limited to one per two seconds, and failures use bounded
first/power-of-two reporting. These are
recording/submission observations; they do not assert GPU completion.

The independent phase recorder now includes `fsr_super_resolution` around the
actual provider callback, with the frame and upscale IDs. A callback that blocks
can therefore appear in `phase-state.json` without another completed frame.
Its inclusive CPU wall time includes the PC context lock and dispatch call;
it does not measure the GPU execution of the upscaling commands.

## Observed statistics

The panel now shows successful PC FSR SR render dimensions and the actual
provider name returned by the SDK query. Failed or spatial-recovery SR has an
explicit status. No sample is labeled `NO HOST SAMPLE`; it no longer implies
that the title's own upscaler necessarily succeeded. The output row uses the
actual current presentation dimensions. DLSS's recent-success timestamp moves
after its successful evaluation rather than before it.

`GPU BUSY` becomes `GPU QUEUE EST`, and the F1 help explains that the value is
queue occupancy estimation, not timestamped GPU execution. `CPU GPU WAITS` can
overlap that estimate and other waits. These values must not be added together
or used alone to assert a hardware GPU bottleneck.

The mini HUD reports FidelityFX's **target 2x** without inventing a displayed FPS
by multiplying the host rate. The window caption reports the observed host
rate. DLSS multiplication remains explicitly marked as an estimate, and the
panel no longer labels every FidelityFX frame-generation provider as FSR 3.

Eight additional portable completion/reset tests bring the fixture to 34 passing
tests: deferred native error propagation, dropped work, spatial-fallback input
policy, erased-recording reset, and the failed-input/next-good-input history
boundary, native-error reset, concurrent reset preservation, and explicit
title-reset consumption. Added Windows GPU tests also cover the corrected panel/HUD strings
and layout. Actual provider execution, image quality, and measured frame-time
change remain Windows native-run validation.

Validation evidence: the Windows engine and GPU unit-test targets passed type
checking with only the existing `Bench::start` unused-function warning. The
final extraction of the already checked native reset operation into its pure
helper and the two-second log-rate bound will be included in the integrator
check. The portable suite executes all 34 tests successfully.

### Native CI panel layout correction

Native Windows CI exposed a one-pixel overflow in the provider row's original
23-character assumption at 100% scale (245 measured pixels for 244 available).
The panel now retains provider metadata until drawing, then measures the actual
GDI font, label, gap, panel width, and scale. Long names receive a measured
prefix plus `...`; the combined value is checked again against the available
pixels. Short identities remain complete, and the unmodified provider identity
remains in the log.

The original failing native test remains a gate. It exercises the production
resolver at all existing scales plus 400%, normal and slightly narrower panel
widths, and numeric, wide-glyph, realistic long, short, and empty provider names.
Other metric rows still have to fit without this provider-specific resolution.
This correction requires the integrator's native Windows run; no GDI or GPU
execution is claimed from the Linux source check.
