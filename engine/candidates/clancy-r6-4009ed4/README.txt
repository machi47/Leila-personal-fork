Base: ka1qux/clancy-larp @ 2aa5066 (v1.7.6, GPL-3.0-or-later).
Apply: git am engine/candidates/clancy-r6-4009ed4/*.patch on that commit (supersedes clancy-r6-76dff52).
Build: DXC set, cargo build --release -p clancy (MSVC environment).
Adds over 76dff52:
- 02c77a8 a test that records why a DX9 product with a constant factor keeps compare+select: on an RX 7900 XT the
  host's FMad keeps denormals its compare and multiply flush (16,777,215 inputs) and gives +0 where the multiply
  gives -0 (1,176,256,512 inputs). No change to translations.
- 4009ed4 shared tails copied once per edge (shader_opt bit SPLIT, emit/bitcode/opt.rs Module::split_joins). The
  console compiler merges the shared tails of its branches into one block several ifs jump to; the host compiler
  makes that structured again with flow blocks and copies (CS_ScreenProbes_ActivateRays 39f0e9ae: 256 VGPRs, 2.4 KB
  scratch, 95,467 instructions on gfx1100 vs 74,594 console). A join of <= 40 instructions that is not the merge of
  the branch above it (does not post-dominate its immediate dominator), not a loop header or latch, without a group
  barrier and whose values only its successors' joins read is copied per entering edge (growth <= the module's
  size). A block with a wave, quad or derivative operation is copied only where lanes cannot have parted on the
  way (Module::divergence). Every path runs the instructions it ran before.
  RGA gfx1100: 39f0e9ae 95 VGPRs, no scratch, 72,594 instructions; 5cf00dc3 192 -> 138 VGPRs; 0a5ecfee 192 -> 144;
  pixel 48e74d16 184 -> 144, a944b2f7 218 -> 191; no census program grows.
Results (native 3840x2160, FSR native AA, no FG, RT on, same save and scene):
  untimed: h3 76dff52 27.42 FPS, p95 44.0 ms -> i3 4009ed4 29.01 FPS, p95 41.2 ms (+5.8%)
  timed:   h2 27.14 -> i2 28.29 FPS; compute 18.48 -> 17.51 ms/frame; 39f0e9ae 1.115 -> 0.112 ms/frame,
           776d835d 0.495 -> 0.230; lighting phase 12.25 -> 11.36 ms
  cold:    h1 28.48 -> i1 29.85 FPS (same window, ~1,900 draws/frame); world at 682 s (h1 828 s); shots clean,
           no device errors.
Translation time: 39f0e9ae alone 0.41 -> ~0.8 s (the pass's dominator tree each round); the cold start got shorter.
Tried and removed this segment: llvm.loop.unroll.disable on back edges (the AMD DX12 compiler ignores it, also in
  DXC's own [loop] output); a loop counter routed through WaveReadLaneFirst (folded before unrolling).
First start after this build: the AMD driver rebuilds the pipelines once (~11 minutes).
