# r6-m39-b864a9c (R6 development source, 2026-12-10)

75 patches on 070c33b (worktree D:/Dev/leila-r6m, branch r6-m1); source tree 74afd33ba01f3d4df5ed960ffff2d743cedf1186.
Supersedes r6-m36-1328686: its 71 patches are the first 71 here. Apply with `git am engine/candidates/r6-m39-b864a9c/*.patch`.
The table in `../r6-m36-1328686/README.md` gives the disposition of patches 1-71.

Builds (production profile; local exes, sha256):
- r6-m37-ffx (7d6b4ec): 4F92A5A144D562B81E049B534D8B671F0B729CCA2DE8BB2E88D1A230880BCE69
- r6-m38-bias (9a0cb2b): D3E0B0687E41E4D3FDA5567543D44A84CE266ED22E8218722152ECF49BF70B37
- r6-m39-census (b864a9c): 606CEC19398468990E84B3AD42578CA586FB40891A200F10A6EA5ED7181CD902

Added since r6-m36. All runs are native 3840×2160, DLAA, FG off, gameplay window 170–237 s, env and cache from plan113 line 1:

| commit | change | status |
|---|---|---|
| 2f4ba26 | `LEILA_CARD_WINDOWS_MB=0` together with `LEILA_WINDOWS_BAR_MB=0` refused, with a test (#6) | correctness |
| 7d6b4ec | the FidelityFX upscaler versions the loader offers are logged; `LEILA_FFX_UPSCALER_VERSION=<part of name>` picks one | opt-in. plan118 B/A/B/A: FSR 3.1.6 at 22.89/23.10 FPS (card 37.61/37.64 ms) vs FSR 4.1.2 at 22.45/22.39 (39.01/39.19). FSR 4, the title's own upscaler, costs ~1.5 ms; default unchanged |
| 9a0cb2b, b864a9c | census of the title's sampler mip biases; `LEILA_SAMPLER_BIAS_ADD` raises negative biases toward 0 | measurement; no lever. The title makes 64 samplers, all at bias 0. plan119 n140/n141 22.20/22.12 FPS, plan120 n142/n143 22.27/21.97 |

Rejected offline, not committed (see `R6-STATE.json` `failed_or_neutral`):
- exact plain-multiply rewrite of 34fb51b8: ~0.07 ms reachable
- native half precision: the console shaders are 0.2 % FP16
- the DX9 multiply as fma + NaN test: RGA weighted bloat 1.800 → 1.808
