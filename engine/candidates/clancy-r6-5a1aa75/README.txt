Base: ka1qux/clancy-larp @ 2aa5066 (v1.7.6, GPL-3.0-or-later).
Apply: git am engine/candidates/clancy-r6-5a1aa75/*.patch on that commit (supersedes clancy-r6-0d7f61f).
Build: DXC set, cargo build --release -p clancy (MSVC environment).
Adds over 0d7f61f:
- 3a0effc first-lane reads the host need not make: a v_readfirstlane_b32 of a value every lane holds alike is the
  lane's own value in every program (CLANCY_OWN_FIRST_READS=0 keeps the read); a pixel program's heap index at a fixed
  place of a table skips the AMD first-lane read (CLANCY_FIXED_HEAP_INDICES=0 keeps it). Lighting pixel programs:
  ~2/3 of their first-lane reads gone, 5-7% fewer instructions.
- 5a1aa75 address paths: an offset clamp is left out where the module proves the offset stays below it
  (Module::bound_u32); an offset through a view that begins early is UMax(off, off + shift); on Windows AMD a raw
  byte offset through a view keeps no clamp (D3D12 bounds it by the view; CLANCY_VIEW_OFFSET_CLAMP=1 keeps it).
  RGA gfx1100: hot compute -4.1% instructions (-4.8% VALU), lighting pixel programs -4..-5%.
Results (native 3840x2160, FSR native AA, no FG, card times off, same scene ~3100 draws/frame):
  e3 0d7f61f 25.74 FPS; f3 3a0effc 25.75; g3 5a1aa75 26.98 FPS, p95 44.5 ms (c21 base 23.75).
  Card time (timed runs): graphics queue 32.83 (e2) -> 32.43 (f2) -> 31.18 ms/frame (g2); lighting 15.01 -> 14.61 -> 14.04.
First start after this build: the AMD driver rebuilds the pipelines once (~14 minutes).
