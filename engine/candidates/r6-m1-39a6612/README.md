# r6-m1-39a6612 (canonical R6 development candidate)

Patch series on top of 070c33b (branch r6-m1, D:/Dev/leila-r6m), 23 patches. Engine tree 6d51a29e6130eea2eba23d992533f16fc91144a1; built as leila-out/r6-m1d.
Same as r6-m1-dfe3468 plus 39a6612: section card memory (M1, patches 823f2f1/8a1ff56) is OFF by default
(LEILA_SECTION_CARD=1 opts in) after the independent review on dev/r6-session-repair found missing alias ownership,
stale-byte sibling mirroring (reproduced), generation-less section keys and admission bypass.

Measured NOFG 4K 240 s: r90/r92 r6-m1d 26.80 / 26.70 FPS (p95 45.1 / 45.1) vs r91/r93 r6-m1c (M1 on) 27.28 / 27.51 (p95 48.4 / 47.4);
earlier control r6-m1b 21.24 / 21.47. In-world PNG pair (v87 defaults / v88 PORT_CBV=0 MOVREL_LANES=0) visually correct.
