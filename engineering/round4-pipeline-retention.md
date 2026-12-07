# First-use graphics pipeline retention

`Pending` objects previously shared work through a weak interner. The early-list
map owns pipelines known at adoption time, but a newly encountered pipeline is
only recorded as used later. If the title releases its first object before the
next equivalent adoption, that live driver PSO can disappear despite being useful
again. A disk library can reload it, which still calls driver pipeline creation.

This change retains up to 1,024 additional ready graphics `Pending` owners that
the draw path has requested, and consults those full identities during adoption.
Masked pixel variants now also use the existing complete-key adoption path.
Translation settings, full source digests, stage, masked state, complete graphics
state and refusal policy remain part of identity. The hash is memoized only on
that immutable Pending. The process-wide device lifetime is unchanged.

It is not an all-pipeline preload: failed, still-compiling, deliberately refused
and compute pipelines do not enter this extra cache. Existing early-list owners
are not duplicated. A request for a ready pipeline is not proof that a later
command was submitted; this retention hook makes no such claim.

Hot draw calls update an atomic last-use frame rather than taking the cache lock.
At capacity admission examines at most 32 ring entries. Owners used within 120
frames are protected, and a full hot cache bypasses extra ownership. Each live
Pending attempts admission once to avoid repeated failed scans; evicted retained
owners are eligible again. A later title recreation can create a fresh candidate.
This deliberately prioritizes bounded work over maximizing retention coverage.

Extra ownership requires at least 6 GiB of sampled system-memory headroom and no
host-pressure signal. A once-per-second present-time DXGI sample requires at
least 512 MiB of local budget headroom, below 85% use to begin retention and below
90% to continue. Unknown budgets disable it. GPU budget queries never run in a
draw or compiler worker. Pressure releases this cache's references while title
and submitted-command owners retain their normal lifetimes and fences. Driver
object destruction runs outside the membership lock.

`LEILA_PIPELINE_DRAWN_KEEP=0` disables the extra cache; the default is 1,024 and
explicit sizes are capped at 8,192. It also respects disabled pending sharing.
There is no normal-use launcher setting to configure. Power-of-two hit/admission
logs let the existing automatic report show whether this path was exercised.

The six portable production-policy tests cover full identities, equal-key
ownership, title release, pressure release, zero limits, bounded sweep progress,
hot/cold admission, repeated clear and DXGI headroom hysteresis. A seventh native
integration test uses actual Pending construction and the production weak
interner to verify recreation and graphics-state separation without inventing a
driver result. Native Windows source compilation and existing pipeline tests
remain required; actual Radeon PSO reuse, memory cost and frame-time benefit need
an in-game report.
