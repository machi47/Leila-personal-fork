# M10: physical memory identity for GPU-visible title memory (R6 spec §5, step 3)

Source: D:/Dev/leila-r6m at 7351af5 (r6-m10). Baseline: n002 native 3840x2160 22.86 FPS (43.8 ms), p129 1440p→4K 29.59.

## What it removes (n002, per frame)

- Relay thread landing GPU writes back into title memory: 7.7 ms CPU, 317 pieces, 2381 pages, 4.5 MB new bytes.
- Submit thread: 3.4 ms write-watch queries; 9.4 ms list steps, of which refreshes 3.2 ms over 9,842 refreshes
  (8,837 copy nothing); 2.7 ms card-memory copies; 1.9 ms waiting on the submission lock.
- Card idle 3.4 ms, 3.1 ms of it behind the submit thread.
- Earlier attribution (LEILA_LAND_READS=1, 2026-12-07): ~466 of ~476 landed pages a frame were first touched by
  our runtime, 78 % through `Shadow::update_free → copy_stale → take_landed` (re-upload to other aliases); the
  title's own CPU reads were ~1 %.

## The mechanism today (shadow.rs, inplace.rs)

1. GPU memory is keyed by title virtual address: `made_window(start, len)` (shadow.rs ~9985) makes one card buffer
   per VA window (or a placed buffer via `port::place_for` / `inplace::place_for`, which open the title's
   system-memory pages for the card, LEILA_INPLACE, off).
2. A shader write through alias A is landed into title memory by the relay (`take_landed`, shadow.rs 7783; echo
   suppression only for A itself).
3. The write watch then reports those pages; alias B's shadow treats them as CPU writes and uploads them again
   (`update_free` 7501 → `copy_stale` 7613).

The title maps the same physical pages at several addresses on purpose (XMemMapPhysicalPages scatter,
D3D12ConfigureVirtualMemoryX). inplace.rs already tracks every view: `title_memory_section` (section and size),
`title_memory_view(at, len, section, offset)`, `cover(at, len)` → `Cover::Run(section, offset)`,
`views_of_section`, `visit_other_views`.

## The replacement

**Part A, one card allocation per physical section (GPU identity).** For a section with two or more views (or
any view written by shaders), create one VRAM heap region per 64 KiB-aligned section span on first use. Place every
window whose range is a single run of that section (`cover` → `Run(section, offset)`) as a placed buffer at
`offset`, with the start bias the existing `Placed { bias }` already carries. A shader write through any alias is
then the same card memory for every other alias: no landing for their sake, no `copy_stale` into them.
- Shadow gets `identity: Option<(section, offset)>`. `copy_stale` and `take_landed` skip a page when the
  destination shadow shares the source's identity (same section and offset).
- CPU writes (write watch) are uploaded once per physical page, not once per alias: refresh by section page.
  This dedupes the 8,837 no-op checks across aliases.
- Residency: only sections with GPU-visible windows; heap regions sized by the windows' extent, not the whole
  section. A bounded LRU of regions by last use; never larger than `LEILA_CARD_WINDOWS_MB`.

**Part B, landing on demand (CPU visibility).** With identity, a GPU write only has to reach title memory if the
title's CPU reads it. Keep eager landing for pages the title has read after a GPU write before; for the rest, mark
the pages GPU-authoritative and land them when the title touches them: a PAGE_GUARD on those pages only, scoped to
GPU-written pages and not a global fault handler.

## Order of work

1. Part A for the windows `made_window` creates over sections with two or more views. Measure landed
   pieces a frame and `copy_stale` bytes (A/B), then native FPS against n002 (same switches, `LEILA_INDIRECT_DIRECT`
   default off).
2. Extend to every shader-written window, then part B.
3. Correctness gates: f111 replay picture identical (blake3); the opening drive and cutscene visually checked;
   no device removal over 240 s.

## Part A design v3 (2026-12-09, r6m ec9bfa0), chosen after the M1 review

The M1 candidate (`section_card.rs`, off) gave each aliased title buffer its own reserved resource over shared
heap tiles. Rejected by review (dev/r6-session-repair `engineering/r6-session-audit/m1-candidate-memory-review.md`):
no alias barriers between distinct resources over the same memory, whole-span sibling mirroring over newer CPU bytes,
mirror writes outside the siblings' locks, section key without the allocation generation, chunks outside admission.

Legal representation: **one canonical `Shadow` per physical run, shared by its alias windows.** A window whose pages
are one run of one section generation (`inplace::cover` → `Run`) and whose run equals that of a live shadow is entered
in the buffer table with that shadow; the shadow canonicalizes title addresses of its alias views (`canon(a)`) at
every address-taking entry point (gpu, offset, offset_in, left, refresh*, gpu_writes, shader_writes, writing,
copy_back*, relay_*, *_under_writes, update, nothing_new*, sync/merge/stamp_from_gpu_owned, placed_copy, card_span,
card_merge*, land_back, landed). One D3D12 resource, so no alias barriers: the existing per-resource states apply.
One host mirror, one dirty/sent/before/onepass state per physical byte, so one alias's landing can never overwrite
another alias's newer upload, and CPU bytes are uploaded once. CPU writes through any view already reach every view's
blocks in the watch (`ALIASED`, `inplace::pages_of`). Retirement: registry keyed by (section, generation, offset, len)
with weak entries; when the canonical view goes (`inplace::views_gone`) or its section generation ends, the key and the
alias entries are dropped so the next lookup makes fresh shadows. Fallback: anything not an exact run match keeps the
current per-window shadows. Coverage counters: eligible/shared/refused bytes in the per-frame line.

Ceiling at native (honest): the card is the wall (title lists ~39.4 ms of 45 ms). Part A removes coherence work off
the card's path (alias re-uploads, landing dependencies, part of the 2.3-2.9 ms queue idle and 2.6 ms of card copies):
expected 0-3 ms a frame; it may be neutral at native. It is a prerequisite for Part B (landing on demand).

### Parked 2026-12-09 (user: "M10 first briefly, then GPU work"): why the narrowest correct form is not brief

- Returning the canonical shadow for an alias address breaks callers that compare title addresses with `span()`:
  host/card_steps.rs 185, 537-546, 808, 1861; host/place.rs 545; host/upcheck.rs 173-869 (8 sites); host.rs 4047;
  host/lazy.rs 44-102; host/send/onepass.rs 240. Each needs the address canonicalized first.
- The alternative (each alias keeps a thin shadow with its own span, forwarding every method to the canonical one with
  the address translated; same resource, same offsets for exact runs) needs the 114 direct field reads of looked-up
  shadows outside `impl Shadow` in shadow.rs audited (`card`, `data`, `start`, `len`, `place`, `copied`, `landings`,
  `copy_lock`, ...), since they bypass forwarding.
- Coverage evidence (LEILA_SECTION_CARD runs v79/v80/v87): 141-160 title buffers (535-572 MB) are 64 KB-aligned
  single-section aliases; 1.5-4.4 GB a run was landed by one alias and needed by its siblings. Sized title buffers carry
  it (loose 4 MB windows also keep per-address usage records: `asked`, `used`; leave them out of the first slice).
- Next action to resume: implement `inplace::shared_run(start, len) -> Option<(handle, generation, offset)>`
  (`current_cover` + `pages.get(physical, page) >= 2`), a weak registry keyed (handle, generation, offset, len,
  allow_uav), the forwarding view shadow in `lookup_buffer` before `card_admission`, then the 114-site audit.

### Resumed 2026-12-09 evening (after the defragmenter fix, r6m e49352a)

Why first: the memory model's whole per-frame cost at native is ~8-10 ms, not the 3-4 ms of idle alone: card idle
behind the submit thread ~5.2 ms (n077 landing-on phases), our copies on the card ~2.3 ms (f111 after alias sharing),
and a share of ~2.4 ms barrier drain. Landing switched off entirely (n077, 17 A/B phases): frame 46.11 -> 44.36 ms,
idle 5.23 -> 3.59, copy-back 3.52 -> 1.11 ms: the idle saving passes to the frame 1:1. 78 % of landed pages exist for
alias re-uploads, which Part A removes; Part B handles the rest.

Order (each step compiles and keeps behaviour unchanged until the last):
1. `inplace::shared_run(start, len) -> Option<SharedRun { handle, generation, offset }>`: `current_cover` gives one
   run of one live generation, and some page of it has two or more views (`pages.get(physical, page) >= 2`).
2. Weak registry in shadow.rs keyed (handle, generation, offset, len, allow_uav) -> Weak<Shadow>, dropped in
   `inplace::views_gone` / section generation end.
3. `lookup_buffer`, before `card_admission`: a registry hit makes the alias entry's shadow the canonical one,
   behind LEILA_PHYS_IDENTITY (default off until measured).
4. Address canonicalization at the ~15 span-comparing call sites listed above (card_steps, place, upcheck, lazy,
   onepass, host.rs 4047), then measure: landed pieces, copy_stale bytes, idle, frame (in-game A/B is not possible for
   a lookup-time switch: two sessions, same save, 200 s).

#### Design refinement (2026-12-09): the canonical address is our own mapping

The parked v3 made the first alias's title address canonical; if the title unmaps that view while a sibling buffer
lives, landing and uploads through the canonical address hit unmapped memory (the "alias retirement" correction).
Instead the canonical shadow owns `inplace::SectionView::map(handle, offset & !0xffff, bytes)` (existing type,
ref-counted, unmapped on drop) and its `start` is that mapping plus the run's offset within it; every title alias
(including the first) canonicalizes into it (`canon(a) = a - alias_start + start`; ranges: canonicalize the start,
keep the length, never canonicalize an end address on its own). Consequences:
- Title views can come and go; the shadow's addresses stay valid as long as it lives (outstanding-work lifetime).
- Landing writes the physical pages through our mapping, which does not set dirty bits in the title's write-watched
  mappings: no echo re-upload into any alias, without echo bookkeeping.
- Every `span()` comparison against title addresses (the ~15 external sites) and the watch's own per-shadow ranges
  (`watch_sent`, `pages_declared`, `leaves`) must take the alias start from the buffer-table entry: the entry, not the
  shadow, knows which title address it covers. Registry key (handle, generation, offset, len, allow_uav).

#### Correction (same day): keep v3's canonical title address

Rejected after reading the watch queries: a shadow asks the write watch about its own addresses
(`crate::watch::writes(from, to, ..)`, `guarded`, `nothing_new_*`, `asked`, ~15 sites in shadow.rs); our own
mapping is not write-watched, so CPU writes would be missed. v3 stands: the canonical address is the first alias's
title address; writes through other aliases still reach it because the watch reports a write to every view of a page
(`ALIASED`, `inplace::pages_of`). Retirement: when the canonical view's memory goes, the existing freed/lost handling
marks the shadow; `lookup_buffer` must treat a hit on a lost shared shadow as a miss for alias entries (fresh shadow).
Step 1 done: r6m 981c083 (`inplace::shared_run`, tested). Next: step 2 (registry + `canon` + lookup hook behind
LEILA_PHYS_IDENTITY, default off).

#### State at the usage limit (2026-12-09 late), next action exactly

Read this pass (shadow.rs, r6m 981c083): `Entry { end, allow_uav, shadow: Option<Arc<Shadow>> }` (9052); the table is
`Buffers { map: BTreeMap<(start, resource), Entry>, sizes, index }`, and entries leave at `Buffers::remove` (9113).
The shadow is made lazily in `lookup_buffer` (9494); the quick cache is `found`/`remember` keyed by address and
invalidated by BUFFERS_CHANGED. `forward`/`before_me` is the existing take-over chain, which is unrelated.
ALIAS_SHARE is for textures only.

Chosen form (shared Arc; state per physical byte):
1. `Shadow.aliases: [AtomicU64; 8]` (other alias starts) and `fn canon(&self, a) -> u64`. The fast path is
   `a - start < len`; otherwise scan the aliases. Ranges are unambiguous because VA ranges never overlap. Page
   indexing is preserved because alias starts are congruent mod 64 KiB.
2. Canonicalize at the shadow's address-taking pub(crate) methods (62 listed by
   `grep -nE "fn [a-z_0-9]+\(&self, (at|start|address|from)..."`); private helpers take canonical addresses.
3. Registry `SHARED: Mutex<HashMap<(handle, generation, offset, len, allow_uav), Weak<Shadow>>>`:
   - Insert at every sized-entry shadow creation whose range is one current run, even with one view, since B's view
     can appear after A's shadow. That needs a `physical_run(at, len)` variant of `shared_run` without the
     two-view test.
   - Look up in `lookup_buffer` when `entry.shadow.is_none()`, before the placed and `card_admission` paths.
   - On a hit, re-check `shared_run(S.start, len) == Some(run)` (A's view still maps it), add B to `aliases`, and set
     `entry.shadow = S`.
   - Behind LEILA_PHYS_IDENTITY, default off.
4. Retirement: when S's own entry goes (`Buffers::remove`, title freed or remapped at A), clear the shadow of every
   alias entry in `S.aliases`, bump BUFFERS_CHANGED and remove the registry key.
5. Canonicalize the ~15 external `span()` / `.start` comparisons (list above), then build a candidate.
6. Measure with two native sessions, same save, 200 s: landed pieces, copy_stale bytes, idle, frame.

#### Candidate r6-m21 (r6m 6b12977) reconciled with the review (review/r6-memory-plan-20261209, 2f378e8)

Form: one `Shadow` per exact physical run of a registered copied buffer, shared by alias entries (`Entry.shadow` = the
same Arc); the shadow translates alias addresses at its address-taking methods (`canon`, `canon_range`, `span_at`,
`each_view_overlap`, `ahead_in_own`); registry `SHARED_RUNS` keyed (handle, generation, offset) + len + allow_uav,
weak; LEILA_PHYS_IDENTITY=1, default off.

Review concerns already covered by the candidate:
- First-view backings are registered at creation whether or not a second view exists yet (`share_register`).
- Generation-qualified key; the canonical view's run is re-validated (`inplace::physical_run`) before an alias binds.
- One backing per run: creation and registration happen under the buffer-table write lock (no racing duplicates);
  admission and residency count once.
- `nothing_new_all` → `new_look` translates its range; quick lookup cache invalidated by any buffer-table write;
  pending ranges (`writing`) stored in own addresses; descriptor `gpu`/`offset`/`offset_in`/`left` translate.
- Lock order: view table released before `shadow::views_gone`; registry released before the buffer table; lookup takes
  buffer table → registry → view table, never the reverse.
- Incompatible access (`allow_uav` differs) keeps today's separate shadow with today's coherence (landing + re-upload),
  not an unsynchronized copy.
- Outside span users comparing a command-stream address with the shadow's span: card_steps 185/546/808, lazy
  `hot_within`, place 545, memory.rs page directory (close/fill/take/stale), winreads `read`, host.rs refresh preparation
  (canonical ranges) and the overwrite check before deferred refreshes (`each_view_overlap`), `send_copied`.

Gaps found and fixed in this candidate:
- `Shadow::nothing_new_with` (host.rs 12428-12912 callers) neither translated its address nor its `ahead` ranges: an
  alias range clamped to empty and reported "nothing new". Now translated; `ahead` restated per view, merged, clipped.
- The relay line (`Line::joined`) recorded a write declared through B only at B: a wait over A missed it. Now a write
  through any view of a shared shadow is pending at every view (reads through either alias wait for it).
- A unmapped while a GPU write made through B awaits landing: landings went to A's old address. Now
  `shared_views_unmapping(ranges)` runs in xmem `remapping_and_views` before any view lock and waits for the relay to
  land pending writes over a shared shadow's own view (`host::land_before_remap`, the mechanism CopyPageMappings
  already uses); the shadow is then retired from lookup and marked orphaned.

Remaining gap (not fixed here; workstream 1 proper): work recorded against the shared shadow but submitted after its
own view went still lands through the old address. Counted (`orphan_landings`, warned). The fix is the review's split:
title-view binding vs physical backing with an owned mapping for bytes and live-view watch queries.

Test baseline: the full parallel leila-gpu suite shows 5 failures with this candidate. Run alone, the same two fail on the
base 981c083 and on the candidate (`shader_cache::every_switch_of_the_translator_is_in_the_key`,
`pipeline::make::a_new_first_use_queues_its_siblings`); the other three (`first_use_is_made_by_a_worker`,
`pending_pipeline_is_recorded_for_the_next_launch`, `watch::ask_once_by_res_splits_reservations_without_refusals`)
pass alone on both: order-dependent in the full run, not this change.

#### n079/n080 (2026-12-09, r6-m21 = r6m 6b12977, native 3840x2160 DLAA, defragmenter runs, same save, 170-238 s)

| run | switch | FPS | frame ms | card lists ms | card idle ms | copy-back ms | prep ms | copies ms |
|---|---|---|---|---|---|---|---|---|
| n079 | LEILA_PHYS_IDENTITY=0 | 21.89 | 45.7 | 39.96 | 2.31 | 4.33 | 23.47 | 3.01 |
| n080 | LEILA_PHYS_IDENTITY=1 | 21.78 | 45.9 | 39.64 | 2.75 | 4.09 | 13.58 | 2.81 |

**Not a measurement of sharing: n080 shared nothing.** The first share logs at once, and no line appeared; the switch
reached the runtime (args). The CPU-side swings (prep 23.5 vs 13.6 ms; title in Present 4.5 vs 26.8 ms) are therefore
session variance on the same code path (n077 had prep 16.7). The frame is held by the card (lists ~39.8 ms of ~45.8).
Next: r6m baf177a adds a 10 s line saying what the aliased memory is (buffers not one run, buffers over an aliased
run, unmatched alias lookups, 4 MB windows over pages another view maps); run n081 with it to choose the coverage
(exact buffers are evidently not where the title's aliases are).

#### n081 (r6-m21b = r6m baf177a, LEILA_PHYS_IDENTITY=1, native, same save): where the title's aliases are

22.15 FPS, frame 45.1 ms, card lists 39.78 ms, card idle 2.10 ms, copy-back 4.14 ms, copies 2.73 ms (same code path
as n079/n080 apart from the counters; no sharing to speak of). Cumulative at 237 s:
- registered title buffers not one live run (private memory, scattered pages, mixed generations): 3,864;
- registered buffers that are one live run: 136 (canonical); of them over an aliased run: 132 (455 MB);
- alias lookups by a registered buffer with no registered buffer of the same run, length and access: 132 (455 MB);
  shared: 2; retired 18; drained before unmap 0; orphan landings 0;
- 4 MB windows made over pages another view maps: 1,812 (11.3 GB made over the run, windows come and go).

So the second view of the title's aliased memory is reached through loose windows (unregistered addresses), not
through another registered buffer of the same shape: exact buffer-to-buffer sharing covers ~nothing in this title.
Any physical-identity effect requires window coverage, i.e. the review's workstream 1 proper (title-view bindings,
including partial windows, over one physical backing), not more exact-match eligibility.

Ceiling at native, from these runs: the frame (45.1 ms) is the card's lists (39.8 ms) plus 2.1 ms idle plus ~3 ms;
removing every CPU-side memory cost could reach ~41 ms (~24 FPS) at best. The card's own time is the wall for 60 FPS.

#### n082 (r6-m21b, LEILA_WINDOW_READS=1, native, same save): where shaders read windows from

21.61 FPS, card lists 39.70 ms. Per frame, by 600-frame period: from windows in the PC's memory 0.9-5.0 MB counted
exactly, 225-342 MB wide upper bound (unsized root views and heap views counted to the end of their window); from
windows on the card 93-101 MB exact, 533-952 MB wide; ~710-727 windows read. The exact PC bytes are 0.2-0.8 ms of
bus time; the wide bound would be 37-56 ms, so the truth decides whether window placement is a card-time lever.
Dose test next (n083): every window in the PC's memory (LEILA_WINDOWS_BAR_MB=0, LEILA_CARD_WINDOWS_MB=0).
Also: copy-back runs on the relay at ~0.4 GB/s (1.6 MB in 4.1 ms a frame), consistent with CPU reads of mapped
(GPU_UPLOAD) windows: review workstream 2.

#### n083/n084 window placement dose (r6-m21b, native, same save)
- n083, every window in the PC's memory (LEILA_WINDOWS_BAR_MB=0, LEILA_CARD_WINDOWS_MB=0): device removed while
  loading (a 2.9 s submission, no page fault): not a usable configuration.
- n084, mapped-window cap halved (LEILA_WINDOWS_BAR_MB=2048): 21.78 FPS, card lists 39.96 ms (n082 39.70); PC-side
  window reads wide 312-377 MB a frame (n082 256-342), exact 3.9-8.8 MB (n082 0.9-5.0). The ~50 MB a frame more of
  wide-bound bus reads would be ~8 ms if real; the card moved 0.26 ms. The wide bound is far above the truth; window
  placement, like texture placement (CONSOLIDATION §9), is not the card-time lever in steady play.
Conclusion for the memory model at native: its costs are CPU-side and in the card's idle (~2-3 ms) and landing; the
card's own ~39.8 ms is not set by where windows or textures live.

### Alias map (n092, r6m f40617c, `LEILA_ALIAS_MAP=1`, frame 7151, native gameplay)

Two sections hold every byte seen through more than one title address; no partial overlaps, no ring mapped twice
(no aliased pair adjacent in the title's addresses). Pair loop capped at 4,096 views a section, so counts are lower
bounds.

- Section 0xde0 (generation 1): 90,173 views of 64 KiB. Each physical page is mapped in four regions at the same
  relative place (`0x11af2d0000`, `0x12273e0000`, `0x1262170000`, `0x1264620000` → offset 0; +0x10000 → 0x10000).
  ≥ 436 MB shared, all "same range".
- Section 0x10a8 (generation 3): one 6.1 GB linear view (`0xf8f000000 +0x185c00000` at 0) and two page-mapped regions
  `0x540000000` and `0xb40000000` that map the same scattered pages in the same order (`0x540000000` and
  `0xb40000000` → 0x2a680000, `0x540010000` → 0x2a6e0000, `0x540200000` → 0x2a6f0000 …). ≥ 343 MB shared.

Consequence for M11: a 4 MiB window in one region and the window at the same relative place in a mirror region cover
the same list of physical pages, contiguous or not. Exact sharing generalizes from "one physical run" (Part A, which
found no pairs: aliases are reached through windows) to "the same page list": the mirror window becomes a view of the
canonical window (one resource, no alias barriers; the review's narrower class), with Part A's alias translation,
write-watch fan-out, line.written expansion, unmap drain and detach. Window lengths are multiples of 4 MiB set by
the asks, so a mirror can also be a prefix/suffix of its canonical window: alias slots need (base, length, offset).
Sharing removes mirror re-uploads and duplicate card copies; landing itself goes only with landing on demand (Part B).

### M11 mirror-window sharing: built, engaged nowhere (r6m 7edacff, dbce8f8, e84a1f2)

- 7edacff: windows showing the same generation-qualified page list (`inplace::page_key`) share one card copy as Part
  A aliases (translation, fan-out, unmap drain, detach; both keys rechecked under the registry lock; alias windows
  weak, reached by `for_each_overlapping`). Tests: page keys over scattered mirrors, alias/detach/retire.
- ABBA n093-n096 (`LEILA_WINDOW_SHARE=1` in n094/n095): 46.0 / 45.8 / 45.2 / 45.5 ms; 183-190 canonical windows,
  **0 aliases**. Mirror regions of section 0xde0 sit at different phases of the title's 4 MiB grid.
- dbce8f8: windows in aliased linear regions named on the section-offset grid; unregistered mirror windows found
  through the other views of the first page. ABBA n097-n100: 45.8 / 46.2 / 45.4 / 44.9 ms; 210-220 canonical, 25-34
  named by section offset, **0 aliases**: no second window ever covers the same pages.
- e84a1f2 census (n101, `LEILA_ALIAS_MAP=1`): **0 bytes** taken again through `take_landed` in 3,000 frames. The
  2026-12-07 attribution (78 % via `update_free → copy_stale → take_landed`) predates the default changed-bytes
  upload path (`take_into`); it does not describe the current build.

Conclusion: mirror sharing removes no traffic in this title as it runs now (kept, off by default). The landing
ceiling (n077, 1.75 ms) stands; its current consumers must be measured again (`LEILA_LAND_READS=1`, first-touch
call sites) before Part B (landing on demand) is built.
