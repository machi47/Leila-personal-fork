# r6-m10-7351af5 (R6 development source, 2026-12-08)

34 patches on 070c33b (worktree D:/Dev/leila-r6m); engine tree 55802cefd0835aaa4d3ad241352755c0900f57fc.
Supersedes r6-m9-46c89c2 (its 33 patches are the first 33 here). Apply: `git am engine/candidates/r6-m10-7351af5/*.patch`.

Added: 7351af5 direct ExecuteIndirect off by default until qualified (`LEILA_INDIRECT_DIRECT=1` opts in), so the
production defaults equal the measured configuration (p129: 29.59 rendered FPS 1440p→4K; n002: 22.86 native 3840x2160).

Build r6-m10-prod (build-engine.ps1): leila.exe sha256 a8ee162a9b62fd365bdacf008eca9db48e159b4ea241cd4921d1650fab03e10d.
Play configuration: `engine/play/r6-m10/PLAY.ps1` (1440p scene, FSR 4 to 3840x2160, FSR 4 frame generation 2x, RT off).
