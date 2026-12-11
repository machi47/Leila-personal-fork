# r6-m47-4375aa0 (R6 development source, 2026-12-10)

92 patches on 070c33b (worktree D:/Dev/leila-r6m, branch r6-m1); source tree 0518db11715c7d6e5deb1b04d35aa504499cd60a.
Supersedes r6-m41-b293ccb: its 82 patches are the first 82 here (identical apart from the `[PATCH n/m]` numbering).
Apply with `git am engine/candidates/r6-m47-4375aa0/*.patch`.
The READMEs of `../r6-m41-b293ccb/`, `../r6-m39-b864a9c/` and `../r6-m36-1328686/` give the disposition of patches 1-82.

Builds (local exes, sha256; the build name embeds the source tree as `engine-<tree12>`):
- r6-m42-mv (9541d3b, tree dba68625a9c1, production): BC31FA6C4FFC1E48B27206C0A7273ABFD4381E18A7520E59A3C23C820A181B69
- r6-m43-diag (547f72f, tree a6d02cd4f624, diagnostics): 71E72C538C58205DF33CC18A2B1281284C96ECA9A03FF68B11591C026FE9B2F1
- r6-m44-diag (5487cc6, tree c582a62b8093, diagnostics): 29B4143121B33BA9E084699FD860030EDA2A57AE49378E21A333BB7E47DA35A0
- r6-m45-diag (e0aa8d5, tree 0dfad92c3fdd, diagnostics): 68C9078B4CE80C061149798B8DEA12F2715876297B6FC26CED70837988C31C20
- r6-m46-diag (b127536, tree ef507815793a, diagnostics): 6F63D91A9DCF213106CFD661551618B4E0B53D98C0252219CBC81E60F1907A1B
- r6-m47-diag (f978407, tree a6238bbb3947, diagnostics): 46503B61A5EBEA8ACCE1252F4EC57777D686B54D3A8E8C92689CD104DA67D5F0
- 775f508 (test only) and 4375aa0 (opt-in, default off) have no game build yet.

Added since r6-m41. Runs are native 3840×2160, DLAA, FG off, gameplay window 170–237 s, native bench env:

| commit | change | status |
|---|---|---|
| 1cc5c75 | DX9 multiply wave speculation (b293ccb) made opt-in (`LEILA_RDNA_FLOAT=31`) | plan125/126 (n153–n158): net negative at native 4K, 21.59 vs 21.88/22.20 FPS, card lists +0.8..0.9 ms |
| 9541d3b | M0-relative moves (`v_movrels/movreld/movrelsd`) with a run-time index over ≥ 8 registers go through a private array instead of select chains | default on. Offline 7b2c3c1d: VALU 3254 → 1957, VGPRs 120 → 93. plan127 ABBA (separate warmed caches): r6-m42-mv 23.26/23.12 FPS, card 37.09/37.15 ms vs r6-m41-lw 21.70/21.94 FPS, card 40.15/40.06 ms (+1.37 FPS, card −3.0 ms). Unit test on hardware + WARP; f111 replay `--differ`: 132 commands of changed pipelines exact (13 with written data) |
| 547f72f, 2785ad3 | per-block heap handles (`LEILA_SHADER_OPT` bit 512) | reverted: byte-identical gfx1100 ISA on 8 hot CS (the AMD compiler re-merges handles) |
| 5487cc6 | replay: device-removal reason and debug-layer errors after each loading step | diagnostics (replay only) |
| e0aa8d5 | replay `--differ`: each command of a changed pipeline judged alone from kept inputs (A, B, A, A), written pieces counted; per-heap descriptor checks | diagnostics (replay only); used for the movrel validation |
| b127536, f978407 | replay: textures viewed in another same-size format are created with those formats castable (incl. ones the recorder saw only as back buffers) | fixes device removal replaying native capture n164 (R9G9B9E5 views of R32_UINT); n164 replays in 203.8 ms, deterministic |
| 775f508 | test: cube face ops (V_CUBEID/SC/TC/MA_F32) match the console definition on ties, signed zeros, infinities and NaN | passes on hardware and WARP; a major-axis rewrite of the lowering was rejected (worse in RGA) and not committed |
| 4375aa0 | branch conditions built only from scalar-register values go through `waveReadLaneFirst` (`LEILA_RDNA_FLOAT` bit 32) | opt-in, default off, not yet measured in game. 28 hot CS pass dxv; shader unit tests: no new failures. RGA on 27 of 28 hot CS: neutral to slightly worse; the single-atom probe on ActivateRays 39f0e9ae: v_swap 4975 → 1928, scratch ops 4635 → 3603, readfirstlane 13841 → 17842 |

Unavailable: no in-game result yet for 4375aa0, and no faithful native capture with page buffers off (plan129 was stopped by Claude Code's memory-pressure reaper; n165 is partial and unusable).
