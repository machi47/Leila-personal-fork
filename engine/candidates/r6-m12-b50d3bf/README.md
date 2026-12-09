# r6-m12-b50d3bf (R6 development source, 2026-12-09)

37 patches on 070c33b (worktree D:/Dev/leila-r6m); engine tree 4a782c53dcf6abdcb41e0c89ee83ceb22db10b28.
Supersedes r6-m10-7351af5 (its 34 patches are the first 34 here). Apply: `git am engine/candidates/r6-m12-b50d3bf/*.patch`.

Added:
- ef991f8 card times by the title queue a list was sent to (`LEILA_CARD_TIMES=1`, measurement): sized a host compute
  queue at ~2.1 ms a frame (n008), rejected as a first implementation.
- eaeb20d card meter: queue calls and list resets outside the meter's lock (per-queue order lock instead).
- b50d3bf mesh shaders: the console's own output counts (`MSG_GS_ALLOC_REQ` → `SetMeshOutputCounts`, hoisted to the
  nearest block every lane of the group runs once) and one primitive store per lane at the program's end, instead of
  128/128 declared counts and a degenerate pre-fill. `LEILA_MESH_STATIC_COUNTS=1` restores the old lowering.

Measured (CONSOLIDATION-2026-12-08.md §8): all 485 dumped mesh shaders translate and pass dxv; MS_VS_TransformD
LDS 11,776 → 1,024 bytes; f111 replay picture bit-identical (blake3 f632418c); native 3840x2160 A/B n019–n022
neutral (21.80/21.88 vs 21.85/21.80 FPS).

Builds: r6-m12-prod leila.exe sha256 5eb257a64556a90263840d62c051bd8cec3d2b1ff8182f9697bb642dea6721f6;
r6-m12-diag (diagnostics feature) sha256 f557fcc0e50876dccb39fe5371717c95d2abb8cae40669b1645e1cbeb7034556.
