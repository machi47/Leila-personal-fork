r6-m10 play package (2026-12-08)

Start: double-click PLAY.cmd.

What it is
- Our runtime at engine commit 7351af5 (34 patches on 070c33b, tree 55802cef), production build r6-m10-prod,
  leila.exe sha256 a8ee162a9b62fd365bdacf008eca9db48e159b4ea241cd4921d1650fab03e10d.
  Its defaults equal the measured configuration (indirect execution clamped).
- Best measured configuration: 1440p scene, the title's FSR 4 to 3840x2160, FSR 4 frame generation 2x.
  Rendered ~29.6 FPS in the opening drive (p129, frame generation off); frame generation roughly doubles what you see.
- Ray tracing is off (as in every measurement so far). Indirect execution stays clamped (LEILA_INDIRECT_DIRECT=0),
  the configuration that was measured.

Where things go (all inside this folder)
- cache\  : a copy of the warm bench shader cache (cache-m2), so the first start does not compile everything.
- data\   : the game's data and saves for this package. Saves go in data\7952987A\saves\ (made on the first save).
- logs\   : each start's stdout/stderr.
- Your installed runtime, its cache and its data (%LOCALAPPDATA%\Leila) are not touched.

Known issues
- A face in the opening prison cutscene can look metallic ("robo skin"); not yet diagnosed.
- An early skip of the opening cutscene (about 10 s in) has hung the card before; let it play a little first.
- Native 3840x2160 (no upscaling) works too but is ~22.9 FPS: add to the sets in PLAY.ps1
  'LEILA_DLSS_MODE=dlaa','LEILA_NATIVE_1440P=1','LEILA_NATIVE_SIZE=3840x2160','LEILA_RT_HEAP_MB=8000','LEILA_SCENE_POOL_MB=1600'.
