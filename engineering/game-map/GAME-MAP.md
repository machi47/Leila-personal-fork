# GTA VI (Xbox Series X build) — structural map for runtime engineering

Purpose: let anyone reason about the title's data, executable and GPU workload **without the 209 GB install**.
Everything here is derived metadata (sizes, counts, layouts, statistics) produced by the read-only tools in
[`scripts/gamemap/`](../../scripts/gamemap/). No asset bytes, shader code or keys are included. Archive tables of
contents are encrypted and were **not** decrypted; findings below come from plaintext headers, plaintext
payload structure, the title's executable headers, and what the title does at runtime under Leila.

Status labels: **[verified]** = checked exactly (e.g. sums match a header field byte-for-byte);
**[inferred]** = consistent statistical hypothesis, not yet confirmed against the title's parser code.

Target machine: Ryzen 7 7800X3D, RX 7900 XT (84 CUs, 20 GB, ~800 GB/s, 80 MB Infinity Cache), 64 GB DDR5.
Current rendered result: ~26.8 FPS NOFG (37 ms/frame) in representative gameplay; target 60 (16.67 ms).

## 1. Install layout (209 GB, 109 files)

| Item | Size | Notes |
|---|---:|---|
| `levels.rpf` | 70.9 GB | world geometry/maps; 2,078 entries **[inferred]** → ~34 MB average, i.e. nested containers |
| `data/ttdb/*.ttpf` (46 RDS5 packs + others) | 56.8 GB | texture database, see §3 |
| `audio.rpf` | 26.6 GB | entropy mostly 6–7.9: plain codec payload (XMA-family; Leila has an XMA decoder) |
| `pack/story000/*.rpf` | 19.6 GB | story DLC-style pack |
| `movies.rpf` | 8.2 GB | Bink 2 video (title imports `Bink2Scarlett.dll`, 23 functions) |
| `pack/core_bvh4/core_bvh4.rpf` | 7.7 GB | **prebuilt ray-tracing BVH4 data** (title imports `XboxBvhBuilder.dll`) |
| `navmeshes.rpf` | 6.3 GB | |
| `packs.rpf`, `anim.rpf` | 4.5, 4.1 GB | mostly high-entropy (compressed) |
| `shaders.rpf` | 0.38 GB | 3 entries; shader containers with plaintext entry names (§4) |
| `game_scarlett_master.exe` | 0.11 GB | §5 |
| `gameos.xvd` | 0.32 GB | console OS image; not used by Leila |

## 2. RPF9 archives (`9FPR` magic)

Header (first 64 bytes) is plaintext; the table of contents that follows is encrypted (4 KiB entropy ≈ 7.95 bits/byte).
Observed header words (u32 little-endian at byte offset):

| Offset | Observation | Hypothesis |
|---|---|---|
| 4, 8, 12 | `a`, `b`, `c`; `a-b ≈ 10·g` | table sizes **[inferred]**; `c` ≈ name bytes (36–57 bytes per entry) |
| 16 | u64, differs per archive | archive id/hash |
| 24, 28 | always `0x47a00`, `0x150` | format constants |
| 32 | u16 3..7 | directory depth **[inferred]** (data=7, audio/script=3) |
| 36 | `g`, 2..2078 | entry count **[inferred]** |
| 40 | only 4 distinct values across 22 archives | key selector |
| 44 | `0x090f01` / `0x090f02` (`02` on large archives) | offset width/flags **[inferred]** |

Sampled payload entropy (128 × 4 KiB per file): only TOCs are uniformly ~7.95. Most archives are 40–80 % mid-entropy
(6–7.9) blocks, i.e. structured binary (GPU blocks, codec frames) stored in the clear or lightly compressed.

## 3. RDS5 texture packs (`.ttpf`, 57 GB) **[verified layout]**

```
0x00  char[4]  "RDS5"
0x04  u32      entry_count (includes one all-zero padding entry)
0x08  u64      low 48 bits: total decoded bytes; top byte 0x16
0x10  u32      second count (49..1053; purpose unknown — texture/asset count?)
0x14  u32      0
0x18  u64[entry_count] block table, unsorted-safe (sort by disk offset):
        bits  0..23  disk offset / 256          (max*256 == file size, exact)
        bits 24..28  block kind (0,4,6,12,16,20,24,28 seen)
        bits 29..47  decoded offset / 2048, wraps every 1 GiB (add carry when it decreases)
        bits 48..63  per-block value (not monotone; checksum or sub-size) [unknown]
```
Decoded offsets reconstructed this way end **exactly** at the header's decoded total in every pack.

| Category | Files | Disk GB | Decoded GB | Blocks | Ratio |
|---|---:|---:|---:|---:|---:|
| terrain | 10 | 24.01 | 39.98 | 208,186 | 1.66 |
| maps | 8 | 13.27 | 36.02 | 388,719 | 2.71 |
| props | 5 | 5.69 | 16.12 | 143,041 | 2.83 |
| peds | 9 | 5.53 | 17.61 | 128,878 | 3.18 |
| interiors | 4 | 3.32 | 10.52 | 75,799 | 3.17 |
| weapons | 2 | 2.01 | 3.92 | 13,943 | 1.95 |
| vehicles | 3 | 1.79 | 12.31 | 34,758 | 6.87 |
| ui / vfx / lighting / graphics | 5 | 1.18 | 2.52 | 21,177 | — |
| **total** | **46** | **56.82** | **138.99** | **1,014,501** | **2.45** |

**Codecs [verified by block signatures, `gamemap_sig.py`]:** kind 0 blocks begin `78 da` = **zlib/deflate (max
compression)**; kinds 4/12/20/24/28 begin with BC4/BC5-style endpoint byte pairs (`30 30`, `31 31`, `1f de`…) = BCn
texel blocks, kind 4 compressed 1.38× (consistent with Xbox **BCPack**), kinds 20–28 ≈ stored. Leila decodes both on
CPU worker threads (`leila-hle/src/modules/dstorage.rs`: `zlib_rs` inflate, `leila_formats::bcpack::decode`; 4 workers).

Block kinds: kind 0 = 908,648 blocks, 45.5 → 123.3 GB (2.71×); kind 4 = 100,026 blocks, 10.1 → 13.9 GB (1.38×);
kind 28 = 5,120 blocks (1.12×, near-stored); others rare. Decoded block sizes are 2 KiB multiples, mostly 16–128 KiB.
Leila already contains an Xbox BCPack decoder (`crates/leila-formats/src/bcpack.rs`), the console texture codec.

**Engineering implication (open question for analysis):** every streamed texture block is decompressed (and possibly
BCPack-transcoded and re-tiled from console swizzle) at runtime. A one-time offline conversion of the 139 GB decoded
set into a PC-native representation (standard BCn, linear/standard-swizzle, GPU-decompressible GDeflate for
DirectStorage) would remove that work from the frame. Needs: per-frame streaming cost measurement (pending trace run).

## 4. Shaders (`shaders.rpf`)

3,817 unique entry points recovered from plaintext names: **CS 1,492, PS 1,442, VS 551, MS 319 (mesh shaders), GS 13**.
Largest families (first CamelCase word): Transform, Ped, Deferred, Shadow/Cascade, Alpha, Prefilter, Linear, Entity,
Blit, Generate, Trail, Mirror, Bake, Gather, Clear, Vfx, Voxelize, Tiled, Water, Puddle, Irradiance, Octa(hedral
imposters), Resolve, Temporal, Composite, Sparse, RTShadow, RTDistant, Raytracing, Trace, Turbulent, Gaussian.
Renderer is deferred + mesh-shader geometry + voxel/irradiance GI + ray-traced shadows/distant + temporal resolve.
Leila translates the console RDNA2 ISA in these containers to DXIL; translated code averages ~1.85× the console's
instruction count weighted by runtime (legacy-multiply emulation ~0.27 extra instr per console instr, relative-register
select chains, address math). See `engineering/R6-STATE.json` → `shader_translation_findings`.

## 5. Executable (`game_scarlett_master.exe`, x64)

Sections: `.text` 95.3 MB, `.rdata` 8.6 MB, `.data` 67.9 MB virtual (6.1 MB on disk), `.pdata` 3.4 MB.
68 imported DLLs, 587 functions. Notable: `d3d12_xs.dll` (3 — the console D3D12 entry points; everything else goes
through its interfaces), `xg_xs.dll` (2, texture layout), `XboxBvhBuilder.dll` (7), `xmem.dll` (12, memory),
`xapu.dll`, `AcpHal.dll` (audio hardware), `Bink2Scarlett.dll` (23), `amd_fidelityfx_loader_xbox.dll` (FSR upscaler),
`GameInput.dll`, `libHttpClient.GDK.dll` (38), `MSVCP140` (113). Full list: `scripts/gamemap/gamemap_pe.py`.
Engine C++ RTTI is stripped (209 type names, nearly all Xbox SDK/STL): engine types are hash-identified
(`pso.meta`, `common:/data/*.meta`, `data/tune/%s.meta`). Class-hierarchy recovery via RTTI is not available.

## 6. Runtime GPU workload (measured under Leila, RX 7900 XT)

Per frame (RGP capture r94 and Leila counters): 2,995 Dispatch, 2,260 DispatchMesh, 379 DrawInstanced,
363 DrawIndexedInstanced, 371 CopyTextureRegion, ~2,050 ResourceBarrier calls (~900 title barrier-group calls, nearly
all ending an unordered access), 647 graphics submissions. Internal render 2560×1440 → 4K output (console-equivalent).
GPU busy ~91 % of wall time (queue-gap tracker); the game is GPU-bound under Leila. Per-category ceilings and
measurements: `engineering/R6-STATE.json`.

## 6b. Functional map: runtime data flow (measured 2026-12-08, run t102, r6-m1d, 233 s incl. 34 s load)

Source: `LEILA_DSTORAGE_LOG` (every title DirectStorage request: file, offset, disk size, decoded size, codec
option, enqueue/submit/start/done times), analysed by `scripts/gamemap/gamemap_stream.py`. Run had the per-pipeline
GPU meter on (serialized GPU, 21.9 FPS), so streaming volume is a lower bound for normal play.

**Disk → CPU → memory:** 371,624 requests; 13.5 GB read from disk → 30.6 GB decoded. All decoding is on Leila's CPU
workers (zlib-rs inflate; BCPack decode); console does this in a hardware decompression block.

| Source | Requests | Disk MB | Decoded MB | Codec option (count) |
|---|---:|---:|---:|---|
| levels.rpf | 104,731 | 4,144 | 9,265 | 1=zlib (97,984), 0=stored |
| ttdb/terrain | 51,509 | 3,549 | 5,641 | 0x200001 (36,057), 0x200002 (14,847), 0x20000e |
| ttdb/props | 53,784 | 1,731 | 4,375 | 0x200001 dominant |
| ttdb/maps | 49,599 | 1,104 | 2,698 | 0x200001 dominant |
| core_bvh4.rpf (prebuilt RT BVH) | 21,517 | 109 | 1,348 | zlib, **12.4× expansion** |
| packs.rpf | 20,762 | 506 | 1,108 | zlib |
| ttdb/peds, vehicles, interiors | 40,211 | 1,000 | 2,417 | 0x200001 dominant |
| anim, navmeshes, audio, shaders, data, textures | ~19,000 | ~994 | ~1,946 | mixed |

(0x200000 = texture-pack destination flag [inferred]; low bits 1 = zlib, 2 = BCPack [inferred from §3 kinds].)

**Rate in gameplay:** decoded MB/s per 10 s bin after load: 225, 88, 121, 46, 73, 56, 17, 74, 192, 207, 427, 427,
131, 33, 56, 25, 38, 33, 49 → mean ≈ 130 MB/s, peaks 427 MB/s (driving/camera moves).
**Latency enqueue→done:** p50 6 ms, p90 109 ms, **p99 440 ms**, max 732 ms — a queueing backlog; console hardware
decompression completes such requests in well under a millisecond of decode time.

**GPU side (same run, card meter, serialized so inflated):** ~40 ms/frame of title list time in ~225 lists/frame of
~210 distinct binding kinds. Top list 2.96 ms; top 10 lists ≈ 15.8 ms; the remainder is a long tail across hundreds
of compute/mesh/pixel pipelines. **No single hotspot**: cost is a broad per-pipeline inflation, which favours
systematic compiler/memory-layout work over hand-tuning individual passes.

**Ceilings measured (same day, r6-ceiling diagnostic build, NOFG, 200 s windows):** control 27.31 FPS; legacy
multiply emulation removed entirely 27.38 (no gain → shaders are not ALU-bound on that instruction class);
all translated title barriers removed 25.99 (no gain → barrier/cache flushes are not the frame limiter today).

## 7. How to regenerate (owner machine)

```
python scripts/gamemap/gamemap_walk.py   <install> files.json       # sizes by extension/folder
python scripts/gamemap/gamemap_rpf.py    <install>                  # RPF9 header words
python scripts/gamemap/gamemap_entropy.py <install> 128             # sampled entropy map
python scripts/gamemap/gamemap_ttpf_all.py <install>/data/ttdb      # RDS5 tables
python scripts/gamemap/gamemap_names.py  <install>/shaders.rpf out.json
python scripts/gamemap/gamemap_pe.py     <install>/game_scarlett_master.exe imports.json
python scripts/gamemap/gamemap_rtti.py   <install>/game_scarlett_master.exe out.json
python scripts/gamemap/gamemap_sig.py    <install>/data/ttdb/<pack>.ttpf ...     # codec signatures per block kind
LEILA_DSTORAGE_LOG=stream.tsv leila.exe ...; python scripts/gamemap/gamemap_stream.py stream.tsv
```

## 8. Open questions worth outside analysis

1. RDS5 bits 48..63: checksum or per-block sub-size? Kind values beyond codec (0=zlib, 4=BCPack?, 20-28=stored BCn variants: which BC format each?).
2. Is runtime texture decode/transcode/retile on the frame's critical path, and how many MB/s does gameplay stream? GPU is ~91 % busy, so average FPS is GPU-limited; streaming is a candidate for p99 hitches (68 ms) and CPU load. A GPU-decompression (DirectStorage GDeflate) or offline re-encode would move 123 GB of zlib inflate off the CPU.
3. Can `core_bvh4` prebuilt BVHs be converted offline to the PC driver's acceleration-structure format instead of rebuilt?
4. Which shader families dominate GPU time (map §4 names to per-pipeline timings) and which translation patterns inflate them?
5. Barrier precision: replaying the title's enhanced-barrier access scopes instead of `ACCESS_COMMON` (in progress).
