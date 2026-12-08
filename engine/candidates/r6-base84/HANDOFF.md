# Handoff: one GPU copy per physical page (implementation assignment)

Start building. Every fact below is measured. Do not re-investigate any of them.

## Base: why 84 patches, and what is owed

The user's installed engine is built from patches 0001-0084, so every A/B here is "installed engine plus one change".

The fork's dev/release head has 106 patches. 0085-0106 (R5: XMA, DStorage IOCP, descriptor lifetimes, native half) were never installed or measured. They also change the shader translator, so a build recompiles every shader and wipes the cache dir it is given.

Before shipping, carry these commits forward onto the 106 head (`git am` onto a tree with 0001-0106 applied), then measure that head with and without them.

## Baseline and harness

- Source: `D:\Dev\leila-engine`, branch `r6-base84`. This is the 84-patch tree the user plays (installed sourceCommit 8db2921) plus the commits in this folder.
- Build: `powershell -File D:\Dev\leila-out\build-engine.ps1 <name>`. It produces `D:\Dev\leila-out\<name>\leila.exe` in about 5 min.
  - Do not edit sources while a build runs.
  - Never build during a measured run.
- Bench: `D:\Dev\leila-out\series.ps1 -Plan <file> -ExitAfterWorldS 240`.
  - Plan lines are `label|exe|SET1;SET2|D:/Dev/leila-bench/cache-8db2921`.
  - The log is UTF-16: read it with `iconv -f utf-16 -t utf-8`.
  - The run is hands-off: menus and the three cutscene skips are scripted, and the analysis window is gameplay only.
  - Before launching, check `tasklist` for a running leila.exe.
- Baseline gameplay: 19.5-20.0 title FPS, ~4,150 draws, ~1,780 dispatches, 36 ms GPU busy per frame.
  - Title-thread costs per frame: prep_ms 13, submit_before_prep_ms 11, title_in_present_ms 7.7.
  - Landing thread: waited_card_ms 22.8, copyback_ms 34.6 for only **1.0 MB a frame**. The copy-back is waiting, not transfer.

## Root cause (measured)

1. The game manages GPU memory as physical pages, using XMemAllocatePhysicalPages, XMemMapPhysicalPages(Scatter) and D3D12ConfigureVirtualMemoryX. The same physical pages are mapped at several virtual addresses by design.
   - Leila keeps CPU-side aliasing native: section views in `leila-hle/src/modules/xmem.rs` (`map_pages` at line 2007) and the view table in `leila-gpu/src/inplace.rs` (`title_memory_section` at 485, `title_memory_view` at 551, `views_of_section`, `visit_other_views` at 629).
   - GPU shadows are keyed by virtual address (`leila-gpu/src/shadow.rs` `lookup_buffer` ~9440). Each alias gets its own D3D12 buffer.
2. GPU writes through alias A are landed to guest memory (`host.rs` `relay_land` ~8106, timed into COPY_BACK). The write watch propagates them to the other views (`watch::writes`, watch.rs:1971).
   - Shadow B then re-reads guest memory and re-uploads the difference: `Shadow::update_free` 7486, then `copy_stale` 7598, then `take_all`/`take`/`take_landed`.
   - LEILA_LAND_READS=1 plus call-site attribution (commit 0002): of ~476 landed pages a frame, ~466 are first touched by Leila itself, 78%+ through this fan-out. About 1% are touched by the title.
3. The existing modes can't do it for this game:
   - LEILA_INPLACE=3 placed 14 MB and turned down 1,278 requests, because the memory is "not private memory committed whole" (section views).
   - INPLACE_VIEW=2 placed 20 MB.
   - LEILA_XMEM_SEC_COMMIT opened 0 whole sections.
   - LEILA_GPU_OWNED and LEILA_LAZY_BACK (r12/r13, early in the session) hit device removal. Not root-caused; an early cutscene skip also hangs the installed build (a compute Dispatch never finishes).

## Where to work

Use the worktree `D:\Dev\leila-engine-mem`, branch `r6-memory`, started from r6-base84 at 2f093b7. Builds of the main tree can't then pick up half-edited memory code. Build it with the same script after pointing `CARGO_TARGET_DIR` at a separate directory, or `cd` there before running cargo.

## First slice to build

Buffers whose virtual range is a view of a physical section and which have at least one other view:

1. **One device-local heap per section.** On the first GPU buffer request inside a view, create (or reuse) a D3D12 DEFAULT heap the size of the section (or of a 64 KB-aligned run of it). The section comes from `inplace::section_pages`/`views_of_section`.
2. **Placed shadows.** Make the shadow for each alias a placed buffer in that heap at the section offset of its view, through `Shadow::placed` (as port.rs/inplace.rs do). Every alias then shares the same GPU bytes, so a GPU write through one alias is visible through all of them with no copy.
3. **No fan-out between shared views.** In `copy_stale`/`update_free`, skip a page when its write came from a landing of a shadow that shares the same section heap. Mark the stamps as copied, with no read and no upload. Keep the CPU-written path (the title writes guest memory): those writes still upload once into the shared heap.
4. **Landing only for CPU readers.** Skip relay landing for ranges owned by a section heap unless the title reads them. Detect reads with page protection, as `gpu_owned.rs` does (PAGE_NOACCESS, then a fault, then land). Keep the current landing as the fallback whenever the section is unknown, the run is not 64 KB-aligned, or the heap can't be created.
5. **Measure:** r-runs against the baseline. Report title FPS, copyback_ms, waited_card_ms, prep_ms, crashes. Count fan-out bytes avoided.

## Frame generation and letterbox (done, separate)

- 0005: snapshot pool 12. 100% generated frames, no toggling.
- Letterbox (0010, 0012, plus the later commits on r6-base84): bars are found in the HUD-less colour (dark rows at <=16/255 at the edges, held at their full extent for 30 frames). The generation rectangle excludes them, and Leila's HUD-less snapshot gets mirrored picture rows in the bar area, so FSR treats the bars as interface.
- Frame generation camera (2f093b7): captured frames proved every generated frame was broken where things move while real frames were clean. Cause: PrepareV2 requires a valid camera pose. Leila read GTA VI's camera from its velocity pass (shaders 4adcfeaa24ae6450 + 9ab96b7a002d6ac8) only for FSR 4 ML and sent a static pose otherwise. The narrowed generation rectangle is unsupported by the API and was removed. Verify with D:\Dev\leila-out\capture.py (dxcam bursts; the game window must be in front).
- Still open: a more semantic source would be to intercept the title's composite dispatch that paints the bars (pipeline/CB not yet identified), and Jason's hat ghosting (probably motion vectors).
