# r6-m53-c3a8aeb (R6 development source, 2026-12-11)

100 patches on 070c33b (worktree D:/Dev/leila-r6m, branch r6-m1); source tree 6348d55a13e991aa2c8f3ab17fcf3d1f3a3543fa.
Supersedes r6-m47-4375aa0: its 92 patches are the first 92 here (same commits; only the `[PATCH n/m]` numbering differs).
Apply with `git am engine/candidates/r6-m53-c3a8aeb/*.patch`.
The READMEs of `../r6-m47-4375aa0/`, `../r6-m41-b293ccb/`, `../r6-m39-b864a9c/` and `../r6-m36-1328686/` give the disposition of patches 1-92.

## Correction to r6-m47-4375aa0

That README lists 9541d3b (the movrel window) as "+1.37 FPS, card −3.0 ms". **That gain was skipped work, not a speed-up.**
The optimiser treated the window, a thread's own array, as a constant table, so every write through it was lost.
CS_ShadowTileBalanceRTCost (7b2c3c1d) then read zero tile masks. On screen this showed as 16-pixel blocks of wrong
shadowing in every window build: present.bin of n164 (r6-m43-diag) and n171 (r6-m49-diag), owner screenshots of n174
(r6-m52-ub1) and n176 (r6-m48-ub). The f111 `--differ` check listed there (132 commands exact, 13 with written data) did
not catch it, and why is not established. Fixed in c3a8aeb (below).

## Builds

Local exes, sha256. The build name embeds the source tree as `engine-<tree12>`.

- r6-m48-ub (14e1af0, tree ecd050d2, production): 4F32684F2DB5B7D803D513EE9AB0D156B4EA43B31B6389F6DE81D9013F1BFDA7
- r6-m49-diag (4c6da09, tree a3d1000c, diagnostics): CA7831F737A3805356DA659F19C74FB3B57DE0B83E2D071132113C4D8C4CE0AD
- r6-m50-diag (f41b826, tree 201e2603, diagnostics): 992F1AD11B188A986898FF40326D2D7EAE2F930CE68A3FEA7988C7D73B314A0C
- r6-m51-diag (d1fcc95, tree b39d6cdf, diagnostics): 2C760ACB690B29C61EF58784CE09807E6E958D8D7EE9519AB1955EFEA1963DFA
- r6-m52-ub1 (01b0b6b, tree 41ff6ecf, production): 887599E813C0CA8BC3D31A7F115D9F629FE80829D431FE6E1FB603F3D47037E1
- r6-m53 (c3a8aeb, tree 6348d55a, production): 2ABB513A8DEE5809CFD2385E91B8613A136F373CC4E9757C316A8F0F278FFFA1

## Added since r6-m47

Runs are native 3840×2160, DLAA, FG off, gameplay window 170–267 s, native bench env.

| commit | change | status |
|---|---|---|
| 14e1af0 | uniform branch conditions only where every host wave lies inside one console wave | exactness guard for 4375aa0 |
| 5ccfb6f | pool growth: recheck capacity after an out-of-lock block allocation (owner's pool-growth-recheck.patch) | plan135 ABBA (n174–n177): pool 23.26/23.30 FPS vs without 23.31/23.11. Staging blocks: 28/25 with it, 26/27 without. FPS-neutral, and the block footprint did not shrink |
| 4c6da09 | capture/replay: CreateCommittedResource3 textures recorded with contents; `--differ` verdicts; `--differ-target` acceptance | diagnostics (replay only) |
| f41b826 | recorder: page hashes instead of kept copies for CPU-visible buffers; omitted ones filled in acceptance | diagnostics (replay only) |
| d1fcc95 | recorder: capture files flushed every 512 MB; readback mirrors only above a free-memory floor | diagnostics (replay only) |
| 01b0b6b | uniform branch conditions only for single scalar values (`LEILA_RDNA_FLOAT` bit 32) | opt-in. RGA: ActivateRays 39f0e9ae v_swap 4975 → 1474, scratch loads 4319 → 3112 (the full-formula form failed to build there). In-game ABBA pending |
| 1c713e9 | movrel window opt-in (`LEILA_MOVREL_WINDOW=1`), default off | until the corrected window is measured |
| c3a8aeb | optimiser: a private global (undefined initialiser) is never a constant table, never pure, never traced to its initialiser | fixes the movrel window. Regression test `loads_of_a_private_array_stay_after_its_stores`; opt tests 34 passed. r6-m53 screenshots with the window on and off show no blocks. Per-pipeline meter in the warm runs: 7b2c3c1d 0.87 ms (off) vs 0.33 ms (on). In-game ABBA plan138 (native 4K, RT off): window off n179 22.01 / n182 22.06 FPS, on n180 21.48 / n181 21.44. All windows cost 0.58 FPS: RGA shows the array spilling to scratch in 4edee813 (0 → 690 scratch ops) and 542cf11d (0 → 107), while 7b2c3c1d (index per lane) gains. Followed by r6m 20e5660 (r6-m55): the array only at per-lane (waterfall) sites |
