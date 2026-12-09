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
