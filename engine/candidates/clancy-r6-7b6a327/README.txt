Base: ka1qux/clancy-larp @ 2aa5066 (v1.7.6, GPL-3.0-or-later).
Apply: git am engine/candidates/clancy-r6-7b6a327/*.patch on that commit (supersedes clancy-r6-056a5ad).
Build: DXC set, cargo build --release -p clancy (MSVC environment). Runtime code = 7b6a327.
Adds over 056a5ad (see clancy-r6-056a5ad/README.txt for afba945 and 056a5ad):
- 7b6a327 submit: the layer's sends ahead of a graphics submission (texture objects' uploads, alias pool
  initialisations, mip handles' copies, texture events' drain) no longer make an ExecuteCommandLists call and a
  card-clock signal each: their closed lists are held while the submission is prepared and go first in its first
  call. Any other graphics-queue work in between (another send's list, tile mappings and their fence, frame
  generation's list, a compare list placed first) sends the held lists ahead of itself, so the queue order is
  unchanged. The sends' fence value that compute submissions wait for becomes the first group's mark (same lock).
Results (native 3840x2160, FSR native AA, no FG, RT on; bench save's cutscene; window 66 s on):
  card times (CLANCY_CARD_TIMES=1), ha1 7b6a327 | ha2 056a5ad | ha3 7b6a327 | ha4 056a5ad:
    idle after the uploads 0.009 | 0.291 | 0.000 | 0.260 ms a frame; after the mip copies 0.044 | 0.249 | 0.050 | 0.210
    between lists in all 1.86 | 2.47 | 2.11 | 2.29; FPS 29.51 | 29.01 | 29.20 | 29.09; p99 51.2 | 58.2 | 52.8 | 58.4 ms
  untimed (CLANCY_CARD_TIMES=0), hu1 7b6a327 | hu2 44bb152 | hu3 7b6a327 | hu4 44bb152:
    FPS 29.87 | 29.46 | 29.28 | 29.41 (+0.5 %, within noise); p50 32.9 | 33.3 | 33.1 | 33.6 ms; p99 53.7 | 59.0 | 53.5 | 56.2 ms
  Correctness: clancy-gpu lib tests 632 pass; dense 1 s shots d4 vs d1 (44bb152 tree) match shot for shot.
