# r6-m1-dfe3468

Patch series on top of 070c33b (branch r6-m1, D:/Dev/leila-r6m). Supersedes r6-m1-14cbff4 (adds its 17 patches plus 5).
Engine tree 525c1fc6f5ea6eb9d215c7585658b8f5eb190084; built as leila-out/r6-m1c.

New since r6-m1-14cbff4:
- b16db91 landing fetch on its own copy queue by default (LEILA_RELAY_COPY=0 off)
- ae32613 / a7f0e26 offline runtime-exact translation (emit_one) and console ISA dump (isa_dump) examples
- ce01714 title constants read through raw views by default (LEILA_PORT_CBV=0 off): scalar constant loads become
  s_buffer_load instead of heap-CBV tbuffer loads hoisted into VGPRs; v_movrel waterfalls run per lane (LEILA_MOVREL_LANES=0 off)
- dfe3468 shader cache key list length

Measured (NOFG, 4K, 240 s world, same route): r82/r84 r6-m1c 27.68 / 26.44 FPS (p95 46.3 / 50.1 ms)
vs r83/r85 r6-m1b 21.24 / 21.47 FPS (p95 63.6 / 62.6 ms). GPU list time 35.6 -> 30.4 ms/frame.
