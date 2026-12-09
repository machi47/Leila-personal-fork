# Broken faces were the dropped heap defragmenter; texture placement is still open (2026-12-09)

Source: D:/Dev/leila-r6m e49352a (patch: engine/candidates/r6-defrag-e49352a).

## Faces and hair (fixed)

Symptom (user, opening cutscenes, Play bundle r6-m10): part of the player's face stretching out while the rest of
the face and every other character were fine; Cal's facial and arm hair missing.

Cause: `CS_DefragHeap_ComputeRelocations` (title shader 02384a60fda6f2d0, 128 threads, 64-lane console waves) was
left out by the inherited play default `LEILA_LEAVE_OUT=02384a60fda6f2d0,731a39171b568298` (menu row "FACE
RELOCATION AND HEAT HAZE"). Its dispatch was the single "dispatch without a host pipeline dropped" in each of the three
sessions. The program walks the title's GPU heap of variable-size blocks (24-bit sizes), gathers free blocks into an
LDS list with mbcnt, and computes the relocations the title then uses; dropped, moved character data is read stale.

Evidence: n078 (r6-m20-early-prod, native bench save load, `LEILA_LEAVE_OUT=731a39171b568298`): 1,033 dispatches in
50 s, no device removal, faces correct on screen (user) with all other defaults unchanged, including the four r6
changes first suspected (LEILA_MOVREL_LANES, LEILA_PORT_CBV, LEILA_ALIAS_SHARE, LEILA_RELAY_COPY): not the cause.
The translation declares WaveSize=64 and compiles as a wave64 program (RGA gfx1100: 24 VGPRs, 17 KB LDS), so its
readfirstlane / ballot / prefix / lane-63 reads are exact on RDNA3.

Fix: play default and ultra preset leave out only the heat haze; the menu row owns only that hash; the pipeline
builder never leaves the defragmenter out (stale settings files cannot reintroduce it; saving drops it).

## Texture placement (open, not closed)

Native bench n077: once the world loads the card holds 16.6-17.0 of 18.5 GB; new textures made over the park target
go to system-memory heaps (`D3D12_MEMORY_POOL_L0`) and stay there in park mode 1: 13k textures (2.1 GB) in the first
600 world frames, 50-53k (7.2-7.7 GB) later; 1440p runs p122-p133 park 22-33k (3.6-5.1 GB). Card contents at world:
textures 4.1-4.5 GB, title-buffer mirrors ~4.5 GB (window-mapped 2.4-2.9, window 0.4-0.8, buffer-copy 1.2,
before-twin 0.2; 47 % of unsized window bytes between any asked span), render/UAV/depth targets ~4 GB, 2.5 GB not
in our ledger. System-memory GPU allocations of ours: 12.7 GB.

The Dec 8 dose test (parked 4-6 GB vs 8.6-9.4 GB: card 39.18 vs 39.19 ms) and park mode 2 (recency moves) were
neutral, but no run had zero textures parked and none placed textures by which passes sample them. Next: count per
frame and per pipeline the parked textures bound (bytes), then free card memory (window slack, alias mirrors, the
8 GB render-target heap patch against 2.1-2.6 GB of targets) for a zero-parked comparison.

## Process failures recorded

Before the cause was found, four unrelated r6 changes were switched off in the Play shortcut on keyword matching and a
known-issue note from a different scene; the dose test and the DX9-multiply closure were re-walked before reading
CONSOLIDATION-2026-12-08 §9 and §11. Rule: check the record first; label hypothesis / candidate / verified.
