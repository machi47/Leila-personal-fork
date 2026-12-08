# r6-m5-5a9f267 (current R6 development source, 2026-12-08)

Complete patch series on top of 070c33b (worktree D:/Dev/leila-r6m), 28 patches; engine tree
f5b457508b6e74a1b8e348e14145d5f77099f2da. Supersedes r6-m1-39a6612 (its 23 patches are the first 23 here).
Apply: `git am engine/candidates/r6-m5-5a9f267/*.patch` on the 070c33b base (see r6-m1-39a6612/README.md for the base).

Added since r6-m1-39a6612:
- e5b62d0 resident decoded stream (opt-in since 5a9f267); title barrier access scopes replayed instead of COMMON
- 4a07ceb port of larp #247 (empty edge blocks, loop-exit caps), replay capture bounds raised
- 19fe1f9 one castable host texture for format aliases by default (+4.5 % in-game, q116-q119 ABBA);
  replay copy attribution; AMD GPA per-command counters in replay; gpa_probe example
- 5a9f267 resident decoded stream off by default (FPS-neutral; its 12 GB pushed runs into memory pressure)

Builds: leila-out/r6-m5-diag (19fe1f9, diagnostics feature) was used for p120-p122 and m123. Production builds use
leila-out/build-engine.ps1 (no diagnostics feature).

Executable configuration of the R6 bench: `leila play <game exe> --res 4k --dlss off --fg-type fsr4 --fps 1000` plus the
launcher switches recorded in each run's args.txt (bench.ps1 replicates them); NOFG adds no frame generation.
Latest measurement: m123 (r6-m5-diag 19fe1f9, NOFG, 4K/1440p FSR 4, 240 s): 26.32 title FPS, p50 37.2 ms, p95 56.1 ms
over the 97 s gameplay window; title lists 28.7 ms/frame on the card, card idle 5.5 ms/frame, submit prep 14.2 ms/frame.
