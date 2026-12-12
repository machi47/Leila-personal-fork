Base: ka1qux/clancy-larp @ 2aa5066 (v1.7.6, GPL-3.0-or-later).
Apply: git am engine/candidates/clancy-r6-0078ece/*.patch on that commit.
Build: DXC set, cargo build --release -p clancy (MSVC environment).
Result (c17, native 3840x2160 FSR native, FG 2x): picture correct; 20.94 rendered FPS, about 42 shown.
