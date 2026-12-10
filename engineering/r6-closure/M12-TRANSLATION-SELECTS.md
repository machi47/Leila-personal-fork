# M12: where translated shaders spend their extra vector instructions (2026-12-09)

Inputs: eight hot console compute shaders (audit2 set; bytecode local), translated offline exactly as the runtime
does on an RDNA host (`emit_one`, r6m 2bf4da3, `LEILA_SHADER_CENSUS=1`), DXIL disassembled with dxc `-dumpbin`;
driver ISA from the earlier audit (gfx1100). Classifier: scratchpad `tools/selects.py` (by condition and operands).

Console → PC vector instructions: 0a5ecfee 3,880 → 7,803; 5cf00dc3 4,334 → 8,450; 922e1d0e 9,962 → 15,049.

Selects in the eight DXIL programs (103,691 values):

| class | selects | what it is |
|---|---:|---|
| DX9 multiply test | 4,018 | `select(min(|a|,|b|)==0, 0, a*b)`; operands mostly other DX9 products (1,260/5,056), FMAs (845), selects (484), uniform loads (301), rsq/rcp (414): safe-normalize `v*rsq(dot(v,v))`; required by the semantics |
| buffer bounds check | 2,868 | per access `GetDimensions` on a shared raw view + `icmp uge` + select (`-16` sentinel): console `num_records` emulated because views are not sized per descriptor |
| boolean mux (i1) | 2,663 | BDD nodes of lane conditions; mostly scalar unit |
| mask-as-data (i32 lane bit) | 2,135 | lane masks kept as data: lane bit extract + `icmp ne` + select (~4 VALU per use vs 1) |
| float compare selects | 1,468 + 1,359 | mostly 1:1 with console `v_cndmask`; incl. cube-face emulation (42 sites in 0a5ecfee: shadow atlas in a 2D array, no native cube sample possible) |
| guard selects (exec as data) | 28-439 per shader | small: the exec model is not the cost |

Ruled out on evidence: native packed FP16 (10 `v_pk_*` in all 27 hot shaders), relative indexing (no `v_movrel*`),
guard selects, direct cube sampling (the cube math indexes a 2D array).

Offline loop available without game sessions: `emit_one` → dxc `-dumpbin` → RGA (`D:\Dev\tools\rdts\...\rga.exe`,
gfx1100) → VALU count per shader.

## Correction and sizing (same evening)

- The "mask-as-data" class is mostly not lane masks: e.g. `(x & 0x3c000000) >> 26` decoded from a console buffer
  descriptor read from memory, selecting a buffer offset. Together with the bounds checks it is the buffer-descriptor
  emulation: per access a per-lane compare + select (the floor for address-indexed shared raw views), descriptor
  decode mostly wave-uniform (scalar unit).
- Async compute sized (n105, `LEILA_CARD_TIMES=1`, native): title's lists sent to its compute queues 2.35 ms of card
  time a frame (12 lists), its direct queue 37.6 ms (104 lists); card busy 40.6 ms of a 45.9 ms frame.
  `LEILA_ASYNC_QUEUE=plan` (n104): 9.0 compute-queue submissions a frame, 1.9 without a wait; 11.1 cross-queue
  waits (6.0 for texture states moved on the direct queue first, 2.6 for memory values written by the other
  queue's flights, 2.5 for our copies in card memory). Overlap ceiling 2.35 ms.

## Direction after rechecking the record (2026-12-09 late, corrected)

- CONSOLIDATION §10 (plan73): at native the card is the wall and ALU bloat is a lever. `LEILA_CEILING=legacy` cut card
  time 2.9 ms (-7.3 %) for ~13 % fewer instructions (sensitivity ~0.55); all translation bloat (x1.85 time-weighted)
  bounds at ~9-10 ms of native card time: the largest class of our own cost. The DX9 multiply itself is closed (no
  exact DXIL form); the other select classes above are exact targets.
- Barriers at native (§10, plan74/76): dropping ~900 global UAV waits a frame did not reduce card time. Per-dispatch
  read/write sets for barrier removal are therefore not pursued; the single-group kernel overlap (~1.4 ms) is the only
  remaining consumer and waits behind the translator work.
- First exact target: booleans kept in VGPRs and compared again (v_cndmask 0,-1 + v_cmp_ne 0: 8-11 % of VALU in
  922e1d0e/5cf00dc3), then descriptor-field decodes and bounds checks, judged by RGA gfx1100 instruction counts on the
  hot set before any game run.
- Sampler: anisotropy is mapped faithfully; lowering it is a quality cut, rejected.

## Bench-env recount and the boolean select (2026-12-09, r6m 3762f78)

- The first M12 census (emit1) was translated without the bench switches (`scripts/emit_env.sh`); with
  `LEILA_VIEW_START_REMAINDER=0` the descriptor-field decodes and bounds checks are not in the game's code. Recount with
  the bench env, five hot programs, RGA gfx1100, ops normalized (encoding suffixes, dual issue split):
  console 22,021 -> PC 37,385 VALU. DX9 multiply ~6,800 of the +15,364 (closed); unfused console `v_mac_f32`/`v_mad_f32`
  -> `v_mul`+`v_add` ~+1,070 (RDNA3 has no unfused single op; exactness); booleans as 0/-1 in VGPRs + compares again
  ~2,400; cube emulation ~400 (lowering already shares compares); SGPR spills to VGPR lanes ~550.
- VGPRs, console max index vs PC: 5cf00dc3 87 -> 192, 0a5ecfee 74 -> 161, 922e1d0e 100 -> 138, 940c2635 64 -> 80,
  39f0e9ae 49 -> 256 (+2.5 KB scratch; the console program itself is 333 KB of scalar loops). Lower occupancy than the
  console on the texture-bound passes; scalar loads are not the cause (s_load/s_buffer_load counts match).
- `LEILA_I1_SELECT_LOGIC=1` (select i1 c,a,b -> (c&a)|(~c&b); AMD promotes i1 selects to 32-bit): VALU 922e1d0e
  15,050 -> 13,826 (VGPR 138 -> 120), 5cf00dc3 8,807 -> 8,232, 0a5ecfee 7,300 -> 7,272, 8bbcbda6 3,589 -> 3,711 (SGPR
  spills), 940c2635 = ; SALU grows (922e1d0e 4,929 -> 7,982). f111 replay (1440p, ABAB x3, 5 loops): busy 24.53 vs
  24.53 ms, picture identical (f632418c), 435 of 996 shaders changed; the hot GI/shadow programs are ~0 ms in f111
  (5cf00dc3 0.047 ms there vs 1.91 ms native in game, n006), so the in-game native ABBA decides (plan104/105).
