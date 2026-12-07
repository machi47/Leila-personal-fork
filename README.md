# RX 7900 XT performance work

## R5 integration source — independent Windows qualification next

This branch contains the **106-patch R5 integration candidate**, reconstructed
to tree `68f04360a4098fe02b9b28afc3e352e18d2d1402`. Lane 10 owns native
qualification and publication. See the [integration handoff](engineering/parallel-r5/delivery/09-integration/handoff.json),
[report](engineering/parallel-r5/delivery/09-integration/REPORT.md) and
[activation matrix](engineering/parallel-r5/delivery/09-integration/feature-matrix.json).
Audio/async and descriptor fixes use the ordinary guarded paths; IOCP remains
experimental/default-off. Native-half lowering and the absent producer heap
runtime are excluded from activation. No R5 release or measured FPS gain is claimed.
Saved settings and the automatic 448 MiB report workflow remain unchanged.

## Published campaign baseline

**[Download the 84-patch baseline leila.exe](https://github.com/machi47/Leila-personal-fork/releases/download/performance-6e87875f4695/leila.exe)**
from the [verified preview release](https://github.com/machi47/Leila-personal-fork/releases/tag/performance-6e87875f4695),
built from source `6e87875f4695522371f07fb1288ed39900d00cf8`.

This branch contains implemented engine, shader, texture and stability changes for
Series X / 4K output / FSR Quality on a 7800X3D and RX 7900 XT.

Close the old launcher and game, open the new EXE with the same Windows account,
keep the existing folders, and press Play. The one EXE includes the runtime and
report helper. Shader analysis changed in this release, so Play may automatically
prepare compatible shaders. Updating this launcher does not require manually
unpacking or rebuilding the game. Reports are saved about every 15 minutes during
play and on exit, each capped at **448 MiB**; **Show diagnostics** selects the
latest ZIP for attaching to chat.

- [Start here](START-HERE.md)
- [Codex execution brief](CODEX-START-HERE.md)
- [Implementation handoff and 22 engineering tasks](WINDOWS-PERFORMANCE-HANDOFF.md)
- [Automatic one-file diagnostics](engineering/AUTOMATIC-DIAGNOSTICS.md)
- [Screenshot-based source priorities](engineering/SCREENSHOT-PRIORITIES.md)
- [Current validation and measured limits](VALIDATION.md)
- [Round 4 implemented streaming, memory and shader changes](engineering/IMPLEMENTATION-ROUND-4.md)

This release passed native Windows CPU/DXIL checks, both embedded engine builds
and GUI packaging. WARP SM 6.6 replay was unavailable. Actual Radeon/gameplay
performance, cutscene-crash repair and the requested 60-rendered/120-displayed
result remain unverified; component measurements are documented separately.
Round 4 adds concrete streaming, alias-memory, shader-analysis and pipeline-cache
work reductions. The full CNF producer-announced GPU heap feed remains unported;
see the [mechanism report](engineering/IMPLEMENTATION-ROUND-4.md) for the exact scope.

---

<p align="center">
  <img src="launcher/src/assets/logo.png" width="140" alt="Leila">
</p>

<h1 align="center">Leila V2</h1>

<h2 align="center">Now runs on AMD and NVIDIA cards</h2>

<p align="center">
  <b>Your game on PC with one click.</b><br>
  By tshado.
</p>

<p align="center">
  <a href="https://github.com/machi47/Leila-personal-fork/releases/download/performance-6e87875f4695/leila.exe"><img src="https://img.shields.io/badge/Download-fork_leila.exe-111111?style=for-the-badge&logo=windows&logoColor=white" alt="Download fork leila.exe"></a>
  <a href="https://discord.gg/5TTPDJ26z"><img src="https://img.shields.io/badge/Discord-Join%20the%20Leila%20server-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Join the Leila Discord"></a>
</p>

<p align="center">
  <b>Big thanks to <a href="https://github.com/mizzied">miz</a> for lots of the texture fixes.</b>
</p>

<p align="center">
  Leila V2 is the community's open work collected in one place, with our patches on top.
</p>

## How to use

1. Download the current [84-patch leila.exe](https://github.com/machi47/Leila-personal-fork/releases/download/performance-6e87875f4695/leila.exe). Its [release notes](https://github.com/machi47/Leila-personal-fork/releases/tag/performance-6e87875f4695) include the SHA-256 and build identity.
2. Close the old launcher and game, open the new EXE under the same Windows account, and keep your existing game folder and installation location.
3. Press Play.

Leila prepares shaders with progress shown on first use or when an update changes
the translator. This release changes shader analysis, so compatible preparation
may run automatically. No manual game unpack or rebuild is needed. During normal
play, reports appear about every 15 minutes and on exit; use **Show diagnostics**
to get the ZIP, capped at 448 MiB, and attach it to chat.

Leila does not include the game or any of its files. You need your own copy.

## Features

**Launcher**

- One portable exe, no installer.
- Starting settings picked for your PC, so the first start already looks and runs its best.
- Quick settings on the Play page: graphics, upscaling, frame generation and frame rate, one click each.
- NVIDIA DLSS on RTX cards, AMD FSR upscaling and FSR frame generation on every other card.
- DLSS frame generation on RTX 30 cards through [MFG Unlocker](https://github.com/dashdogy/MFG-Unlocker), set up for you (experimental).
- Shaders built before the first start, and again only when an update changes them.
- A check of what your PC needs (Visual C++ runtime, drivers, memory, page file, free space) with one-click fixes where possible.
- A frame rate estimate from your own past runs.

**In the game**

- Leila's own look for every in-game box, the frame rate line and the stats panel.
- **Mod menu** (F4): heal and armour, wanted level, time of day, weather and more. It can be switched off in Settings.
- **F1**: save export and import, key bindings, the frame rate line and the stats panel.
- Story saves also written as readable JSON.
- Ray-traced lighting for fast PCs (off by default).
- Fixes for AMD cards: no driver crash when the pipeline cache loads, no device resets from copy work.
- Leila's name and icon on the game window and the taskbar.

## Requirements

- Windows 10 or 11, 64-bit
- A CPU with AVX2
- A Direct3D 12 graphics card with a recent driver (NVIDIA, AMD or Intel)
- 16 GB of RAM at least (32 GB recommended), and a page file of 24 GB or more on 16 GB
- An SSD with room for the shader cache

## Building

Only needed if you build Leila yourself. Players just download `leila.exe`.

You need Windows, Git, [Rust](https://rustup.rs), [Node.js](https://nodejs.org) 20.19 or newer, and the Visual Studio Build Tools with "Desktop development with C++".

```powershell
git clone --branch performance/7900xt-4k https://github.com/machi47/Leila-personal-fork
cd Leila-personal-fork
powershell -ExecutionPolicy Bypass -File .\scripts\build-auto-capture.ps1
```

The script applies the patches to the engine, builds it, fetches AMD's FidelityFX DLLs, checked against fixed SHA-256 hashes, builds the launcher with the engine inside it and prints the exe's path and SHA-256.

## What's in this repo

| Folder | What it is |
|---|---|
| `launcher` | The Leila launcher, all Leila's own code (about 4,400 lines) |
| `engine/base-d` | Base D: the D engine that Leila builds on, with multiple patches on top |
| `engine/patches` | Leila's changes to the engine, one file per change |
| `scripts` | `build.ps1`, which applies the patches and builds everything into one exe |

## What Leila adds to the engine

Multiple patches on top of Base D, in `engine/patches`, for AMD support, better stability and smoother textures.

## Credits

Leila is made by tshado, with help from **miz** ([mizzied](https://github.com/mizzied)) on lots of the texture fixes.

- Built on the V engine and the D engine, with our patches on top.
- DLSS frame generation on RTX 30: [MFG Unlocker](https://github.com/dashdogy/MFG-Unlocker) by dashdogy, brought into Leila by nexpid.
- Downloaded or bundled, each under its own licence: NVIDIA DLSS (Streamline), AMD FidelityFX, Microsoft's Direct3D 12 Agility SDK and MFG Unlocker.
- Third-party code in the engine keeps its licences: see `engine/THIRD-PARTY-NOTICES.txt`.

## Check your download

Each release's notes give the SHA-256 of its `leila.exe`. In PowerShell, in the folder you downloaded it to:

```powershell
Get-FileHash .\leila.exe -Algorithm SHA256
```

If the hash is not the one in the release notes, do not run the file. Leila is only released here.

## Community and bugs

- Discord: **https://discord.gg/5TTPDJ26z**
- Bugs: open an [issue](https://github.com/tshadofr/Leila/issues) with what happened, your PC (CPU, GPU, RAM, Windows version), your Leila version and the newest log (Settings, Engine, Open logs).

## License

GNU General Public License v3.0. See `LICENSE`.

## Disclaimer

Leila does not provide the game or any of its files, and is not affiliated with or endorsed by the game's publisher.
