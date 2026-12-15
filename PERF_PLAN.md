# Performance plan (larp/optimization)

The base since 05/12/2026: the larp-amd tree (a02f916), renamed. Goals as
before: frame time (median, P95, P99, the longest frame), RAM and card
memory, no loss of picture, every host.

PC: Intel i5-13600KF, 32 GB, Radeon RX 7800 XT 16 GB, screen 2560x1440.
The picture the user plays (`C:\dev\larp-run\run_base.ps1`): 2560x1440,
the back buffer at the screen's size (`CLANCY_DISPLAY_SIZE=host`), FSR 4
at the render size as anti-aliasing alone, 60 fps cap.

## How runs are measured

- `CLANCY_METRICS=<csv>` (every build): a line a present with the frame
  time, draws, committed memory and working set, the card's memory in use
  and its budget, the layer's account by pool, the heaps' free space,
  graphics pipelines kept and used lately. `tools/cmpm.py` sums it up.
- `CLANCY_AB=<s>,<switch>`: switches that change while the title runs,
  compared in the same scene.
- `CLANCY_INPUT_SCRIPT` with `h<seconds>` steps (from the end of the
  pipeline hold): the start screen pressed the same way every run.
- `CLANCY_CARD_TIMES=1`: the card's time by program and the title's frame
  by its threads' waits.
- Idle runs are not one scene: the start picks the TV, the kitchen or the
  bathroom, and after some minutes the story moves on by itself (a street,
  a mission). Compare the same scene only, or the first two minutes, or
  in-run A/B; per-program card times compare across scenes.

## Done

| Stage | Commit | Result |
|---|---|---|
| New base, renamed | 933fb37 | builds, tests pass |
| Upstream fixes (stability, picture) | ce33aec..d3f6496, 6b12c58..ef292b5 | 13 commits; checked in play |
| Clippy clean | 32b9bec | 0 warnings both ways |
| Measuring aids | f521e9c, 1ba0952 | metrics in release builds: a diagnostics build costs ~16 ms a frame (debug logging) |
| `CLANCY_DISPLAY_SIZE=host` | fb43fd2 | the back buffer at the screen's size: a 1440p picture was stretched to 4K and shrunk back (soft) |
| Larger view heap by default | fb8ef90 | the title's slots past 606,782 are its views, not the null view; same frame times, +0.4 GB card memory |
| Layer memory account in the metrics | 41d8fec | |
| Tiles in heaps of their own, 32 MB texture heaps | 2201598 | free space held in the card's heaps: layer 24% -> 20%, textures 36% -> 24%; ~0.5 GB given back |
| `CLANCY_PIPELINES_ALL` (off) | 3bfc41d | all ~94,000 graphics pipelines made at the menu: fewer long frames, but +1 GB card memory, +5.6 GB committed, +58 s at the start |
| copy_runs sorted clusters | c1dfcc5 | same result (fuzz test); no change idle (copies 0 ms a frame there) |
| Upstream merged up to 7643ba7 | (this merge) | 160 upstream commits since v1.1.0 in one three-way merge (base: v1.1.0 renamed): leaks (placed views, Built, PLACED_RAW, ownerless views), CPU (buffer objects once a submission, AVX2 changed runs, lock-free RangeSet, DirectStorage scratch), hitches (RT barriers, async sweep), card memory (staged views, kept mips cap), stability. Kept ours where both changed: the Darner mouse hook, the menu's borderless option, the AMD detection, CLANCY_DISPLAY_SIZE (before the upstream output mode), CLANCY_VIEW_HEAP modes. Lost: the FSR frame generation version pin. Not played yet. |
| `CLANCY_KEEP_DRAWN_PIPELINES` on by default | df531fe | upstream 0ef11a7; an 18-min played session against a 15-min one without: frames over 100 ms 1.55 -> 1.17 a minute, P99 62.4 -> 62.0 ms, working set 13.1 -> 12.6 GB |

## Findings

- Card memory, idle in the apartment (~11.5 GB): texture objects 3.2-3.6
  GB, title memory copies 1.3, streamed textures 1.1-1.6, geometry 1.0,
  ray tracing 0.4-1.1, heaps' free space 0.6-2.5 (fragmentation), and
  ~2.4-2.6 GB outside the layer's pools. That last part jumps by ~1.8 GB
  as the world comes and then stays flat; it is not pipelines (some 1,100
  graphics pipelines are kept, ~25 MB) and not the upscaler: driver and
  runtime memory, not measured from here.
- FSR at the render size costs ~1.2-1.5 GB of card memory against the
  title's TAA (mostly the title's own targets for that path); FSR 4 and
  3.1 about the same; FSR 4 ~5 ms a frame more than 3.1 (played).
- Idle at the TV the frame (42 ms) is the card's: the graphics queue is
  busy 40.4 ms a frame, spread over ~1,400 programs (the heaviest 2.5 ms;
  none of the top ten has a replacement shader).
- Waves of 32 on this card: the graphics queue 280 ms a frame (wave64
  code as pairs of waves); 64 stays.
- No async compute to win back: the title submits to its graphics queue
  only (8 submissions a frame, none on a compute queue) and the card is
  97-99% busy (diagnostics run q2, 06/12). The frame is the card's work.
- Host registers of the heaviest compute programs (Radeon GPU Analyzer,
  gfx1101, the translations `clancy translate --list` with CLANCY_EMIT_DUMP
  writes; console registers from the same listing): several use 3-5x the
  console's VGPRs and spill, e.g. 39f0e9aeb156a61c (2.5 ms a frame) 49 ->
  256 VGPRs and 3.6 KB of scratch a lane, 689 KB of code (the console's is
  326 KB, mostly scalar code); 5cf00dc39042edaf 87 -> 256; 6697dff15287e544
  112 -> 256 + 2.3 KB scratch. Programs run as waves of 64 stay near the
  console's count. Not the translator's clean-up passes (CLANCY_SHADER_OPT
  without 64 or 16: same or worse), and not lane divergence: every lane-mask
  branch taken by the whole wave (an experiment, not kept) made it worse
  (5cf00dc39042edaf 25 KB of scratch).
- RGP capture (instruction tracing, 06/12): the heaviest event of the frame
  is 39f0e9aeb156a61c (Dispatch(3600,1,1), 2.77 ms): 256 VGPRs, 104 SGPRs,
  spilling, 5 of 16 waves a SIMD, VALU busy 3.9 %, 409 us a wave on
  average. It starts by storing SGPRs into VGPR lanes (v_writelane) and
  then waits 500-950 clocks on each of 9,831 scratch loads, one after the
  other. Its DXIL is one loop over 89 % of the program (nested loops over
  80, 42, 37 %) with at most 9 phis a loop header, few repeated loads, and
  208 VGPRs live from the first instruction (RGA --livereg): the host
  compiler most likely hoists loop-invariant work out of those loops and
  keeps it live across them.
  Its machine code then showed the rest: 46 % of its 132,294 instructions
  are register moves (v_mov, v_dual_mov, v_swap, s_mov; 2-10 % in the other
  heavy programs), with ~5,000 execz branches and 814 SGPR spill slots in
  27 VGPRs. The console's "skip if no lane" branches (scalar code, EXEC
  masks) become real divergent ifs, and each join copies the live values.
  Paused (06/12): the fix is how the lowering represents those branches,
  days of work with a picture risk; 39f0e9aeb156a61c is 2.8 ms, the other
  bloated programs ~5 ms more.

### 07/12 (1.3.x to 1.4)

- A/B windows: whole runs drift into other scenes after ~2 minutes (a call,
  a cutscene, an aerial view); a whole-run median once showed a 3 ms
  difference that was only the scene. Compare the first 120 s in the world
  (`scratchpad/ab.py` "first 120 s", `windows.py` 30 s windows with draw
  counts; draws within ~10 % before trusting frame times).
- Measured and decided on that window:
  - `CLANCY_OPT_SKIP_UNTOUCHED_LISTS` (upstream d9645637): 39.1-40.6 ms a
    frame on, 35.5-36.4 off, same scene: off by default.
  - Fixed-function state dedup (upstream 54bf91a7): CPU preparing 3.3 to
    3.0 ms a frame: kept.
  - Allocator, 3 runs each: frame times the same; the system heap 0.7-1.0
    GB less commit than mimalloc: the system heap is the default again.
  - mimalloc's purge delay 0: 0.1-0.2 GB less working set only.
- Card time by what ran (diagnostics, CLANCY_CARD_TIMES, 1440p native,
  graphics queue 39.9 ms a frame): "between lists" 9.7 ms (271 stretches a
  frame), "a submission not yet sent" 6.9 ms, sent and not begun 1.9 +
  1.5 ms behind a copy-queue wait, lists of one submission 0.9 ms; then
  FSR 2.2 ms, compute 6697dff15287e544 2.2, 915ed81ea580a276 1.7,
  39f0e9aeb156a61c 1.6, f8425d3c03df62a0 1.3, 71883e40620a567a 1.2. The
  gaps are mostly the measurement's own: a timing run waits for every
  submission and takes timestamps at every list boundary. Without either
  (`list_boundary_bench`, hardware queue, fence times, median of 15): a list
  boundary costs ~3.3 us with work in the lists (258 lists of one 64 KiB
  copy 1.09 ms, one list of 258 copies 0.24 ms), ~0 for empty lists. The
  title's ~258 lists a frame cost < 1 ms: merging lists is not worth its
  risk. The target stays the programs' own time (the bloated compute
  programs, FSR).
- AMD shader compiler, first start after a translation change (RX 7800 XT):
  three forms make it take minutes a pipeline: the live-quads form
  (`CLANCY_NO_LIVE_QUADS`, upstream's default `all` on AMD; 3,000 of 94,000
  pipelines in 9 minutes with only three programs in that form) and
  globally coherent UAVs (`CLANCY_COHERENT_VIEWS`, upstream's default on
  AMD; ~1,500 in 10 minutes). Both off by default here.
  `CLANCY_LOOP_EXIT` and `CLANCY_JOIN_EDGES` (fewer VGPRs on AMD) stay on.

### 07/12 (batch 8, to 1.5.0)

- First start after a translation change, offline (`clancy translate
  --pipelines`, 93,836 stored programs, empty caches, RX 7800 XT): 1.4.0
  913 s, batch 8 470 s (CLANCY_HOST_AMD=1 translates as for an AMD card).
  An in-game first start that looked slower (~9 min of compute pipelines)
  was a cold driver cache after the translation changed, not a regression.
- Not widening lane-skipped compute programs on AMD (the AMD fork's fix of
  an RX 9070 XT compiler crash) is the default; `CLANCY_AMD_WIDEN=1` widens
  as before. Translation time the same either way (53 s / 52 s).
- FSR frame generation 2x, same apartment scene, 5.5 min each: through
  AMD's swap chain (`CLANCY_FSR_FG_PROXY=1`) title 25.2 fps median, 49-54
  pictures shown a second; on the layer's pacer 25.1 fps, 51-60 shown,
  between shown pictures median 19 ms, 95th percentile 21-25 ms. No errors
  either way. AMD's swap chain presents on its own thread, so its evenness
  is not measured from inside (needs PresentMon): off by default.
- The AMD fork's "only the pacer presents" (b4cab91) not taken: the title's
  present showed no wait on our Present (title rate equal with and without
  AMD's swap chain); it would rework the pacer's locks.
- Default settings, first 120 s in the world, 1.4.0 against batch 8: median
  30.22 / 29.95 ms, P99 46.05 / 46.16 ms, commit at 120 s 22.7 / 22.8 GB,
  VRAM 9.98 / 10.06 GB: the same (batch 8 is fixes and options).
- Disk: the debug incremental cache had reached 89 GB and filled C:; tests
  run with CARGO_INCREMENTAL=0 since.

### 08/12 (to 1.5.1)

- The card was 90-94 % busy by Windows' 3D engine counter in the world
  (31 ms frames), 98-99 % by the layer's own clock (always something
  queued): the rest was queued work standing at waits. The graphics queue
  waited for the copy queue 8.6 times a frame, behind ~28 MB in ~3,600
  copies of the fed graphics heap alone. CLANCY_FED_MAPPED (on): the fed
  heap in GPU_UPLOAD memory, written at the title's announcements; median
  the same, P95 37.3-39.2 -> 36.6 ms, P99 45.7-53.6 -> 43.3-44.4 ms,
  preparing 2.4 -> 1.4 ms, working set -0.4 GB, card memory +70 MB.
- Heavy compute programs on gfx1101 (RGA): only 39f0e9aeb156a61c spills
  (49 console VGPRs, 256 here, 2.4 KB scratch); 5cf00dc39042edaf 192,
  6697dff15287e544 / e71c92f2a86c8760 199; all wave32 on the host already.
- Title barriers: ~830 groups a frame, passed with the title's own scopes;
  nothing to trim there.
- 8 GB cards: a save load crashed in the title's deadlock check; the
  streaming pause held the budget at the pool's use plus the card's room
  (0 on a full card): fixed (CLANCY_STREAM_LOAN_PAST_ROOM), reproduced and
  verified with --card-budget 7275 --stream-budget 2425.
- Final default runs: median 30.2-31.6 ms in a scene variant of ~2,110
  draws (29.6-29.9 at ~2,165), preparing 2.0-2.2 ms as before: no
  regression of the layer's CPU side.

### 08/12 (to 1.5.2): coloured dots along waterlines

- Seen in 1.4 and 1.5.x, not in the first release (2026.12.06): dots of
  one colour channel along every waterline, day and night. Captures
  (`cap-water1..7`): the dots are in the HDR scene colour before post,
  written by the water's pixel programs (4536a8bd.., 49adec10..,
  2de553a0.., c706ecc8..), finite values (a magenta NaN/Inf marker showed
  none), one RGB sample of the previous frame's colour copy (2da4beb3..,
  2560x1440 R11G11B10 with mips) after a gather of the water mask; the
  live-quads form and the first-lane heap index were ruled out.
- Cause: CLANCY_ALIAS_SHARE (on for every card since 06/12 20:58). Two
  pool members overlapped here as whole ranges where the title has them
  share any page; the colour copy, which lives into the next frame, shares
  13-99 % of its pages with nine members, and the water read their texels
  back at its own edge. CLANCY_ALIAS_SHARE=0 and CLANCY_ALIAS_SHARE_MIN=1
  both: no dots (captures `cap-alias0`, `cap-smin1`, and the player's eye).
- CLANCY_ALIAS_SHARE_MIN (default 1): members overlap only where the
  title shares all of the smaller one's pages. Shared memory at 1440p
  native: 1129 MB (0) -> 2045 MB (1); 3391 MB with no sharing. Limits
  between were tabled (0.5: 1219, 0.9: 1760) but none below 1 keeps the
  copy apart from all nine.
- Cheaper rules tried (only some members held to all pages, the rest any
  page), each with the player at a waterline: mip chains (1274 MB), full-size
  R11G11B10/RGBA16F (1146), every full-size texture (1382), buffers (1351),
  half-size textures (1831): dots in all of them. Holding the full-size
  copy alone did not clean it, so more than one member that keeps content
  into the next frame is written over; no category is enough, and a split
  member by member would take ~9 sessions.
- Decision (08/12, the user): clean water on every card, MIN=1 for all.
  Cost on 8 GB cards: ~0.9 GB more card memory than 1.5.1 (the layer's
  card memory reached 7452 MB at a simulated 7275 MB budget with the
  2425 MB stream budget, 8345 MB with 3000). Open: the pool laid out page
  by page as the console has it (reserved resources, 64 KiB tiles) instead
  of one range per member, which would share only what the title shares.
- 8 GB sound: it stuttered with the automatic stream budget (2425 MB, the
  pool full, refusals) and not with 3000 MB; the automatic budget needs the
  memory above to fit (see Next).
- A loan up to the card's room outside the streaming pause
  (CLANCY_STREAM_LOAN_ROOM, tried 08/12): #19's RTX 4060 had ~1 GB free
  with the pool refused at 2396 MB (1.5.1), but with MIN=1 the simulated
  8 GB card had none (the layer at 7652 MB of 7275): it never lent, the
  sound still stuttered a little. Not kept; worth trying again once the
  alias pool costs less.

### 08/12 night: where the card's time goes, and two tries

- Card time by what ran (CLANCY_CARD_TIMES, release, the standard start,
  outdoor courtyard under the building (the standard start of the save template)): 26.2 ms a frame on the graphics queue. FSR 4 as
  native AA 2.2 ms; gaps between lists and submissions about 4.5 ms in all
  (between the ~211 lists of a submission 0.79 ms, ~3.7 us each; a
  submission sent and not begun 0.78 + 0.47 ms over ~13 a frame, ~60 us
  each; a list held and not begun 0.49 ms; list starts before a draw
  0.47 ms); the heaviest programs: compute 191ecaed66eea3b1 (a replacement
  shader) 1.1 ms, 39f0e9aeb156a61c 0.94 ms (the one that spills),
  2dc364df5d3278b8 0.73, 34fb51b8a0312e82 0.56.
- Most of the gaps come from the title's waits for memory values: a
  submission's lists are cut at their waits (queue.rs submit_cut,
  list.rs detach_parts) and the rest is sent once the CPU sees the value,
  so the card idles from the producer's end to the next send. Waits on the
  card (fences a queue waits for) instead would take the bubbles out; the
  values are written by the title's own commands, not by fences, so this
  is a change of the queue design: the next big FPS item.
- CLANCY_HOST_FLOAT bits 1-2 (exact legacy product and clamp forms) on
  AMD: three runs each, alternating: medians 28.6/29.2/27.8 ms against
  29.1/28.6/27.3, no gain beyond the noise; reverted (612d924).
- The white window in measuring runs: the title's window before its first
  present, during the pipeline hold (13 min after a translation change);
  once presenting, the one window is 2560x1440 with the layer's caption.
  Not a release issue (a normal start of 1.5.3 shows the picture).

### 08/12 late: an 8 GB card's report, the panel, DirectStorage reads

- A report from an RX 7600 (8 GB, 16 GB of RAM, Ryzen 5 5500, FSR quality,
  MVFG 4x): slower since 1.5.5. Not a regression. Its own logs, same PC, same
  automatic stream budget (2455 MB): 1.5.1 17.1 fps, 1.5.6 17.7 (the title's
  frames in the world, median). Here, 1.5.1 against 1.5.7 with
  --card-budget 7365 --stream-budget 2455 and CLANCY_ALIAS_SHARE_MIN=0
  (ab8-*, first 120 s in the world, two runs each): 28.4/28.2 fps against
  27.7/28.0, p95/p99 a little better on 1.5.7, about 200 MB less card
  memory. --card-budget only caps what the layer manages: the total still
  reached 8.7 GB on the 16 GB card, so this does not reproduce an 8 GB
  card's pressure. What holds that PC back in both: the card's own memory
  over the system's budget (6.6 of 8 GB, the rest taken by other programs)
  and paging to shared memory (~900 MB); MVFG 4x on a card that makes the
  first generated picture ~19.5 ms after the title's present, past the
  4x slot (~13 ms): 97% of the pacer's waits end at the cap, the shown
  steps median 13.9 ms, p95 20.6, p99 36.7. 2x fits.
- The performance panel at the medium size (its sensors every 500 ms since
  1.5.5), ov-*: 29.1/26.0 fps against 27.2/25.9 off: no cost beyond the
  noise between rounds.
- DirectStorage reads side by side (447b9cb1 ported, CLANCY_DSTORAGE_SIDE_BY_SIDE),
  diagnostics build, the decompressed store empty at each start, ds-*:
  archive read per decoded request 0.077 / 0.292 ms on against 0.166 /
  0.169 off; time to the world and frame times the same. The standard
  start barely streams (workers busy 5-17%), so it does not exercise the
  queue this removes (upstream: p99 329 -> 89 ms while streaming hard, on
  NVMe). Kept on (the user, 08/12): nothing lost here; a driving script
  would measure it.

### 08/12 evening: six tries for frame time, none kept

All measured at d54499d (worktree C:\dev\loopwhy-wt, runs in
C:\dev\loopwhy-run, the standard start: the roadside by the purple car).
None gained, so none is kept (the cut rule); the patches are not committed.

- The layer's own submission path is quiet in play. The diagnostics runs'
  counters in the world (40 runs in clancy-larp-run, ds-*, sh-*, water*,
  valuestats, 8gb-*, ...) are 0 a frame for: constant views copied on the
  card (the ~600 a frame are bound in place), buffer barriers widened to a
  UAV barrier on everything, settles for a blocking fence wait, compare
  passes, host lists ended at a value write and the extra submission
  groups they make, and waits behind the layer's sends (tile mappings
  included). So the "between lists" times of CLANCY_CARD_TIMES are mostly
  the measurement's own, and the frame is the programs' time on the card.
- CLANCY_KEEP_WORLD_LOAD=1 against 0 (kw-*, two pairs, release): the
  world's first frame 1.35-1.37 s and one ~0.95 s a second later in all
  four (151 pipelines kept, the switch working); first 120 s median
  32.6/33.1 against 32.6/34.8 ms, p99 43.7/46.7 against 43.9/47.3. The
  spike is the title's own load at the cut from the loading screen.
- 39f0e9aeb156a61c (CS_ScreenProbes_ActivateRays; the console runs it as
  waves of 32 with 49 VGPRs), RGA gfx1101, three translator tries:
  - The return the loop limit left in its 832-block loop: the latch is
    reached through a block that only jumps, which folded_latch does not
    follow. Following such runs (CLANCY_LOOP_EXIT_CHAIN) removed it:
    256 VGPRs still, scratch 2,416 -> 2,368 B.
  - Undefined values in place of zero on joins' dead edges
    (CLANCY_DEAD_UNDEF): validates in all 26,148 programs, changes none of
    the nine heaviest (39f0's 67 zero-fed phis are real zeros).
  - The translation round-tripped (dxil-spirv --force-precise, SPIRV-Cross,
    dxc), its bindings restored, as a replacement (rp-*): ISA 106k -> 34k
    instructions, v_readfirstlane 26,902 -> 2,142, s_xor 16,030 -> 190,
    still 256 VGPRs, scratch 3,040 B. On the card (CLANCY_CARD_TIMES, 48
    reports each) 0.913 ms a frame against the translation's 0.819: slower.
    The program is bound by its spills, not its instruction count.
- clzero on this Intel host (the other session's rw-off-*): ~33,000 zeroing
  loops a second in the world, one exception each, 5.8 KiB a loop
  (190 MiB/s); an illegal-instruction exception and a vectored handler
  cost 0.83 us here (a C benchmark), so ~1.5-2.5 ms of CPU a frame spread
  over the title's threads (estimate). The frame is the card's here; worth
  it only on a host whose CPU is the limit (Intel with few cores; AMD has
  clzero).

### 09/12 night: copy packing, 32-lane forms, merged submissions

The standard start moved (the saved progress of play sessions, the template
gone): C:\dev\victory-state-template\7952987A was made again from the
state of 09/12 (a parking lot by a building), restored before each run.
Runs since are comparable with each other only; two baseline runs came
within 0.6% (w64-a/b).

- Small host copies packed four to a 256 KiB heap (#3169 ported, on on
  every AMD card by the user's choice), pk-*: 3454 copies in 876 heaps,
  none refused, the D3D12 debug layer clean; card memory and frame times
  the same within the runs' noise on the RX 7800 XT (16 GB). The memory
  it saves rests on upstream's 8 GB RX 6600 XT measure (~430 MB).
- The ten compute programs whose 32-lane forms use about the registers of
  the 64-lane ones (the other session's RGA survey; none spills in either
  form), CLANCY_WAVE32_PROGRAMS, w32-*/w64-*, release 1.6.0: 28.27/28.01
  fps median against 29.05/28.89 with the 64-lane forms, p99 47.6/45.3
  against 45.7/42.7: about 3% slower. Not kept.
- Merging consecutive title submissions (one ExecuteCommandLists and one
  signal each, ~13 a frame): the card is about 100% busy by the layer's
  count in 31 of 34 frame lines of each baseline run, so there is no idle
  between submissions to win. Not started.
- The inverse (64-lane forms of the heavy programs the console runs
  32-lane), checked offline by the other session (translator, dxc dumps,
  RGA ISA), 09/12: dropped. Every such heavy program has 32-thread groups
  (39f0, bc6ca78d, 6d7fe774, 36f04a4e, f22a76fc, 5cf00dc3, a5dcdb5a,
  5a51983c, a3d1a26a, 17e73620 with WaveSize(32); 2dc364df, 34fb51b8,
  940c2635 are 8x4 and the driver picks wave32), and the 8x8 ones
  (8cb27ccf, 982f3ccc, 117143a2) already run wave64. A 64-lane form would
  pack two console groups in one wave: each wave op (39f0: 463) needs a
  half-wave form and values uniform per group become per-lane (more
  registers; for 39f0, already spilling, worse). The few with few wave ops
  and no LDS (bc6ca78d, 2dc364df, 34fb51b8, 940c2635, 5b6eed17) are ~2.0 ms
  a frame together: 10-20% there is ~1%, for a new translator mode with
  picture risk. Note: the ten of the 3% loss above were console-wave64
  programs whose 32-lane forms carry the halves exchange, so that loss does
  not show wave64 is faster here by itself. Left: 39f0's register pressure
  (values the console keeps scalar), a research-sized job.
- 09/12, items from another larp fork's changes and three
  open larp pull requests, after a read-only triage of its 68 commits (its
  README gains are from an RTX 3070 at 720p internal with a 6-core CPU, mostly
  CPU prep; its fast-math, legacy-mul shortcut, stripped `precise` and native
  G-buffer/GI rewrites change the picture and were left out):
  - Ray tracing structures built for fast trace (PREFER_FAST_TRACE on top
    levels and static bottom levels), ft-*, diag build, the fixed start:
    19.7 fps median against 19.8/20.1 off, p99 76/91 ms against 79 off, ray
    tracing memory +25-65 MB; one of the two runs with it on ended 30 s into
    the world on an execute at address 0 (from 0x2aa2d3c1a86, outside the
    modules; never seen in any other run here, the cause not found). No gain:
    reverted. The debug-layer run (it, two XMA threads) had 0 errors.
  - EcoQoS opt-out of the process (full CPU speed while in the background):
    on by default, CLANCY_ECOQOS=1 to leave Windows its choice; for
    pipelines built while the player is Alt-Tabbed at the first load. Not
    measured (it changes nothing while the window is in front).
  - #3531: the water patch culling and the plane shot read idle LDS guarded
    (NVIDIA faults); only those two programs recompile.
  - #3828: the XMA frame cursor (no rescan of a packet's frame headers per
    read; the same output as the stateless walk, tested).
  - #2458: XMA voices on two threads, CLANCY_XMA_WORKERS=2, off by default:
    for slower processors; nothing to measure on this one.
- 09/12, larp main carried: #4434 (pipeline workers pass over a graphics
  pipeline whose new shader another worker compiles first, both our lanes;
  CLANCY_PIPELINE_SCAN=0 takes them in order; upstream measured -14% process
  time on NVIDIA with a cold driver cache, not measured here: that needs the
  AMD driver's cache emptied), #4179 (typed buffer views checked against the
  device's format support), #4418, #3292, #3307. Debug-layer run up-debug:
  0 errors, 0 exceptions, no buffer view read as null, the picture as before.
- 09/12, 8 GB items, on an 8 GB card's limits (--card-budget
  7365 --stream-budget 2455), g8-*, diag build, the fixed start: the
  streamed textures kept apart by size, each class in heaps of its own size,
  least-memory placement (CLANCY_TEXHEAP_SIZED), with the idle spare card heap
  released at the target (CLANCY_SPARE_TRIM, 1-2 releases a run): texture
  heaps 968/992 MB with 165/222 MB free against 1120 MB with 353/636 MB free;
  the card's use 8461/8604 MB on average (peak 8554/8690) against 8612/8667
  (8672/8818); 17.7/18.2 fps median against 18.4/17.7, p99 119/119 ms against
  145/126. Debug-layer run 0 errors, no exceptions in the five runs, the
  pictures the same. Both on by default.
- 09/12, larp v1.3.1-amd-rc.1 triage (132 commits: 51 here already, 55 CI,
  docs or merges): carried #3844/#4031 (a table's list built whole: an
  index-out-of-bounds crash), c4efb70 (copy sizes bounded before rounding),
  8837331 (no build path in the binary), #4414, #3345, #4191, ec6dc07
  (session watch line a minute; alias pool residency opt-in), 947bbb2,
  22cd4a3, ce40a58. Left for a release that translates again: 90cbf68 (the
  wave32 retry in the rules key) and #432 (six tiled-shadow programs out of
  lane pairs on 32-lane hosts: NVIDIA only, to check there). Debug-layer run
  of all of today's, defaults (up2-debug): 0 errors, 0 exceptions.
- 09/12, the title's own graphics options (settings.ini [untested]),
  release build, the fixed start, desired_fps 60 (the title keeps 30
  unless set; 29.4 against 29.2 fps, so the ~29 fps here is no cap):
  - lod_scale (object detail distance) 1 / 0.5 / 0.25, diag build: about
    +5% fps (18.8/20.0 against 20.8/19.9 and 20.1/20.6), draws -3 to -14%,
    the card's busy share the same (~75%), recording ~180 -> ~172 ms of CPU a
    frame: the gain is the CPU's. In this scene the card is ~75% busy with
    ~12 ms a frame with nothing of ours queued (diag build; to be checked in
    release): the frame waits for the CPU side here, not for the card.
  - Each of 18 options one level below the title's (its own values read in
    a probe run: most high or medium; reflections and both RT shadows already
    low), one run each, baselines 28.3-30.3 fps: none past the noise; the two
    best (global illumination low +5.8%, screen-space samples 1 +3.6%) run
    again twice each with the baseline: +1.2%, +0.6%, both +1.1%. Nothing to
    gain from the title's options on this PC: the frame is not the card's.
  - Next: the per-draw CPU cost of recording (allocations, locks), after the
    card's idle share is checked in a release build.
- 09/12, correction: the frame does NOT wait for the CPU in a release
  build. The diag build's counters slow the CPU side so much that there the
  card is ~75% busy and the submitting thread spends ~20 ms a frame in
  "card copies sent up"; in release (CLANCY_SUBMIT_TIMES, new, any build) a
  submission takes ~0.22 ms (texture_send 50 us, make_waiting 35, small_send
  34, preludes 33, execute 25, steps 20), ~2 ms a frame, and the card's time
  (CLANCY_CARD_TIMES) is 34.0-34.2 ms a frame of a ~34.8 ms frame (28.7 fps):
  the card is busy the whole frame. CPU-side work (#4477, #4178, recording
  cost) cannot move the frame rate on this PC; it may on 6-core CPUs.
  The card's frame, heaviest: FSR at native size 2.1 ms (the user's
  anti-aliasing choice), gaps between lists 1.7 ms + a submission sent and
  not begun 0.85 ms (13.5 a frame), compute 191ecaed 1.3-1.7, 8bbcbda6 1.4,
  39f0 0.95, the draw 25ebc920+60aa3af5 0.88. Diag-build card shares are not
  to be used for "who waits for whom" again.
- 09/12, the card's gaps in release (CLANCY_CARD_TIMES, a frame of ~34.8
  ms): lists of one submission 0.82 ms (211 boundaries, ~4 us each, the
  driver's), a submission sent and not begun 0.88 ms (behind a wait for the
  copy queue 0.40 in 5.5, with no wait 0.48 in 8: the card ran dry before the
  next submission), lists behind copies back 0.41 ms, the measure's own
  timestamp read-backs 0.39 ms. What could be won is about 1 ms (~2.5%),
  most of it by sync changes (copies on the graphics queue) of the kind that
  removed RDNA 2 devices before, and under the runs' ±3% noise: not started.
- 09/12, compute 8bbcbda6008eaa37 (1.39 ms a frame in release, the
  second-heaviest compute), offline by the other session (08/12 dump, still
  the current translation; RGA gfx1101): 8x4 groups (wave32 by size), 144
  VGPRs, 96 SGPRs, no scratch, no spills, no LDS, 74 v_readfirstlane (39f0:
  26,819), no waterfalls. One uniform outer loop (~80% of the ISA) with 307
  scalar loads, 39 shadow samples (sample_c_lz in small per-lane PCF loops)
  and 33 vmcnt(0) waits an iteration, a full drain at the back edge (the
  compiler's; no barrier in the DXIL): latency-bound by the console
  program's shape and its dispatch size. No translator lead.
- 10/12, 1.7's translator ports (#3758 control-flow simplification,
  #3883 bitcast phis, #4584 f16 interpolation, #3586 ray-query TMin, #4293
  scalar destination refused), every shader translated again: the D3D12
  debug layer through the whole translation and the fixed start, 0 errors;
  release s17-* against 1.6.3 s163-*: 30.7/30.0/30.7 fps against
  30.1/29.9/30.8 (+0.6%, the noise), p99 39.3 against 39.0 ms, the card's
  memory the same; the captures the same (lighting, shadows, textures). Left
  out for now: #432 (the tiled shadows' lane pairs, the other way from ours,
  NVIDIA only: needs a player with an NVIDIA card), #3875 and 90cbf68 (the
  scoped cache keys: a large refactor, no change to what is translated).

## 1.7 (roadmap, 09/12)

The release that translates every shader again, once (players wait the
first start, as in 1.6.0), so everything that changes translated shaders
goes in it together:
- larp #3586 (inline ray queries: a negative TMin clamped), #3758 (control
  flow simplified), #3883 (bitcast-only float phis retyped), #4584 (f16
  interpolation destination and modifiers), 90cbf68 (the wave32 retry in
  the rules key); #3758 and #3883 checked bit-exact first.
- larp #432 (2fb7dd3 + ffc5094): six tiled-shadow programs out of lane
  pairs on 32-lane hosts; changes the picture on NVIDIA only, so checked on
  an NVIDIA card (foliage, fences, clothes) before it goes in.
- A Linux version (the user, 09/12): Clancy under Proton/Wine with
  vkd3d-proton. The code already has Wine paths (`host::on_wine`, the
  sparse/tiled fallbacks, CLANCY_WINE_NO_SPARSE, LOOP_EXIT/JOIN_EDGES off
  under Wine), carried from the larp-amd base, never run here. To do: a
  Linux test machine (or a player who tests), a Linux zip (the same
  clancy.exe, a launch script for Proton/Wine in place of the Windows
  launcher, or the launcher under Wine), what the launcher's downloads
  (Agility SDK, FSR, XeSS) mean there, the README's Linux section, and
  upstream's Linux release notes (larpcity v1.3.1-linux-rc.1) read for
  what they needed. Tested by players only (the user, 09/12: no Linux
  machine here): ship it marked as a test build, with zip-logs and the
  crash report as the way back, and a short checklist for testers (distro,
  Proton or Wine version, card and driver, what worked).

## Next

- **Waterfall loops in compute 39f0e9aeb156a61c** (0.94 ms a frame at the
  courtyard): RGA gfx1101 gives 256 VGPRs, 2.4 KB scratch, 491 KB of ISA
  with 26,692 v_readfirstlane and 16,459 s_xor: AMD's compiler makes a
  waterfall loop for each of the 27 heap handles the translation marks
  non-uniform (113 are uniform). Those indices are phis at control-flow
  joins: on the console an SGPR inside the program's own readfirstlane
  loop, here a value per lane. Forcing them uniform is not safe (compute
  indices are often a thread's own: green water on RX 9000 when first-lane
  reads were tried for compute; marking all non-uniform crashed amdxc64).
  Checked since: the 27 non-uniform handles serve 27 buffer loads, one
  each (16 distinct indices, one of them for 10 handles), so their
  waterfalls are a few hundred instructions, not the bulk. The bulk is
  the control flow: 1,743 DXIL blocks became 129k ISA lines, 16,459
  s_xor (exec masks of divergent branches) and 26,692 v_readfirstlane
  (uniform values taken back to SGPRs for branch tests). So the waterfall
  idea is not the fix; the cause is how AMD's compiler takes this
  program's per-lane control flow (an open question, no fix at hand).
  08/12 evening: restructured control flow alone does not help (the
  round trip above, slower); the 256 VGPRs and the spills stay. The open
  question is which values the console keeps in SGPRs that the
  translation makes per-lane. 191ecaed66eea3b1 (1.1 ms) is a
  hand-written HLSL replacement of the shadow cascades (6,548 lines): left.
- Measured since (valuestats, 6 min): every wait compares with >= (code
  7), all on one address, ~1,500-3,500 a minute (under one a frame), and
  no list's value write writes it (the title's own fence in memory). So
  the waits explain at most ~0.5 ms a frame; most of the gaps are the
  ~60 us each of the ~13 submissions a frame and the list boundaries.
  Next: whether consecutive title submissions with no signal or wait
  between them can go in one ExecuteCommandLists (count them first).
- **Card-side waits for the title's memory values** (smaller than first
  thought, see above; 08/12 evening: no host list ends at a value write in
  the standard start, 0 a frame, so nothing to win there): where a list
  writes a value another queue waits for, cut it at that write too and
  signal a D3D12 fence there; the wait becomes the queue's Wait on that
  fence, and the part behind it is sent at once instead of when the CPU
  sees the value. Works where the title's values are counters that only
  grow and the waits compare with >= (the usual form between queues).
  First a diagnostics pass: the comparison codes and whether each
  address's values only grow, over a few minutes of play; then the switch
  (CLANCY_FENCE_WAITS), A/B, and the debug layer run (barrier and fence
  changes need zero errors).
- 8 GB cards: the alias pool page by page as the console shares it (the
  0.9 GB MIN=1 costs), then the automatic stream budget near 3000 MB (sound
  stutters at 2425); device-removed reports on RX 6600/6750 XT and RTX
  4060 (#13-#25) with the DRED records the next runs bring.
- Card time: the heaviest programs (replacement shaders, or translator
  forms), the gaps between lists (~1.8 ms a frame).
- Long frames in motion (streaming, pipelines made at first draw).
- RAM: ~24-30 GB committed in play on a 32 GB PC.

## Later (06/12, the user: after the main goals)

Upstream pull requests still open (not merged) that DelusionFix
(github.com/DelusionalWizard/DelusionFix, GPL-3.0, a copy of the source
with them merged) carries. To port from the pull requests themselves, one
at a time, each behind a switch and measured:

1. gamingwithhomie/larp#615: tile-unmap queue stalls, the hitch when the
   upscaler's mode changes (contexts kept across a reset), streaming.
2. #687: concurrent misses of the same shader in the cache made once.
3. #709: the title's range allocator slot-ensure race (long-session
   freeze).
4. #771: buffer-only copy barriers instead of a full drain (opt-in).
5. DelusionFix's low-memory mode for cards under 10 GiB (tighter caps,
   earlier release; no quality cut), tried by simulating 8 GB here.
6. Maybe: #763 (audio crackle in long sessions), #716 (indirect dispatch
   split above 1440p). Closed unmerged, see why first: #497, #669, #713.
