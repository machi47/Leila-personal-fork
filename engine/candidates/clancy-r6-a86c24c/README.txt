Base: ka1qux/clancy-larp @ 2aa5066 (v1.7.6, GPL-3.0-or-later).
Apply: git am engine/candidates/clancy-r6-a86c24c/*.patch on that commit (supersedes clancy-r6-0078ece).
Build: DXC set, cargo build --release -p clancy (MSVC environment).
Adds over 0078ece: FSR FG under AMD's swap chain by default on AMD when frame generation is asked (CLANCY_FSR_FG_PROXY=0 keeps the layer's pacer); CLANCY_FSR_FG_ASYNC (generation as AMD's asynchronous workload, on by default, measured neutral).
Result (c25, native 3840x2160 FSR native AA, FG 2x, card times off): picture correct; 21.96 rendered FPS, frame-time p95 53.8 ms (layer pacer c22: 20.92, p95 104.5), about 44 shown a second.
