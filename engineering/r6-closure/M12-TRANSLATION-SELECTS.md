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
