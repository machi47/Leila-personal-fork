Base: ka1qux/clancy-larp @ 2aa5066 (v1.7.6, GPL-3.0-or-later).
Apply: git am engine/candidates/clancy-r6-4f8fd9d/*.patch on that commit (supersedes clancy-r6-4009ed4).
Build: DXC set, cargo build --release -p clancy (MSVC environment).
Adds over 4009ed4:
- 0e9bfd0 divergence: a load from a thread's own global (groupshared-less private array) differs per lane. Guard
  only: 0 of the 28 census programs change.
- 4f8fd9d nearest-even f32 -> f16 narrowing in 19 DXIL operations (was 45), Lower::f16_nearest: a normal half
  rebased and rounded on the bits; a denormal half as |f| + 0.5 rounded by the host's f32 sum (from 0.5 on f32
  steps are 2^-24, the half denormal's unit); infinity from 65536; NaN quieted with the top of its payload.
  On the card against the form on the bits for every f32: 0 of 2^32 differ
  (tests/native_float_forms.rs nearest_even_through_an_f32_sum_is_the_form_on_the_bits). Used for v_cvt_f16_f32
  at nearest even, d16 image and buffer results (61 of 88 conversions in pixel 659fe9ca are d16 samples).
  RGA gfx1100: pixel 659fe9ca 4016 -> 2463 instructions, VGPRs 92 -> 64; compute 71883e40 5858 -> 4963,
  VGPRs 69 -> 58; 2f03a2df -2.6%; lighting pixel programs -0.7%.
Results (native 3840x2160, FSR native AA, no FG, RT on, same save and scene):
  untimed: i3 4009ed4 29.01 FPS, p95 41.2 ms -> l3 4f8fd9d 29.37 FPS, p95 41.1 ms (+1.2%)
  timed:   i2 28.29 -> l2 28.82 FPS; vertex 4e35b816 + pixel 659fe9ca 0.280 -> 0.189 ms/frame,
           compute 71883e40 0.213 -> 0.151; draws 9.45 -> 9.16 ms, compute 17.51 -> 17.36
  cold:    l1 29.10 FPS, world at 451 s, shots clean (office), no device errors.
First start after this build: the AMD driver rebuilds the pipelines once (~7 minutes here).
