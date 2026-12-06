# Next optimizations after implementation round 2

This is an additional source-grounded queue, not a list of measured FPS gains.
The implementation boundary is recorded in
[IMPLEMENTATION-ROUND-2.md](IMPLEMENTATION-ROUND-2.md); the original 22 tickets
remain in [WINDOWS-PERFORMANCE-HANDOFF.md](../WINDOWS-PERFORMANCE-HANDOFF.md).
The 32 items here make the next changes small enough to implement, test and
reject independently. Some are narrower steps within an unfinished original
ticket, rather than claims that the original ticket has already been completed.
The broader Space/history checklist has additional older items beyond those 22
formal IDs; this new queue does not replace their separate status crosswalk.

All engine paths are relative to the **resolved engine**. `GPU/`, `SH/`, `HLE/`,
`LOAD/`, `CORE/` and `PIPE/` below abbreviate `crates/leila-gpu/src/`,
`crates/leila-shader/src/`, `crates/leila-hle/src/`,
`crates/leila-loader/src/`, `crates/leila-core/src/`, and
`crates/leila-pipeline/src/`. These are source navigation prefixes, not new code
packages. Main-repository paths beginning `launcher/` are literal fork paths.

Every item is **proposed and unimplemented** unless its status explicitly says
that a prerequisite already exists. No item below asserts that hardware parity,
gameplay stability or a frame-time improvement has been demonstrated. Select
work by observed critical-path cost and correctness risk, then keep scene,
provider, RT coverage, build identity and capture overhead equal for comparisons.

## Software traversal, shader representation, and useful GPU evidence

### N01 — Shorten decoded BVH box live ranges

**Status:** Proposed; exact u32 address construction already exists.
**Source:** `SH/emit/intersect.rs::bvh_boxes` materializes all child coordinates
and merge phis before intersection tests. **Implementation:** emit child-sized
coordinate/test groups, or place the intersection work within the wide/half
branches so unrelated coordinates need not stay live together.
**Interaction:** address/page guards, floating arithmetic order and child sorting
must survive; a compiler schedule with fewer live values can still increase
branches. **Acceptance/fallback:** compare all hit fields for half/wide nodes,
child masks, NaNs, signed zero, equal distances and page boundaries, then inspect
Radeon VGPR/spills and GPU duration on observed hot hashes. Keep the current
lowering when semantics differ or register/timing results do not improve.

### N02 — Reuse ray invariants across node tests

**Status:** Proposed. **Source:** `SH/emit/intersect.rs::bvh_triangle` rebuilds
dominant-axis selection, permutation and shear; `bvh_boxes` reclamps inverse
directions. **Implementation:** cache expressions by SSA ray identity and a
proven dominating block, with invalidation when the ray or transformation changes.
**Interaction:** instance transforms, divergent paths, loop-carried ray mutation
and register reuse make a register-number cache incorrect. **Acceptance/fallback:**
exercise changed rays in loops, nested instances and divergent joins; compare
distance, primitive/instance IDs, barycentrics and ordering against the unchanged
path. Require reduced driver instructions or repeated GPU-time benefit on hot
shaders; retain local recomputation wherever dominance is unknown.

### N03 — Carry node-page mapping proofs through wide-node loads

**Status:** Proposed. **Source:** `SH/emit/intersect.rs::bvh_second_words`,
`bvh_memory`, and `SH/emit/lower.rs::memory_near` distinguish within-page and
crossing-page accesses. **Implementation:** carry an already-proven mapping with
the exact node-address SSA value and reuse it for eligible second-half loads.
**Interaction:** low/high carry, pointer tags, page generation and an unmapped
second page must remain distinct; fewer handles can alter register pressure.
**Acceptance/fallback:** test 0xff80/0xffc0 boundaries, wrap, invalid mappings and
remaps, then compare node bytes and complete intersection output. Measure mapping
loads/live handles and GPU time. Any incomplete proof uses current page lookup.

### N04 — Retain proven packed-half chains internally

**Status:** Proposed; native Half emission remains absent. **Source:**
`SH/emit/lower.rs::{packed_src,packed16,round_half}`, `lower/round16.rs`,
`emit/bitcode.rs::TypeDef`, and `emit/shader.rs`. **Implementation:** add native
Half type/casts/feature metadata first, then retain selected half lanes across
proven chains instead of repeated pack-to-u32/f32 reconstruction.
**Interaction:** capability, rounding modes, denormals, signed zero, NaN payloads,
modifiers and intermediate FMA rounding constrain eligibility.
**Acceptance/fallback:** exhaust all unary half encodings, use stratified
binary/FMA and mode-join tests, require Windows DXIL/hardware readback and temporal
images. Unknown joins or observable conversion differences keep the expanded
path; source IR size alone does not enable the change.

### N05 — Join bounded compiler census to sampled hot identities

**Status:** Proposed; bounded pipeline sampling and reporting outside queue
submission locks are already implemented.
**Source:** `SH/emit/bitcode/census.rs::note`,
`GPU/pipeline.rs::Shader::translated`, and `GPU/cardmeter.rs` sampled reporting.
**Implementation:** retain bounded operation/expansion summaries keyed by full
shader/stage/variant identity and report those associated with observed hot
pipelines; make cold translation and disk-cache provenance explicit.
**Interaction:** the existing census TLS queue also needs a bound, and warm-cache
runs cannot pretend a missing census means zero operations. Keep formatted
reporting and output out of queue-submission critical sections.
**Acceptance/fallback:** high-cardinality and warm-cache fixtures preserve bounds,
unknown markers and variant separation; measure diagnostics overhead. Overflow
becomes explicit aggregate counts, not unbounded dumps or cache-key churn.

### N06 — Report GPU timestamps in their producer clock domains

**Status:** Proposed; producer-fence retirement is already implemented.
**Source:** `GPU/cardmeter.rs::Meter.frequency`, timestamp conversion, and
`cardmeter/retirement.rs`. **Implementation:** associate each actual producer
queue's frequency/domain with samples; remove the legacy ten-second duration cap
using checked/saturating conversion and explicit invalid-clock observations.
**Interaction:** simultaneous queues and repeated submissions cannot be unioned
as if they share a calibrated timeline. **Acceptance/fallback:** fake differing
frequencies, reversed/zero/very-long timestamps and independent producers have
specified outputs; native tests verify real queue clocks. Report per-domain
durations and unknown cross-queue relationships until calibration is available.

### N07 — Rank bounded traversal-recognition refusal shapes

**Status:** Proposed. **Source:** `SH/emit/rayquery.rs::{analyze_bvh32_structure,
analyze_bvh64_structure,finalize_candidate,classify_live_outs}`.
**Implementation:** aggregate a bounded reason/shape/live-out classification with
full shader identity, then join it to observed hot samples before extending one
recognizer shape. **Interaction:** settings/cache identity and dynamic callbacks
matter; a refusal reason is not enough to reconstruct arbitrary shader semantics.
**Acceptance/fallback:** negative fixtures retain refusal for side effects,
unknown attributes, unmatched loop exits and callback behavior; successful
recognition matches all outputs. Overflow stays explicit and raw shader bodies
stay out of automatic reports. Unproven shapes retain existing behavior.

### N08 — Preserve valid software structures during partial hardware coverage

**Status:** Proposed architectural work; complete hardware traversal remains open.
**Source:** `GPU/hwrt.rs::requested`, builder selection, and
`SH/emit/intersect.rs::bvh_miss`. **Implementation:** track separate current
software/native structure generations and build/refit dependencies so a dispatch
can use an actually valid fallback when lifting is incomplete.
**Interaction:** duplicate acceleration structures consume memory and build time;
geometry aliases, alpha callbacks and masks need the same semantic version.
**Acceptance/fallback:** mixed lifted/unlifted dispatches, refits, transforms,
callbacks and address reuse preserve every hit field and expected lighting.
Measure combined build/traversal/memory cost. Keep the faithful software workload
until hybrid validity is proven; synthesized misses are not an accepted shortcut.

## Texture preparation, transfers, and memory ownership

### N09 — Cache immutable source-span geometry

**Status:** Proposed; selected-span planning already exists. **Source:**
`crates/leila-formats/src/texture.rs::Layout::{affected_subresources,selected_source_spans}`
and `GPU/texture.rs::Staging::part`. **Implementation:** build a compact immutable
geometry plan once for the layout/first-subresource/resource serial, and select
from it during refresh. **Interaction:** packed tails, arrays, rebased views and
configured XOR geometry must preserve exact identity; caching cannot retain old
mapping validity. **Acceptance/fallback:** differential planning across supported
layouts and boundary writes matches the current planner, with bounded plan
memory and lower CPU planning time. Changed/unsupported geometry rebuilds or
uses the existing planner.

### N10 — Avoid rereading write-combined staging for snapshots

**Status:** Proposed. **Source:** `GPU/texture.rs::Staging::detile_selected`,
`PreludeUpload::finish_refresh`, and `GPU/texture/upload_plan.rs`.
**Implementation:** investigate detiling directly into command-list-owned frozen
storage or a bounded write-back intermediate, while preserving unchanged output
state needed by later partial refreshes. **Interaction:** first initialization,
empty updates, snapshot budget and multiple in-flight versions make a second
whole-texture cache an expensive default. **Acceptance/fallback:** complete
readback parity with source overwritten before recording, bounded peak bytes,
and lower combined detile/snapshot/upload time. Preserve the current immutable
snapshot path if extra bookkeeping or storage erases the benefit.

### N11 — Establish ownership for address-created sampled views

**Status:** Proposed eligibility expansion. **Source:**
`GPU/resource.rs::at_title_address`, `texture.rs::PreludeUpload::selection_safe`,
`HOST_WRITTEN_PLACED`, and `SEEDS`. **Implementation:** connect selected content to
the existing backing/view/serial provenance instead of inferring ownership from
an address. **Interaction:** render-target aliases, format reinterpretation,
host copies and queued older consumers can invalidate apparently unchanged data.
**Acceptance/fallback:** overlapping format views, CPU/GPU writes, remap/free/reuse
and old queued readers preserve complete output and ordering. Widen selective
upload only for proven ownership classes; all ambiguous views stay full-upload.

### N12 — Enable configured XOR sampled staging through all gates

**Status:** Proposed; portable XOR span geometry is already supported.
**Source:** `GPU/texture.rs::staging`, `resource.rs::{texture_layout,parkable,hosted}`
and `console::current().pipes`. **Implementation:** review the runtime format and
ownership gates together, supply the correct console pipe configuration, and
enable a narrow supported sampled-XOR path. **Interaction:** a valid address
bound does not establish sampling format, aliases, subresource layout or GPU
content lifetime. **Acceptance/fallback:** native byte readback and rendered
parity cover both console configurations, tails, arrays and remaps. Unsupported
formats or uncertain ownership retain existing refusal/full conversion.

### N13 — Batch CPU accessibility checks for sparse source runs

**Status:** Proposed. **Source:** `GPU/texture/incremental.rs::snapshot` calls
`GPU/host.rs::copy_mapped` for each selected run. **Implementation:** add a bounded
range-batch operation through existing ownership/mapping registries to share
eligible accessibility work without bypassing it. **Interaction:** dependencies
may differ by interval; taking one broad lock can wait on unrelated GPU work.
**Acceptance/fallback:** sparse, unmapped, guarded, overlapping and GPU-owned
ranges retain exact copied bytes, required waits and error behavior. Compare
per-run overhead, total waits and CPU time, not only syscall count. Fall back to
the existing per-span operation for uncertain or conflicting ranges.

### N14 — Select rows or blocks inside large dirty mips

**Status:** Proposed. **Source:** current dirty selection in
`GPU/texture/incremental.rs`, `texture.rs::Staging::detile_selected`, and layout
source-span helpers retains whole mip/slice outputs for a changed source part.
**Implementation:** derive conservative tile-to-row/block output coverage for
one narrow layout, then carry that immutable region selection to copy/upload.
**Interaction:** packed tails, compressed blocks, output row pitch, padding and
GPU initialization widen the required region. **Acceptance/fallback:** random
boundary writes compare every byte/pixel including padding and unchanged areas;
measure fragmentation/dispatch cost versus saved bytes. Dense or unproven
coverage falls back to current whole-mip selection.

### N15 — Admit immutable snapshots by likely avoided work

**Status:** Proposed policy experiment; the live byte budget already exists.
**Source:** `GPU/texture/upload_plan.rs::Budget`,
`PreludeUpload::finish_refresh`, and `HostList::upload`.
**Implementation:** use a bounded selection policy that distinguishes mandatory
first initialization from optional sparse-update savings, without permitting a
failed claim to consume pending changes. **Interaction:** pooled rounded
allocation size, old-version retirement and streaming bursts determine actual
pressure. **Acceptance/fallback:** deterministic saturation, fairness and retry
tests show no starvation or missing uploads; native measurements include peak
frozen bytes and total CPU/GPU cost. Keep claim-order admission if complexity
does not improve useful work per allocated byte.

### N16 — Reuse readback copy plans across settlements

**Status:** Proposed; adjacent command joining is implemented. **Source:**
`GPU/host.rs::{joined_readbacks,relay_card_back,card_back}` and
`host/readback_copies.rs`. **Implementation:** retain bounded scratch in the
existing `CardWork`/`RelayFetch` owner, or stream a compatible coalescer, instead
of allocating a new region vector for each batch.
**Interaction:** original piece references, source ownership, CPU landing order
and torn checks must remain intact; scratch cannot be reused by concurrent work.
**Acceptance/fallback:** byte-differential tests cover gaps, source changes,
overlapping destinations and repeated batches; allocator counts and CPU time
must improve. Use the current temporary vector on oversized or concurrent cases.

## FSR presentation, copies, and bounded resource use

### N17 — Validate a smaller FSR proxy backbuffer count

**Status:** Proposed. **Source:** `GPU/host.rs::BUFFERS` and `swap_buffers_for`
currently force eight buffers for FSR. **Implementation:** add a separately
validated FSR-specific count consistent with the pinned provider contract;
measure actual allocation reduction rather than inferring it from nominal image
size. **Interaction:** provider internal buffers, previous-frame completion,
tearing, resize and the host list ring remain separate lifetime concerns.
**Acceptance/fallback:** each actual provider passes off/on, resize, occlusion
and tearing scenarios with unchanged output and pacing; committed memory falls.
Retain the current count on unsupported behavior and do not apply an FSR rule to
DLSS by analogy.

### N18 — Bound presentation-list growth under GPU backlog

**Status:** Proposed. **Source:** `GPU/host.rs::Host::present_placed` appends to
`p.ahead` when `late_free_present` cannot find completed storage; that container
has no local maximum. **Implementation:** use a bounded allocator/list ring with
explicit checked completion and safe fallback/backpressure when full.
**Interaction:** FSR input owners, bar-detector work, resize, errors and device
removal may extend the lifetime beyond a nominal frame count.
**Acceptance/fallback:** delayed-GPU and returned-failure stress demonstrate
bounded list/owner bytes, no deleted-in-use validation errors, and acceptable p99
latency. Reuse only by actual producer completion; ordinary safe presentation is
preferable to overwriting or presenting unexecuted provider preparation.

### N19 — Reduce bar detection on the GPU before readback

**Status:** Proposed; relevant only when auto rectangle detection is enabled.
**Source:** `GPU/streamline/fg_rect.rs::Bars::{copy,read}` copies complete depth
and motion surfaces but searches edge rows for boundaries.
**Implementation:** compute a small per-edge reduction on the GPU and read only
that result with explicit completion and epoch identity.
**Interaction:** depth conventions, formats, changed dimensions, motion noise
and cut/reset logic affect the chosen rectangle. **Acceptance/fallback:** compare
exact rectangles with the CPU reference over cuts and changing motion/sizes,
then measure transferred bytes plus dispatch/readback/wait cost. Keep the current
algorithm for unsupported formats or unclear reductions; this cannot explain a
run where detection was disabled.

### N20 — Use provider UI composition for verified two-plane input

**Status:** Proposed. **Source:** `GPU/host.rs::Host::present_placed`,
`GPU/streamline/fsr.rs`, and the pinned SDK's UI-texture composition interface.
**Implementation:** where the title already supplies a genuine scene/overlay
pair, configure the supported provider composition/buffering mode to avoid a
redundant full-resolution host composite and HUD-less copy.
**Interaction:** alpha convention, scale, HDR/color space, layer association,
provider flags and UI content lifetime need explicit contracts.
**Acceptance/fallback:** compare HUD, translucency, motion and scene pixels in
sync/async modes through transitions, while measuring copy/composite time and
memory. Keep existing composition for mixed/unknown planes; do not infer a HUD
mask from an arbitrary image.

### N21 — Retire obsolete bar-work buffers after verified transitions

**Status:** Proposed. **Source:** `GPU/streamline/fg_rect.rs::Bars::{copy,clear_rows}`
move replaced buffers into `Bars::kept`; `Live` can survive generator recreation.
**Implementation:** epoch-retire superseded readback/upload buffers once both
host use and successful provider retirement are established.
**Interaction:** an unsubmitted or recovered-empty host recording may still hold
references; invalidating layout metadata and releasing storage are different
operations. **Acceptance/fallback:** repeated size/rectangle/context changes
return memory to a stable bound with validation enabled and no stale bar samples.
Retain ambiguous storage until a real completion proof exists rather than
clearing it merely because the UI changed size.

### N22 — Make provider refusal caching complete and retryable

**Status:** Proposed. **Source:** `GPU/streamline/fsr.rs::Live::refused` keys
refusal by display/render size, while creation also depends on formats, flags
and provider identity. **Implementation:** use a complete immutable context key
and a bounded backoff for classified returned transient failures.
**Interaction:** async mode, HUD format, provider selection and partial creation
may affect callback ownership; retry must not create a per-frame allocation loop.
**Acceptance/fallback:** inject returned failures, change one key component at a
time, and verify eligible recovery without stale reuse or leaked live owners.
Permanent unsupported cases remain refused; unknown failure ownership requires
retirement before another attempt.

### N23 — Carry immutable resource descriptions with frame owners

**Status:** Proposed; lower priority unless CPU attribution supports it.
**Source:** `GPU/streamline/fsr.rs::before_present`, color copies, HUD pool and
bar preparation repeatedly query descriptions; `FgSnapshot` already owns known
depth/motion descriptions. **Implementation:** carry immutable descriptions in
the existing owned frame record and reuse validated size/format information.
**Interaction:** resource replacement, different views and generation identity
must invalidate the description together with the owner.
**Acceptance/fallback:** changing/reusing resources never admits wrong dimensions
or formats; count reduced `GetDesc` calls and CPU time. Keep direct description
queries for resources without trustworthy ownership and avoid a pointer-only
global cache.

### N24 — Reuse camera decode only for an unchanged write generation

**Status:** Proposed; relevant to the matching ML-capable path.
**Source:** `GPU/streamline/fsr/camera.rs::record` reads and validates camera
data for qualifying constant-buffer bindings before deduplication.
**Implementation:** reuse a decoded pose only when buffer write generation,
viewport/jitter key and command-list association all match.
**Interaction:** the same address can hold a new camera between frames; FSR input
identity cannot be replaced by pointer equality. **Acceptance/fallback:** mutate
and reuse one address, vary jitter/viewports and reorder lists; every accepted
pose matches fresh decoding. Require reduced attributed CPU work. Unknown
generation or inactive provider retains the current behavior.

## Compilation, shims, modifications, and actionable crash capture

### N25 — Reuse complete shader digests during PSO identity construction

**Status:** Proposed; complete-key sharing is implemented. **Source:**
`GPU/pipeline.rs::shader` already hashes source for interning, while
`pipeline/make.rs::pending_identity` hashes each full container again for each
pending PSO. **Implementation:** store the full immutable digest on `Shader`
and reuse it; cache immutable graphics-state identity where the existing owner
permits it. **Interaction:** stage/mask/link/settings remain separate key parts;
abbreviated display hashes are never substitutes. **Acceptance/fallback:**
identity-equivalence tests cover all graphics fields, NaN bit patterns and
variants; repeated-creation benchmarks show fewer bytes hashed/allocations.
Retain current hashing for mutable or unowned descriptions.

### N26 — Classify translation/driver failures before retry policy

**Status:** Proposed; single-flight publication and existing memory deferral are
implemented. **Source:** `GPU/pipeline.rs::Shader::translated`,
`shader_cache.rs::shader_variant_as`, `pipeline/make.rs::{make_with,settle}` and
`PIPE/shared_work.rs::SingleFlight`.
**Implementation:** preserve typed failure categories for unsupported semantics,
temporary resource pressure, unavailable validation and device loss; allow only
eligible failures to clear/retry under bounded backoff and correct identity.
**Interaction:** a released single-flight entry does not clear a caller's
permanent `OnceLock` failure. Memory permits, draw waits and device lifetime must
agree. **Acceptance/fallback:** injected failure/recovery sequences wake all
waiters, prevent duplicate retry storms and never label missing output ready.
Unknown/permanent failures keep the existing refusal behavior.

### N27 — Preload observed route demand with bounded admission

**Status:** Proposed; existing preload libraries, sibling caps and age boost are
prerequisites. **Source:** `GPU/pipeline/make.rs::{first_use,prefetch,early_start,
warm_siblings}`, `pipeline/library.rs::{note_used,save_preload}`, `compilemem.rs`
and launcher preload retry control. **Implementation:** record a bounded sequence
of actually used complete PSO identities and queue observed upcoming work before
its first draw, with explicit byte/worker/age budgets.
**Interaction:** route/build/settings changes invalidate predictions; compiler
contention can harm gameplay even when compilation is off the caller thread.
**Acceptance/fallback:** cold/warm repeated routes reduce first-use tails with no
extra dropped work, RAM pressure or misleading preload-complete marker. Keep
the existing scheduler when prediction is absent, stale or counterproductive.

### N28 — Add general-worker starvation protection without blocking screen work

**Status:** Proposed; current age promotion is only within the requested queue.
**Source:** `GPU/pipeline/make.rs::Queue::{pop_in,push_as}` and `oldest_aged`.
**Implementation:** give general workers a bounded aged-request quota or measured
priority rule across queues while preserving dedicated screen workers and
required dependencies. **Interaction:** blocked/screen work, long compute jobs,
compile-memory permits and shared requests have different urgency.
**Acceptance/fallback:** deterministic sustained-arrival tests bound eligible
old-request wait without starving screen work; native cold-start/streaming runs
show fewer first-use stalls and no new missing draws. Keep the current priority
order if the broader fairness rule worsens required screen latency.

### N29 — Capture a bounded replay contract for one expensive compute kernel

**Status:** Proposed; shader replacement selection/structural validation exists.
**Source:** `GPU/pipeline.rs::Shader::translated`, pipeline resource binding and
dispatch paths, `shader_cache.rs::save_replacement_contract`, and
`SH/replacement.rs`. **Implementation:** add an explicit opt-in capture for one
observed hot full shader/variant identity: dispatch dimensions, immutable input
ranges, constants, resource layouts, outputs and guards, followed by standalone
original/replacement replay.
**Interaction:** ownership, atomics, external side effects and wave assumptions
can make a kernel unsuitable; raw captures are larger/sensitive and do not belong
in default reports. **Acceptance/fallback:** bounded capture refuses unsupported
effects and compares all output/guard bytes before hardware timing. Uncaptured
or mismatched contracts keep general translation.

### N30 — Measure and optimize one real runtime shim sequence

**Status:** Proposed; immutable HLE export lookup is already indexed.
**Source:** `HLE/registry.rs::lookup`, resolver boundaries,
`modules/files.rs::{translate,CreateFileW,ReadFile}`, and `modules/dstorage.rs`.
**Implementation:** add bounded sampled counts and self/wait-time attribution to
selected existing wrappers, then optimize a demonstrated hot operation using
immutable path/lookup caching, batchable work, or compatible async I/O.
**Interaction:** file/share flags, thread-local last error, offsets, completion,
cancellation and handle lifetime constrain batching; import resolution cost is
not the cost of every later call. **Acceptance/fallback:** differential concurrent
replay covers boundaries and malformed inputs plus ABI/errors/ordering. Require
reduced runtime critical-path work; unknown variants use existing wrappers.

### N31 — Build a host-ready cache for proven immutable assets

**Status:** Proposed; exact-build read-only file overlays are implemented.
**Source:** `CORE/modpack.rs::{Pack::load,Pack::asset}`,
`HLE/modules/files.rs::Wide::overlay`, texture staging/layout identities and
captured archive/resource consumers. **Implementation:** first identify one
immutable resource class, then cache a host-ready representation keyed by source
content, layout, conversion version and relevant host capabilities with bounded
disk/memory retention.
**Interaction:** file overlays alone do not teach the game a new texture/archive
format; translator consumption must recognize the cache. Dynamic/aliased data
and intentional quality reductions are separate. **Acceptance/fallback:** exact
resource parity, build/content invalidation and cold/warm tests demonstrate less
repeated conversion without per-frame full hashing. Unknown resources use source.

### N32 — Escalate a persistent phase to bounded thread-stack evidence

**Status:** Proposed; independent process samples and phase snapshots already
exist. **Source:** `GPU/bench/phases.rs`, `bench/diagnostics.rs`,
`LOAD/profile.rs::{profile_on_schedule,profile}`, stack helpers and launcher
process sampling. **Implementation:** detect a phase whose event remains active
past a threshold and request a bounded, rate-limited stack capture or native
trace window, retaining event/thread/frame identity and explicit missing data.
**Interaction:** the existing manual profiler uses thread context/suspension and
unbounded maps over its interval; it cannot simply be switched on forever.
**Acceptance/fallback:** synthetic waits, busy loops, rapid thread churn and
provider hangs produce bounded useful evidence without preventing Stop or
normal progress. If native capture cannot complete safely, retain phase/process
evidence and report unavailable stacks rather than blocking the game or launcher.

## Ordering and evidence that changes priority

The screenshot-backed starting order remains dependency/readback behavior,
faithful traversal/shader cost, and duplicate storage/copies. The new sampled
pipeline and phase evidence can reorder that list. N01–N03 are narrow software
traversal experiments; N09–N16 extend the implemented texture path; N17–N22 address
specific FSR storage/transfer/recovery costs. N25–N28 matter when compilation and
preparation occupy the measured path. N29–N31 require a captured build-specific
contract before a replacement algorithm can be trusted.

For each selected item, retain its independent fallback, record source/binary
and provider identities, and compare equal workloads with complete output.
Acceptance requires the proposed mechanism to remove its attributed cost after
including additional copies, locks, waits, diagnostics and retained memory.
Keep cold-cache progress, steady-state rendered pacing, image parity, cutscene
stability and actual generated/display cadence as separate results. A source
opportunity is neither a promised FPS increment nor a reason to skip another
remaining dependency.
