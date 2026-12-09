# r6-m15-8721b04 (R6 development source, 2026-12-09)

41 patches on 070c33b (worktree D:/Dev/leila-r6m); engine tree 84079e8a0ada0bedd8202cf9b75bfc46ab209bcb.
Supersedes r6-m12-b50d3bf (its 37 patches are the first 37 here). Apply: `git am engine/candidates/r6-m15-8721b04/*.patch`.
Production behaviour is unchanged from r6-m12: everything added is replay tooling or diagnostics-only.

Added:
- 4eeaa64 replay `--retranslate` applies the launcher defaults and reports why the first pipeline refused the
  folder's shaders. The bench profile's translation switches still come from the environment (`emit_env.sh`:
  `LEILA_VIEW_START_REMAINDER=0 LEILA_SIZE_FROM_TABLE=1 LEILA_HW_RT=0 LEILA_BVH_BUILDER=0` + play defaults); with
  them all 867 f111 pipelines take retranslated shaders (before: 818 refused, silent fallback, 84 ms loops).
- 4a1d692 / ae1e1be `LEILA_CEILING=legacy` (diagnostics builds only): every DX9 multiply plain. Native in game:
  card time −2.9 ms (39.73 → 36.82, plan73). The `barriers` item was removed: it never engaged (narrow path is off
  by default); `LEILA_BARRIER_TEST=groups|both` is the working switch (plan76: not a lever, see CONSOLIDATION §10).
- 8721b04 timeline spans per step of a host list reset (the n010 native timeline charged 9.3 ms a frame of card
  idle to "resetting a host list").

Builds: r6-m13-ceil-diag exe sha256 062C46AF...; r6-m14-ceil-diag C63AE2EC... (tree 7a4a7b64);
r6-m15-reset-diag 340122C91612F7A7E635C6774926C6333BF4C79B2F58B0A1FD362E098C44AC03 (tree 84079e8a).
