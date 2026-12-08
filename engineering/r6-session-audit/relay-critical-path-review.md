# Relay readback critical-path review

## Disposition

The source confirms a coupling between submission admission, GPU readback, and CPU landing. It does **not** establish that the assignment `ahead = line().target` causes a fence wait, that reaching the 256-list cap necessarily drains all GPU work, or that enabling the separate copy queue is a safe performance repair. Preserve the current executable and treat `LEILA_RELAY_COPY=1` / a larger cap as separately identified experiments.

Reviewed engine: `20bea03f6846c52d7fa3a3b4c1440c9344e16123` in `/workspace/scratch/7aa340f4b01d/leila-engine`. Source references below use that tree. No runtime source was modified for this review. The target-machine RGP and r64/r67/r68 observations were not reproduced here.

## What the source actually does

| Claim | Source-backed result |
| --- | --- |
| `ahead = line().target` waits for newer work | Incorrect. `ahead` is assigned at `crates/leila-gpu/src/host.rs:7982` and consumed by `f.had.fetched(...)` at line 8099. It is fetch-history bookkeeping. The actual wait is on the relay fetch's own fence at line 7988. |
| The main-queue fetch waits behind newer graphics work | Supported for work already submitted to that queue before the fetch. The direct-queue branch executes the readback list on `self.queue`, signals its readback fence, and waits for it (`host.rs:8024–8035`). Work submitted after the fetch need not complete for that fetch. |
| The original producing flight has not completed when the fetch starts | Incorrect. The relay worker selects the completed prefix using `host.fence.GetCompletedValue()` and `landable(...)`, or waits for the outstanding flight fence before trying again (`host.rs:5994–6051`). |
| Hitting 256 lists forces a full drain | Conditional. The default cap is 256 (`host.rs:4515–4519`). With `relay_exact()`, `send_late` waits for `line.lists < late_most()` (`host.rs:8536–8537`); the other cap branch calls full `settle` (`8538–8539`). The CLI selects `LEILA_RELAY=2`, which selects the exact branch when relay is active (`apps/leila/src/play.rs:20`; `host.rs:4312–4315`). |
| Submission admission is tied to CPU landing | Supported. The count includes the batch removed for landing; it is recomputed only at the end of `relay_land`, after fetched bytes are merged, title writes/signals are published, and flight resources are retired (`host.rs:8189–8289`). The cap wait can therefore remain blocked after the producing GPU fence has completed. |
| This explains the reported 49% GPU idle | Plausible mechanism, not established attribution. Source inspection cannot identify the duration or frequency of these events in the reported capture, or exclude other dependencies. |

The cap is checked in `send_late`, the submission path. Calling this solely a “sender-thread cap” obscures the split-send configuration and the distinction between submission admission and the separate `sender()` worker.

## Where the AMD setting came from

`launcher/src-tauri/src/launch.rs:250–268` injects `LEILA_RELAY_COPY=0` for AMD. Blame attributes this block to the imported `82424d15e4933df258169c953ff1a9598ddd549a` (“Leila V2”), before this repair session. The code contains no rationale or linked AMD correctness evidence. The performance runner repeats `LEILA_RELAY_COPY=0` at `performance-kit/Start-Leila-Performance.ps1:404–415`.

The engine CLI default is instead `LEILA_RELAY_COPY=1` (`apps/leila/src/play.rs:21`); the low-level host setting enables the queue only when the environment value is exactly `1` (`host.rs:4317–4320`). A requested copy queue can also fail creation and fall back to the drawing queue (`host.rs:7690–7704`). Requested configuration alone is therefore insufficient evidence of which queue executed a run.

## Why a producer-fence wait alone is insufficient

The current copy-queue branch fetches the same mutable `shadow.buffer` used by title work. It has no immutable source snapshot or new per-range ownership lease in `relay_card_back`. Completion of flight N establishes that N finished; it does not by itself prevent a later flight from changing the fetched bytes during a separate-queue copy.

This is a concrete concern already represented by `host/torn.rs:196–225`: `a_piece_caught_in_between_is_fetched_again` models a later flight temporarily changing a piece and restoring its final value. Without the additional check, the CPU can retain that intermediate value because the later flight's final hash is unchanged. This is a source model, not a new native AMD failure demonstrated by this review.

`LEILA_FETCH_CHECK` is opt-in (`host/torn.rs:6–8`). Its `Check::done` marks suspect pieces for subsequent fetching (`93–100`); it does not reject the current bytes before landing. Consequently, turning this check on is not a substitute for a source-lifetime and writer-exclusion protocol.

## Narrow follow-up

No small source edit was established as a safe complete repair in this audit. Changing `ahead`, lifting the cap, or merely adding a wait for the already-completed producing fence does not resolve the ownership issue.

A concrete next implementation should use a producer-owned immutable capture, recorded in the producing command stream and retained until readback and CPU publication finish. A separate copy queue could then read that capture after the producer fence while later graphics work modifies the original buffer. Captured payload, slot retirement, GPU states, bounded allocation, CPU-write precedence, and publication stamps must remain tied to that producing version.

There is already an opt-in starting point: `LEILA_LAND_CAPTURE` (`host.rs:3672–3679`), capture consumption in `relay_card_back` (`7823` onward), and `land_captured` (`7754–7799`). This existing path can bypass an additional relay fetch for captured pieces. Its capture coverage, slot ownership, and target cost should be established before extending it or changing defaults; this review does not qualify that entire path.

Preserve the reported experiments with their exact executable and effective settings. They can test the performance hypothesis, but an FPS change alone cannot qualify concurrent reads of a mutable source.
