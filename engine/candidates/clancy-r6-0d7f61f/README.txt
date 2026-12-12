Base: ka1qux/clancy-larp @ 2aa5066 (v1.7.6, GPL-3.0-or-later).
Apply: git am engine/candidates/clancy-r6-0d7f61f/*.patch on that commit (supersedes clancy-r6-a86c24c).
Build: DXC set, cargo build --release -p clancy (MSVC environment).
Adds over a86c24c:
- de37ff2 native half operations for the console's 16-bit float results on AMD (CLANCY_NATIVE_HALF=0 keeps the f32 forms).
  Exact on an RX 7900 XT for all 2^32 inputs (crates/clancy-shader/tests/native_float_forms.rs): AMD's float->half
  conversion rounds toward zero; half add/sub/mul round to nearest even; half FMad rounds once.
- 0d7f61f AMD float forms (CLANCY_AMD_FLOAT, default 13 on AMD): FMax/FMin without the signed-zero fix-up and the
  median of three with constant bounds as a clamp (the host orders -0 below +0 as the hardware: same test file),
  and one zero test min(|a|,|b|) == 0 for a DX9 product.
Results (native 3840x2160, FSR native AA, no FG, card times off, same scene ~3100 draws/frame):
  d3 native half 24.45 FPS; e3 + float forms 25.74 FPS, p95 47.3 ms (c21 base 23.75).
  Card time (timed runs): graphics queue 34.52 -> 32.83 ms/frame with the float forms; native half took
  f8425d3c/3d002bca/f753697c below the report threshold and 71883e40 0.48 -> 0.08 ms.
First start after this build: the AMD driver rebuilds ~70,000 pipelines (~16 minutes) once.
