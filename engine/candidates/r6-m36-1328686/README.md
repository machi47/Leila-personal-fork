# r6-m36-1328686 (R6 development source, 2026-12-10)

71 patches on 070c33b (worktree D:/Dev/leila-r6m, branch r6-m1); source tree 6b9b7a6dccd8820630c98f7389c1a5871cb8d109.
Supersedes r6-m19-ec9bfa0 (its 46 patches are the first 46 here). Apply: `git am engine/candidates/r6-m36-1328686/*.patch`.
This is the complete cumulative delta behind every build from r6-m20 to r6-m36; every identity named in R6-STATE
(0288b81, 6b12977, baf177a, e3583e1, 889507c, 7edacff, dbce8f8, e84a1f2, 3762f78, ...) is in it.

Builds (production profile; local exes, sha256):
- r6-m36-split (1328686): 2ACE1DB17D1BFF62D71997B0EF8E99C3E95D48B376D9F4CDD1E9E46CAC4A3D57
- r6-m35-parkidle (30215a6): 2D4C01211ED899AA325AAC58577D02B1F0ECF06E984117B7A1F7DC444ED57663
- earlier builds: first 16 hex of each exe's sha256 in `engineering/r6-closure/data/run_receipts_n079_n127.md`
  ("not kept" where the exe was since removed).

Added since r6-m19 (disposition; runs in the receipts file):

| commit | change | status |
|---|---|---|
| 776c86c | compute pipelines built at the title's creation | default on; stutter work |
| b476f8e, f4e0f8c | landing left on the card under the in-game A/B phases | measurement harness |
| e49352a | the title's GPU heap defragmenter runs (it was left out and broke character meshes) | default on; correctness |
| 981c083, 6b12977, baf177a | M10 part A: alias title buffers of one physical run share one shadow (`LEILA_PHYS_IDENTITY=1`) | off by default; n079/n080/n081: essentially inactive (2 shares) = insufficient coverage, not a measured neutral of active sharing; lifetime gap #3 open |
| e3583e1 | sampler takes nameless driver/runtime threads | diagnostics |
| 889507c, 0288b81 | Radeon Anti-Lag takeover (`LEILA_ANTI_LAG=on`) | opt-in; ABBA n088-n091 neutral |
| f40617c, 7edacff, dbce8f8, e84a1f2, 2bf4da3 | M11: alias map, mirror windows share one card copy (`LEILA_WINDOW_SHARE=1`), section-offset naming, landed-bytes census | off by default; built and engaged nowhere: 0 aliases in n093-n100, 0 bytes taken again in n101 |
| 3762f78 | translator: boolean selects as lane-mask logic (`LEILA_I1_SELECT_LOGIC=1`) | opt-in; -4.6 % VALU offline, n107-n110 neutral |
| 5dba56b | card idle gaps booked by ExecuteCommandLists call | measurement |
| e1c8cc8, 9698080 | `LEILA_ONE_CALL=1`: joined parts in one ExecuteCommandLists call | opt-in; first form lost the device (n116/n117, one barrier list reused within a call), fixed; n119/n120 neutral |
| 213ae67, e4573f9 | card-step exits; card-empty time by submission phase | measurement |
| 25f5210 | shader cache key: `LEILA_MESH_STATIC_COUNTS`, `LEILA_EXIT_CAP_REPORT` (keyed only when set) | correctness |
| 5280162 | `LEILA_STARVE_CUT=N`: a submission met by an idle card sends its first N lists alone | opt-in; n126 neutral, B0 arm unmeasured |
| 30215a6 | parked (PC-memory) texture copies idle >= max(host idle, 10 s) let go while the PC is short of memory (`LEILA_PARKED_IDLE=0` = old) | default on; plan115 measuring |
| 1328686 | list meter split by heavy/light frame class | measurement for the alternating-frame lead |
