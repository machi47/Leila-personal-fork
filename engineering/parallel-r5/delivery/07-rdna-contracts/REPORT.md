# Lane 07 — RDNA semantic research and acceptance handoff

**State: PARTIAL; CPU reference artifacts executed successfully; prepared-engine reconstruction and native verification unavailable.** No changes to runtime paths, no release candidate, no claim of FPS improvement.

## Delivered
- `sources.json`: primary AMD/Microsoft evidence, pinned base-d source blob identities and selected patch inspection; explicit provenance limitations.
- `opcode-contracts.json` and `oracle/eligibility.mjs`: executable reject-by-default opcode/intent/mode/capability decision, including absence checks.
- `NATIVE16-CONTRACT.md`: immediately usable implementation contract for lane 03, and cache/capability obligations for lane 09.
- `oracle/half.mjs`: independent BigInt binary16 arithmetic plus numeric and conversion reference checks. Raw results in evidence. Deterministic bounded checks; no external dependency.
- `fixtures/cases.json`, `fixtures/fma-double-rounding.json`, and self-authored `kernels/packed.hlsl` with native/legacy, chains and raw reinterpretation; compiler runner `kernels/compile.py`. No title shader dumps.
- `hypotheses.json`: source-bound pass hypotheses separated from direct title evidence; `acceptance-matrix.json`: measured promotion gates.

## Executed CPU evidence
65,536 unary patterns (2,046 NaN-class cases), 253,952 midpoint/mode comparisons, 280,576 binary arithmetic comparisons, 70,144 f32-expanded RNE comparisons, 1,024 packed modifier/selector/clamp checks, 9 fixed counterexamples, 5 abstract CFG joins, 21,298 ternary FMA comparisons. Model RTZ vs RNE mismatches: 31,190; model rounded f32 vs exact fused half mismatches: 5. Eligibility: 32 explicit cases and 20 absent-fact cases. All assertions passed in the JS execution environment. These are separate counts, not a unique total; expected mismatches are observed discriminators, not failures. NaN arithmetic class only, not payload equivalence.

## Source findings
The pinned base-d emitter uses f32 expansion in packed16, with legacy conversions; its separate round_half helpers and round16 dataflow cannot justify native-half adoption across ambiguous MODE state. Inspect reconstructed tree before edits. Bitcode type/const handling and module flags must be updated as a typed transformation. Preserve original selector mapping, independent low/high results, old-destination and EXEC semantics. See contract for the two independent parity/correctness intents and specific reject cases.

## Wave and BVH guardrails
Do not conflate legal host wave32 with guest wave64 semantics. In emit/mod.rs, inspect translate_plain and safe_single_wave_widen; in emit/lower.rs, wave_base, console_lane, exchange_storage, src_lane_active, read_lane and dpp; in emit/wave.rs, sections/simulate/dpp_lane. Cross-boundary lane31/32, inactive lanes, partial final waves, ballot/quad/permutation and reduction order need observable parity; group synchronization and LDS scope must be preserved. No blanket width change. The current wave_base path uses LDS/group sync and local wave mapping. A narrower wave may alter both results and work distribution.

For BVH inspect emit/intersect.rs Lower::bvh, bvh_address, bvh_boxes, bvh_triangle. Current code reads guest nodes and ray registers, supports explicit pointer variants and sorting/barycentrics, rejects partial/unsupported cases. Reuse existing address32 and shared bounds patches rather than duplicating. DXR opaque acceleration structure cannot replace raw guest BVH; future proof must cover node encoding/addressing, topology and builder versions, ordering/ties, hit distance/barycentric results, child IDs, misses, masks, memory ownership and invalid inputs. No fake misses or generic hardware RT substitution.

## Limitations and next consumers
Local network could not resolve github.com; the expected engine tree is not directly available as a GitHub Git tree object. Connector source reads and inspected relevant patch hunks are not a substitute for 84 verified ordered patches. testedEngineTree is null. No native DXC/validator or Radeon dispatch here; shader compiler outputs, guest instruction fixtures against actual decoder, driver ISA, exact NaN payload arithmetic, performance and real game image/temporal acceptance are unverified. Lane03 can use the conditional contract to implement and test an isolated default-off path, but must reconstruct and verify source itself. Lane09 must not treat this partial receipt as a completed promotion gate.

## Performance
A reduced instruction count or improved theoretical occupancy does not prove FPS. Evaluate actual matched Radeon ISA, registers/spills, memory traffic, GPU timestamps, and real rendered/presented frame-time distributions; do not change quality or workload. Older-title rendering observations establish candidate consumers only.
