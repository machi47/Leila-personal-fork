# r6-m19-ec9bfa0 (R6 development source, 2026-12-09)

46 patches on 070c33b (worktree D:/Dev/leila-r6m); engine tree dcdb6aba985ea30d9fdc4753205c0ba07776fa6a.
Supersedes r6-m15-8721b04 (its 41 patches are the first 41 here). Apply: `git am engine/candidates/r6-m19-ec9bfa0/*.patch`.

Added:
- 79fb9aa sampler: scan past a caller with no unwind data (diagnostics; 8122921 keeps it diagnostics-only).
- 9afb761 replay `--fold-tiny`: lists of only queries and barriers appended to the previous host list of their submission.
- 51635cb + ec9bfa0 thin lists (in game): the title's Close holds back the closing word until the submission; a list of
  only a Reset, queries, barriers, pipeline syncs and (unused) state that follows another list of its kind in the
  same submission is appended to it ahead of that word and takes no host list. `LEILA_THIN_FOLD=0` restores the old way.

Measured (CONSOLIDATION-2026-12-08.md §12): native 3840x2160, B env, ABBA n069-n072: fold 22.20/22.00 FPS vs
control 21.50/21.53 (frame 45.0/45.5 vs 46.5/46.4 ms, queue idle 2.34/2.63 vs 2.87/2.89 ms); 107 lists a frame
appended. Deferring the closing word alone (n065-n068, before ec9bfa0) was neutral.

Builds: r6-m19-fold-prod leila.exe sha256 141de3dc232eac8d8356c9546207d3a3c3ee2bd3955c3d439778ed078669d0ad.
