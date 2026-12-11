# r6-m41-b293ccb (R6 development source, 2026-12-10)

82 patches on 070c33b (worktree D:/Dev/leila-r6m, branch r6-m1); source tree 08931d506a34209a33f5734b3ff45814276ecc20.
Supersedes r6-m39-b864a9c: its 75 patches are the first 75 here. Apply with `git am engine/candidates/r6-m41-b293ccb/*.patch`.
The READMEs of `../r6-m39-b864a9c/` and `../r6-m36-1328686/` give the disposition of patches 1-75.

Builds (production profile; local exes, sha256):
- r6-m40-aq (4ec0643, tree 715152c3): 693783F307BD8A8703DD15F48762F85FF01D2942263599C651FC0F1FC0E994E8
- r6-m41-lw (b293ccb, tree 08931d50): C78B90816CB07557D90DDE38B9088CAE133397E14A83578D3BC2D3860914D445

Added since r6-m39. Runs are native 3840×2160, DLAA, FG off, gameplay window 170–237 s, native bench env (plan113 line 1):

| commit | change | status |
|---|---|---|
| 2e5a647, de7683e, b590393, 7a43d93, a9aefef, 4ec0643 | the title's compute-queue lists run on a host compute queue: typed host lists, compute-only state, cross-queue waits from the planner | opt-in (`LEILA_ASYNC_QUEUE=1`), neutral-to-negative: plan122 21.72 vs 22.04 FPS, card idle 2.3 → 0.8 ms; the power-limited card gains nothing from overlap |
| b293ccb | DX9 multiplies speculated per wave: plain products in side-effect-free segments, one NaN test per leaving value, `waveAnyTrue` branch to a min-cut recomputation with the exact form (`emit/bitcode/legacy_wave.rs`, rdna bit 16) | default on; GPU-exact test, 80 hottest title shaders pass dxv; offline RGA on 32 hot CS: executed VALU −8.3 %, occupancy −3.4 %. In-game ABBA plan125 (n153–n156) in progress |

Rejected offline, not committed (see `R6-STATE.json` `failed_or_neutral`):
- one bounded-roots check per block for DX9 multiplies: covers 3–31 % of sites
- greedy segment extension: VGPRs +9..+12 mean, occupancy lost on 7 of 32 hot CS
