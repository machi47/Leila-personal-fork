# r6-m1-14cbff4: section card memory (M1) on the R6 development tree

Base: leila-engine 070c33b (106-patch head). Apply in order with `git am`.

- 0001-0014: FG work as in r6-dev-9259a4c (camera, letterbox, FSR UI layer, debug checker, probe fixture).
- 0015 (e96e2c1): FSR UI layer keeps Leila's own overlays (FPS line, F3 panel) above the title's interface.
- Section card memory (M1):
  - 823f2f1: title buffers over shared physical pages are reserved buffers tiled onto one device-local home per section (64 KB tiles, 32 MB heaps), so aliases share GPU bytes as on the console. `LEILA_SECTION_CARD=0` turns it off.
  - 8a1ff56: a landing writes its bytes into the host copies of sibling aliases on the same home, instead of fanning out through the write watch.
  - 14cbff4: build fix (once-guard).

Built as r6-m1 (D:/Dev/leila-out/r6-m1). First gameplay run r64 (NOFG): 19.32 title FPS, about 504 MB of buffers homed. That's within noise of r62/r61 (20.0), so no gain yet. The landing round trip still gates the sender; see engineering/R6-STATE.json.
