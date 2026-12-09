# Context pack: dependency analysis and pass-level levers (for an external reviewer, 2026-12-09)

Purpose: everything a reviewer needs to (1) specify a deterministic per-dispatch read/write-set analysis for our
GTA VI runtime and the barrier/overlap rules built on it, and (2) reason about pass-level GPU levers. No game shader
code or capture data is included (kept local by policy); resource names below are our runtime's own labels.

Source: runtime r6m `ec9bfa0` (candidate `engine/candidates/r6-m19-ec9bfa0`, apply on 070c33b). Hardware: RX 7900 XT
(gfx1100, 84 CUs, 20 GB), Windows 11, D3D12. The title is an Xbox Series (RDNA2) binary; our runtime translates its
shaders (console ISA → DXIL) and its D3D12.X command lists to PC D3D12.

## 1. Objective and correctness bar

- Target: native 3840x2160 internal, max quality, rendered FPS (no upscaling or frame generation counted).
- Now: 22.0-22.2 FPS (frame 45.0-45.5 ms); the card executes the title's lists for ~39.4 ms a frame; queue idle
  ~2.3-2.6 ms. 60 FPS needs 16.7 ms.
- Correctness: the f111 replay picture (1440p) must stay bit-identical (blake3 `f632418c`); in game, no device removal
  over 240 s and no visible change.

## 2. Frame facts (measured)

- Per frame (f111): 583 title command lists in 80 submissions (in game: 38.4 submissions, 23.4 joined); ~3,100
  Dispatch, ~3,000 DispatchMesh, ~1,600 draws; 3,555 ResourceBarrier calls.
- UAV barriers: 2,908 in 1,372 calls; 1,259 are global (`Uav { res: null }`). The usual pattern is
  dispatch → global UAV barrier → dispatch.
- Upper bound: replaying f111 with every UAV barrier left out takes 26.4 → 24.7 ms a loop (-1.7 ms, 1440p) with the
  picture unchanged. The safe subset is unknown; that is the question.
- One single-group kernel (compute `8bb272e763f76148`, two `Dispatch [1,1,1]` of 1,024 threads in list 6 of
  submission 4) costs 1.4 ms with 83 of 84 CUs idle (replay skip A/B 24.51/24.71 vs 23.19/23.26 ms). It walks a block
  allocator's free list (pointer chase). Its consumers bind the same buffers in lists 11, 27 and 39.
- Native GPU time by subsystem (metered shares, n006): G-buffer geometry 11.5 ms, GI screen probes/final gather 8.4,
  tiled material lighting 4.5, shadows 4.3, decals/blend 3.2, post 1.7, culling 1.3, other 5.6, water/volumetrics/
  temporal/particles/hair/UI 3.6. Growth 1440p→native: geometry ×1.21, GI ×1.82, lighting ×2.02, shadows ×1.33.
- Translation audit (compute programs with 80 % of metered time, RGA on the live driver): vector memory ×1.03,
  vector ALU ×2.09 vs the console code; the hot passes are memory/texture bound (removing ALU overhead was neutral).

## 3. How a translated shader reaches resources (the key fact for read/write sets)

Console shaders load 32-byte resource descriptors (T#/V#; 16-byte samplers) with scalar loads from tables in memory
whose base pointer comes from user data (our root constants). Our runtime lays those tables out so that a table byte
address divided by 32 is a D3D12 descriptor-heap index; the shader then uses `ResourceDescriptorHeap[index]`.

`crates/leila-shader/src/emit/lower.rs:8100` (`heap_index`):

```rust
// load = the console's s_load_dwordxN of a descriptor; first = which descriptor of a multi-descriptor load
let base = li.read(Reg::S(code))?;           // table pointer, traced to a root constant (user data)
let mut addr = self.i32_of(base)?;
addr = addr + (offset + 4 * first);          // constant byte offset of the descriptor in the table
if soffset is a register { addr = addr + soffset }   // dynamic part, when present
index = addr >> (if sampler { 4 } else { 5 });
```

`crates/leila-shader/src/emit/shader.rs:593` (`heap_handle_at`) clamps the index to the view heap and emits
`CreateHandleFromHeap`. Callers: `lower.rs` 7685, 7745-7746, 7809, 7992, 8008; the instruction that uses the handle
decides the access (buffer/image load = read, store = write, atomic = read+write, sample = read).

So for every shader the translator knows statically, per descriptor use: the root parameter and user-data dword
holding the table pointer, the constant byte offset (descriptor index k within the table), whether a dynamic offset is
added, and the access kind. That metadata does not exist yet; it is the proposed foundation.

Complication: some bound views cover huge ranges, e.g. `graphics heap twin 0xf10000+0xae00000` (one 174 MB buffer
over the title's graphics heap) appears as UAV, SRV and CBV in the same table with different `first`/`count`. Sets
must therefore be (resource, byte range) from the view's first/count/stride/format, not just resource ids.

## 4. Worked example (f111, list 6 of submission 4)

Command order (index: command): 1,3,5,7 global UAV barriers between copies; 12 `Dispatch [8,1,1]` (ce684a92);
13 global UAV barrier; 16 `Dispatch [1,1,1]` (8bb272e7); 17 global UAV barrier; 18-21 transitions; 31 our argument
clamp dispatch; 32 transition; 37 global UAV barrier; 40 `Dispatch [1,1,1]` (8bb272e7 again); 41 global UAV barrier;
42-43 transitions.

Bindings of 6:16 (root constants `[0,0,0,0,0,0x37457c0,0,0]`: constant 5 = table at heap index 0x37457c0>>5 =
1,811,134); non-null descriptors of that table:

| k | kind | resource (our label) | view |
|---:|---|---|---|
| 0 | UAV R32 raw | title buffer 0xdc923da00+0x15e400 (#39551) | 358,656 elems |
| 1 | UAV R32 raw | title buffer 0xdc923ca00+0x1000 (#39549) | 1,024 |
| 2 | CBV | list scratch +0x0 | 256 B |
| 3 | UAV f12 | title buffer 0x101b570000+0x1800000 (#39854) | 3,145,728 |
| 4,5 | UAV f12 | title buffer 0xb27c5d000+0x1d90 (#54860) | 946 |
| 6 | UAV f57 | #39854 | 12,582,912 |
| 7 | UAV f12 | title buffer 0xd6f43a300+0x6b30 (#40727) | 3,430 |
| 8 | UAV f57 | title buffer 0x101b470000+0x100000 (#39914) | 524,288 |
| 9 | UAV f57 | #54860 | 3,784 |
| 10,16 | CBV | graphics heap twin (#1658) +0x10dfb00 / +0xd7fd00 | 256 / 512 B |
| 11 | SRV R32 raw | graphics heap twin | first 28,806,176 count 46 |
| 12 | UAV R32 raw | graphics heap twin | first 11,261,280 count 8 |
| 14 | UAV f42 | graphics heap twin | first 11,261,312 count 328 |
| 17-29 | (a second table copy: #39551, #39549, #39710, #39717, #39854, #39728, #40727, #39914, heap twin) | | |

A bindings-only rule makes this dispatch "write" ~10 resources including the 174 MB heap twin, so it would conflict
with almost everything; the shader itself probably touches k = 0, 1 and a few others. Per-shader metadata decides.

## 5. Where decisions plug in

- Replay (offline, deterministic, timed): `crates/leila-gpu/src/replay/play.rs` — per-list build loop (~2800-2900;
  `Cmd::Barriers` → `barriers(l, &all)`, `Cmd::GlobalSync`), binding state (`Cmd::Table`, `Cmd::Constants`,
  `Cmd::RootView`), and the binding resolver in `replay/play/look.rs:66` (`flow`: constants → heap slots → resources).
  Options already there: `--one-list`, `--one-submit`, `--fold-tiny`, `--skip-shader H`, `--listing A..B`,
  `--flow A..B`.
- In game: the title's barrier call is recorded on our list workers (`crates/leila-gpu/src/list/thin.rs`, opcode
  `BARRIER`/`BARRIER_GROUPS`, translated by `list.rs` barrier handler ~981 → `barstat::rb`, emitted at once). The
  workers see a list's whole call stream before its Close (since ec9bfa0 the closing word waits for the submission),
  so a barrier can be held until the next dispatch's sets are known. Submissions: `queue/behind.rs` (line, joins).
- Shader metadata would be produced in `crates/leila-shader/src/emit/lower.rs` at the `heap_index` call sites and
  carried with the translated pipeline (`crates/leila-gpu/src/pipeline*`).

## 6. Validation commands (local)

- Replay timing and picture: `leila.exe replay rec/f111/capture-1 --shaders replay/rtE --awake --no-restore --loops 6`
  (prints loop times and "pictures of the loops" hash; baseline f632418c, ~26.1 ms a loop).
- Native A/B: `series.ps1 -Plan planN.txt -ExitAfterWorldS 200`, plan lines `name|exe|env|cache`, ABBA, env
  `NOFG;LEILA_DLSS_MODE=dlaa;LEILA_NATIVE_1440P=1;LEILA_NATIVE_SIZE=3840x2160;LEILA_RT_HEAP_MB=8000;LEILA_SCENE_POOL_MB=1600`.
- Known quality limitation of every bench: ray tracing is off (`LEILA_RT_HARDWARE=0`, `LEILA_BVH_BUILDER=0`).

## 7. Questions for the reviewer

1. Metadata format: per shader, per descriptor use — (user-data dword, k or dynamic, access kind, and for raw/typed
   buffer views a byte range expression if derivable). How to bound dynamic indices (bindless textures) safely?
2. The barrier rule: given per-dispatch (resource, range, read/write) sets, when may a global UAV barrier or a
   resource UAV barrier be dropped or narrowed? Include WAR, atomics, indirect arguments, copies, render targets,
   aliasing barriers, transitions, and cross-list/cross-submission boundaries.
3. Overlap: how to let the single-group kernel (k = 0,1 free-list walk) run beside lists 7-10 — reorder within the
   list, a second compute queue with a fence before list 11, or split barriers?
4. Pass level: with each pass's reads/writes and buffer sizes (we can emit this map from the capture), which same-result
   restructurings (fusing passes that write and re-read the same 4K intermediates, keeping intermediates on chip,
   merging GI/lighting passes) are worth trying first, and what experiment bounds each?
