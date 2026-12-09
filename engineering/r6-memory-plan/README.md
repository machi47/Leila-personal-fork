# R6 memory and scheduling: focused continuation

Reviewed 9 December 2026 against fork **686987fa690be7ac7ac0c46eec78ac48346cdbaf** and reconstructed M19 engine tree **dcdb6aba985ea30d9fdc4753205c0ba07776fa6a**. This revision narrows the assignment after the user's pasted report of the resumed M10 implementation. It contains no new Windows build or gameplay result. Source identities and limits remain in [evidence.json](evidence.json); primary hardware/API references are in [RESEARCH.md](RESEARCH.md).

## 1. Finish the current M10 candidate

**Preserve the compiled sharing patch. Require correct ownership behavior, not this review's preferred object layout.** The continuation reports the registry, address conversion and cleanup implemented, 133 focused tests passing, and five full-suite failures being checked on the base. That new implementation has not been published in the source reviewed here. The older source findings identify specific checks; they do not prove those problems remain in the local patch.

The necessary behaviors are:

- If A and B alias the same physical bytes, a pending GPU write stays attached to the old allocation when A is unmapped/reused. B receives the right result; the new A is untouched.
- CPU updates through either alias and bulk/ahead refresh ranges are preserved. The exported `watch::lost` only logs, and `nothing_new_all` / `nothing_new_with` have range paths beyond scalar canonicalization. Check the current patch's handling of those cases.
- Complete the already planned same-save native comparison with identical rendering settings. Report actual sharing coverage and net frame time.

A shared Arc and first-view canonicalization are acceptable if they satisfy those behaviors. Separate view/backing structs, an owned mapping and new address types are possible implementation tools, not acceptance requirements. Reuse the existing tests; add only a missing check that resolves a concrete ownership risk. Do not restart the working candidate merely to match the earlier design sketch.

Keep the defragmenter fix and the current local engine. Export the finished sharing patch, early-compute change (`776c86c`) and physical-run helper (`981c083`) with their real parent/patch order. The older reconstructed engine is an audit reference, not the implementation base.

## 2. Next bounded candidate: bypass mapped GPU_UPLOAD loose windows

### The source mechanism

`host.rs::mapped_card_buffer` creates GPU_UPLOAD storage. `shadow.rs::window_mapped_for` can select it for loose windows, and `made_window` stores that mapping in `Shadow.data` with `mapped=true` and no separate Card mirror. GPU-written mapped windows have CPU snapshot/merge/landing routes through `writing`, `relay_merge` / `differing`, and `land_back` that read this pointer. Ordinary Card mirrors already have cached CPU storage; this finding does not apply to every mirror or mapped buffer.

The mapped-window selection checks capacity, capability and budgets. `made_window(start, len)` has no immutable usage/lifetime classification. Therefore 'just keep GPU_UPLOAD for upload-only windows' is not an implemented small fix: later writes, remaps and alias use must also be accounted for. An initial access or an `allow_uav` bit is insufficient evidence.

### The alternative already exists

**For the next candidate, use the existing `LEILA_WINDOWS_BAR_MB=0` policy instead of constructing another mirror subsystem.** `window_mapped_most` parses this setting; zero makes `window_mapped_for` return `None`. This is a startup allocation policy: use a fresh process. It bypasses mapped-window creation and lets `made_window` use its existing alternate allocation paths.

Relevant published source is in [shadow.rs](https://github.com/machi47/Leila-personal-fork/blob/686987fa690be7ac7ac0c46eec78ac48346cdbaf/engine/base-d/crates/leila-gpu/src/shadow.rs): `window_mapped_most`, `window_mapped_for`, `made_window` and `buffer_sides`. The audited reconstructed M19 anchors are recorded separately in evidence.json.

**The fallback is not guaranteed to be DEFAULT VRAM plus a WB mirror.** In-place placement, admission, `card_late`, page-buffer policy and allocation failure can select other backing, including system/shared memory. Its ordinary window cap also differs: `default_window_card_mb` selects 2560 MiB for budgets above 12 GiB and below 20 GiB, whereas mapped windows can default to 4096 MiB. Preserve the control's combined configured window allowance in this comparison: set `LEILA_CARD_WINDOWS_MB` to its effective ordinary plus mapped caps. If those inspected defaults are active, that is 6656 MiB with mapped windows at zero; use the actual launch values when overridden. This preserves the sum of the capacity limits, not actual placement. Do not raise budget percentages or disable residency safeguards to force a match; other admission decisions still apply. Preserve the global memory budget and use the existing allocation ledger to establish which representation actually ran. Do not mistake a spill caused by a different cap for evidence that cached CPU mirrors are slow.

After finishing the active M10 comparison, hold its result and every rendering setting fixed and make one bounded native comparison of this backing policy. Reuse the existing harness and counters; no new profiler, switch matrix or literature survey is required. Extend only if an unresolved result actually warrants it. This tests the net policy effect, including copies and placement, rather than isolating CPU-read latency.

If the existing alternative gives a repeatable useful gain with correct output, promote that proven policy for the covered configuration. If it is neutral or worse, retain the current default; use the existing placement/coverage result to determine whether the intended alternative actually ran. A changed placement result does not close the CPU-read question. Do not spend a usage cycle on a new CPU-mirror architecture without additional concrete evidence. A future selective mapped-window policy needs explicit lifetime/access handling; it is not part of this first candidate.

### What the evidence does and does not establish

- The [placement note](../r6-closure/DEFRAG-AND-PLACEMENT-2026-12-09.md) reports **2.4–2.9 GB** of mapped loose windows. The earlier [M10 experiments](../r6-closure/M10-PHYSICAL-IDENTITY.md) identified **535–572 MB** of single-section aliased registered buffers. That is potential coverage, not proof that all of it matches the final sharing eligibility. The first M10 slice excludes loose windows.
- The older 78% alias-reread attribution cannot be assigned wholesale to the narrow M10 slice. These observations come from different runs and allocation classes.
- Mapped-window footprint is not bytes read per frame or milliseconds saved. The fallback can add RAM/copy costs and does not automatically free 2.4–2.9 GB of VRAM.
- No record of this zero-budget comparison was found in the relevant published notes/scripts searched at the reviewed commit. A matching existing local result should be reused if available.

## 3. Defer the broader redesign

The original ideas remain: share one GPU backing for the same physical bytes; keep CPU bookkeeping in cached RAM; avoid alias-induced landing and unrelated waits; reclaim proven duplicate/slack allocations and place the live working set deliberately.

Do not bundle demand landing, fence narrowing, submission-lock changes, compute-queue execution and texture migration into the current candidate. A global latest-submission fence cannot safely be removed without preserving overlapping-writer ordering. The [original detailed review](https://github.com/machi47/Leila-personal-fork/blob/2f378e84e85dbcbac30dca6b5a52be1e86ac1f6f/engineering/r6-memory-plan/README.md) remains reference material for a demonstrated follow-on need, not the next allowance cycle's checklist.

## Performance and quality accounting

The M10 note reports n077 landing-off at **46.11 → 44.36 ms**, a **1.75 ms** reduction, approximately **21.69 → 22.54 FPS** using reciprocal mean frame times. That diagnostic omits visibility work and is not a deployable optimization or a universal memory ceiling. Its raw phase data and effective settings were not published.

The claimed 8–10 ms memory budget combines native idle, older 1440p replay copies and barrier attribution; it is not a demonstrated nonoverlapping native savings budget. At 46.11 ms, five additional rendered FPS requires about **8.64 ms** removed from the critical frame interval; ten requires about **14.55 ms**. Neither the first M10 slice nor the mapped-window source finding establishes that saving.

Use confirmed **3840×2160 internal resolution**, rendered frames with frame generation excluded, and identical defragmenter/rendering settings across each comparison. Existing RT/heat-haze omissions remain quality limitations; do not label that configuration the user's highest-quality target. Preserve the user's Play settings.

This revision supplies a bounded implementation decision and removes an unnecessary architectural prerequisite. It does not claim new FPS, correctness qualification or a completed runtime patch.
