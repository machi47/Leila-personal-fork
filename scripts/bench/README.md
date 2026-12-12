# Native bench harness (owner machine)

The exact scripts behind every run label in `engineering/R6-STATE.json` (n001 onward). Paths are the owner's
(`D:\Dev\leila-out`, `D:\Dev\leila-bench`, game at `D:\Games\GTA6\GrandTheftAutoVI`); edit them for another machine.

- `build-engine.ps1 <name>`: release build of HEAD of `$env:LEILA_SRC` into `D:\Dev\leila-out\<name>\leila.exe`
  (commit first; the tree hash shown on the overlay is the source identity).
- `check-r6m.ps1 -Log <log> -Args2 '<cargo args>'`: cargo test/build with the same environment.
- `bench.ps1 -Exe <exe> -Label <label> -SetList 'A=1;B=2' -ExitAfterWorldS 240 -Cache <dir>`: one isolated run
  (own LEILA_HOME / DATA_DIR / cache, copied save, launcher profile, mouse never captured). `NOFG` in the set
  list turns frame generation off; acceptance counts rendered frames only.
- `drive.py`: unattended menu driver (Enter until the world draws, one cutscene skip, then no input).
- `series.ps1 -Plan <plan>` / `series_guarded.ps1` (stops the bench if free RAM falls under a floor):
  plan lines are `label|exe|SET;SET|cache-dir`, run one after another (ABBA order for A/B).
- `analyze.py <run> --gameplay`: FPS and the per-title-frame card split (card_lists_ms, card_idle_ms,
  waited_card_ms, prep_ms...) over gameplay rows of `frames.csv` (schema: `engineering/frame-csv-schema.md`).
- `visual.sh PLAN EXITW EVERY COUNT`: short warm run with screenshots once gameplay FPS steadies.

Native acceptance settings used since n150: `NOFG;LEILA_DLSS_MODE=dlaa;LEILA_NATIVE_1440P=1;
LEILA_NATIVE_SIZE=3840x2160;LEILA_RT_HEAP_MB=8000;LEILA_SCENE_POOL_MB=1600;LEILA_LEAVE_OUT=731a39171b568298;
LEILA_CARD_TIMES=1;LEILA_RDNA_FLOAT=15` (hardware RT off: a quality limitation, 561 RT dispatches left out).
