Base: ka1qux/clancy-larp @ 2aa5066 (v1.7.6, GPL-3.0-or-later).
Apply: git am engine/candidates/clancy-r6-056a5ad/*.patch on that commit (supersedes clancy-r6-44bb152).
Build: DXC set, cargo build --release -p clancy (MSVC environment). Runtime code = 056a5ad.
Adds over 44bb152:
- afba945 tests/: clear_rate_bench (ignored): what one clear of a 3840x2160 target costs the card by format and creation.
  RX 7900 XT: 128-bit clears 0.325 ms whatever the creation (all 132.7 MB written at ~408 GB/s); 64-bit 0.014, 32-bit 0.009
  (metadata). Test only.
- 056a5ad texevents/heaps: the uploads into title texture objects' host copies (14 lock-written textures a frame in the
  world, 0.77 MB, x3-diag-texev) are detiled into an arena placed in card memory the CPU maps
  (heaps::Kind::CardMapped = D3D12_HEAP_TYPE_GPU_UPLOAD, write-combined, never read back) instead of PC upload memory, so
  their copies on the graphics queue read VRAM, not the PC's memory across the bus. Falls back to PC upload memory without
  GPU upload heaps. Only this feed uses it (mips reads its upload memory back: kept in PC memory).
Results (native 3840x2160, FSR native AA, no FG, RT on; bench save's cutscene; window 66 s on), CLANCY_CARD_TIMES=1:
  layer "uploads into texture objects": tc1 0.021 | tc2 base 0.094 | tc3 0.030 | tc4 base 0.116 ms a frame
  FPS (timed runs): 29.39 | 28.87 | 29.12 | 29.23 -> within run noise; non-gap card time 31.84 | 32.15 | 31.80 | 31.85
  The gap after the layer (front-end time between submissions, ~0.23-0.30 ms) is unchanged: it belongs to the layer's
  own ExecuteCommandLists call, which must precede the sends' fence signal.
  Correctness: clancy-gpu lib tests 632 pass; dense 1 s shots d3 vs d1 (44bb152 tree) match shot for shot.
