Base: ka1qux/clancy-larp @ 2aa5066 (v1.7.6, GPL-3.0-or-later).
Apply: git am engine/candidates/clancy-r6-44bb152/*.patch on that commit (supersedes clancy-r6-f3556d5).
Build: DXC set, cargo build --release -p clancy (MSVC environment). Runtime code = 44bb152.
Adds over f3556d5:
- 69d0fd6 tests/: the slot-table read in front of each heap descriptor (vs root constants, descriptor tables). Test only.
- 8089799 gpa: hardware counters per pass of live frames through AMD GPUPerfAPI (CLANCY_GPA_DLL, CLANCY_GPA_TRIGGER,
  CLANCY_GPA_FRAMES, CLANCY_GPA_OUT; off by default, no cost when unset). Counters rotate one pass per trigger.
  Findings it gave (R6-STATE per_pass_limits_20261212): native-4K big passes are bound by the texture/memory unit's
  request rate (MemUnitBusy/TexUnitBusy 85-92 %, MemUnitStalled < 8 %); 4.5 GB fetched, 3.1 GB written a frame
  (~240 GB/s of 800); PCIe 2 MB a frame.
- 44bb152 barriers: the title's SHADER_RESOURCE barrier entries pass as written. They were widened to GENERIC_READ
  with COPY_SOURCE access and COPY sync, so the layer's own in-list copies could read title textures barrier-free;
  RGP (native, 4009ed4) showed 260 L2 flush+invalidations a frame, about one per target-to-read transition. The copies
  that relied on the widening now bracket themselves from the texture's layout where they stand
  (HostList::layout_now / layout_of_now + barriers::around): frame generation's depth and motion-vector copies (every
  FG path, the play package's FSR FG included) and the alias copies of cast views.
Results (native 3840x2160, FSR native AA, no FG, RT on; bench save's cutscene; window 66-166 s after the metrics'
world frame, scripts/clancy/clancy_analyze.py --world 66), untimed (CLANCY_CARD_TIMES=0):
  ABAB: v0 shader-read 29.61 FPS | v1 f3556d5 29.36 | v2 shader-read 29.72 | v3 f3556d5 29.33 -> +1.1 % (both pairs)
  shot runs: w1 44bb152-tree 29.69 | w2 f3556d5 29.24
  Correctness: clancy-gpu lib tests 632 pass; 1 s shots through the scene (d1 vs d2) match shot for shot.
