Base: ka1qux/clancy-larp @ 2aa5066 (v1.7.6, GPL-3.0-or-later).
Apply: git am engine/candidates/clancy-r6-f3556d5/*.patch on that commit (supersedes clancy-r6-4f8fd9d).
Build: DXC set, cargo build --release -p clancy (MSVC environment). Runtime code = f3556d5 (077ab47 adds a test only).
Adds over 4f8fd9d:
- f3556d5 d16 results (image samples, image loads, typed buffer loads read as halves) round toward zero, as the
  memory unit does. Measured on the RX 7900 XT for every d16 path (tests/d16_samples.rs: 4M f32 values each,
  point and bilinear samples, image loads, typed buffer loads; the host uses image_sample/image_load d16 and
  buffer_load_d16_format_x): every result that differs from nearest even is the toward-zero value (2.0M of 4.2M),
  none other. The console's RDNA2 unit is taken to round as its successor does; the nearest-even lowering was an
  untested shortcut. On a native 16-bit host the conversion is fptrunc, which AMD's compiler folds into the
  sample (image_sample ... d16): the conversion disappears.
  RGA gfx1100: pixel 659fe9ca 2463 -> 1756 instructions (VGPRs 64 -> 59), pixel 59b1ba49 2592 -> 1938 (79 -> 74),
  mesh b0c25c47 2200 -> 2039.
- 077ab47 tests/list_boundaries.rs: a command-list boundary costs the card 1.0-2.3 us (3072 dispatches as 1 to 768
  lists of one ExecuteCommandLists): the title's ~208 lists a frame are worth <= ~0.4 ms; merging them not pursued.
Results (native 3840x2160, FSR native AA, no FG, RT on; boat cutscene of the bench save; ALL compared on the same
window, 66-166 s after the metrics' world frame, scripts/clancy/clancy_analyze.py --world 66):
  ABAB timed (CLANCY_CARD_TIMES=1), card times averaged over the same window (card-window.csv):
    n1 4f8fd9d 28.59 FPS | n2 f3556d5 28.93 | n3 4f8fd9d 28.34 | n4 f3556d5 28.61  -> +1.1% (both pairs)
    vertex 4e35b816 + pixel 659fe9ca 0.149 -> 0.109 ms/frame, mesh c89489af + pixel 59b1ba49 0.131 -> 0.103
    (both pairs agree; untouched programs move +-0.04 ms: the program-time noise floor)
  cold m1 (f3556d5): world at 123 s, shots clean, no device errors.
Correction to R6-C6 (clancy-r6-4f8fd9d): its untimed 29.01 -> 29.37 compared windows 6 s apart (the bench stopped by
a 5 s poll). On the same window: untimed i3 29.01 -> l3 29.25 (+0.8%); timed i2 28.29 -> l2 28.81 (+1.8%).
The bench (scripts/clancy/clancy_bench.ps1) now stops on the metrics clock and keeps every card-time report.
