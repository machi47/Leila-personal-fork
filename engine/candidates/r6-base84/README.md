# r6 candidates on the 84-patch base

These are commits on top of the engine source the installed build was made from (patches
0001-0084, sourceCommit 8db2921). They are not part of the 0085-0106 R5 series. Apply them in
order to that tree with `git am`. Reverted experiments are kept in the series so the record is
complete.

All runs below are hands-off GTA VI bench runs on the same machine, same save and same
cutscene-skip script. Each ran for 240 s after the first heavy frame, at 4K FSR Quality with FSR FG 2x.
Title FPS is measured over gameplay only.

| Patch | What | Measured | Status |
|---|---|---|---|
| 0001 throttle outside submission lock | moves list throttling out of the lock | 18.9 vs 19.4 title FPS: no gain | off (LEILA_THROTTLE_UNLOCKED) |
| 0002 landed-page call sites | diagnostics: who reads GPU-landed pages | 78%+ of landed reads come from Leila's own shadow fan-out across aliased physical pages; about 1% from the title | diagnostic |
| 0003 HUD-less miss identities | diagnostics for FG refusals | showed the HUD-less snapshot pool (4) was exhausted | diagnostic |
| 0004 generate without HUD-less | fallback | 100% generated but warps the HUD, the bars and the overlay | reverted by 0005 |
| 0005 snapshot pool sized for submission depth (12) | FG fix | generated frames 70% -> 100%; displayed ~33 -> ~39 FPS; FG no longer toggles | **keep** |
| 0006/0007 skip repeated presents | rule-based | never triggered | reverted |
| 0008/0009 letterbox from the composite viewport | the game paints the bars in compute, so the viewport is always full | no effect | reverted |
| 0010 letterbox from the colour | four 256-byte columns of the top and bottom 30% of the HUD-less colour read back each frame; generation rectangle excludes the bars | exact-uniform test never matched: bars carry film grain (r49) | superseded by 0012 |
| 0011 edge sample log | diagnostics | bars at rows 0-40 near black (0-7/255), picture at row 130 | removed in 0012 |
| 0012 bars are dark and flat (<=12/255, spread <=4) | grain-tolerant | bars found (picture rows ~85-2070 of 2160); 19.7 title FPS (no cost); 100% generated; no crash (r51) | **keep** |

Per-pipeline GPU timing (installed build): 38 ms a frame spread over 1,404 pipelines with no hot
spot. The largest is 2.8 ms (PS_CompositeIndirectDrawBlend).

Not yet done: the memory-architecture change. It would place GPU resources in D3D12 heaps per
physical section, instead of per-virtual-address shadows kept coherent through the CPU. That is the
largest measured source of copy-back (~35 ms a frame).
