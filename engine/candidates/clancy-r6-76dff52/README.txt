Base: ka1qux/clancy-larp @ 2aa5066 (v1.7.6, GPL-3.0-or-later).
Apply: git am engine/candidates/clancy-r6-76dff52/*.patch on that commit (supersedes clancy-r6-5a1aa75).
Build: DXC set, cargo build --release -p clancy (MSVC environment).
Adds over 5a1aa75:
- 76dff52 fixed-place descriptors: a heap index loaded at a fixed place of a table (the parameter's table plus
  constants, as the address analysis traces it, through register copies) skips the AMD first-lane read, and so does
  the constant view of such a table (the same value in every lane, helper lanes and both console waves of a host
  wave). First-lane reads: 48e74d16 49 -> 18, g-buffer 6318f669 77 -> 13, 6695d7f5 135 -> 58 (now at the console's
  own count). Output modifiers (omod, clamp) of a pick between +0 and a value go on the value (they keep +0), so
  AMD folds a DX9 product's clamp into its multiply (separate clamps 43 -> 1 in 48e74d16).
  RGA gfx1100: lighting pixel programs -3.6..-4.3% instructions against 5a1aa75.
Results (native 3840x2160, FSR native AA, no FG, same scene ~3100 draws/frame):
  g3 5a1aa75 26.98 FPS, p95 44.5 ms; h3 76dff52 27.42 FPS, p95 44.0 ms (c21 base 23.75).
  Card time (timed runs): program time 30.45 (g2) -> 28.03 ms/frame (h2); g-buffer pixel eb85ee57 0.755 -> 0.392 ms,
  6318f669 0.463 -> 0.378 ms. Cold run h1: shots clean, no device errors.
Tried and removed: a DX9 product with a factor in an SGPR tested on its own (shared compare): the masks stay live,
  SGPR spills (+144..+214 v_readlane), pixel programs +1..3% instructions.
First start after this build: the AMD driver rebuilds the pipelines once (~13 minutes).
