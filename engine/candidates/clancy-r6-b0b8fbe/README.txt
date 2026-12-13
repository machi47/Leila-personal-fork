Base: ka1qux/clancy-larp @ 2aa5066 (v1.7.6, GPL-3.0-or-later).
Apply: git am engine/candidates/clancy-r6-b0b8fbe/*.patch on that commit (supersedes clancy-r6-7b6a327).
Build: DXC set, cargo build --release -p clancy (MSVC environment). Runtime code = b0b8fbe.
Adds over 7b6a327 (see clancy-r6-7b6a327/README.txt):
- 475fe40 texel path bench (test only); 75961df GPA: a layer list's GPA list ends at its close.
- e265a17 AMD float bit 4: one zero test a block for a factor several DX9 products share (opt-in).
- acb66ec made bit 4 the default; b0b8fbe takes it back (default 0b1101 again), because in gameplay it loses:
  untimed native 3840x2160, WorldS 170, alternating, same warm cache:
    sg1 7b6a327 29.55 | sg2 acb66ec 28.83 | sg3 7b6a327 29.11 | sg4 acb66ec 29.03 FPS.
  RGA gfx1100: bit 4 cuts 3.5 % of VALU over 29 hot compute programs but adds 21 % SALU.
b0b8fbe emits the same shaders as 7b6a327 under different shader keys; the kept build stays 7b6a327.
