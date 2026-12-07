# Native binary16 contract — lane 07 / contract v1

## Decision for lane 03

Implement a **default-off, fail-closed candidate** for modifier-free `v_pk_add_f16` and `v_pk_mul_f16`, not a general FP32-to-FP16 demotion. No site is approved on the target driver yet. This is a conditional design and runnable arithmetic evidence, not an integration-ready runtime patch.

The actual inspected emitter is `engine/base-d/crates/leila-shader/src/emit/lower.rs::packed16`: decode two halves independently via `packed_src` (selector for each source and each destination half; special inline half constants handled by `f16_operand`), convert to f32, apply negation and optional clamp, perform arithmetic, call legacyF32ToF16, mask and pack. FMA/FMAC use FMad; FMAC reads the old destination. The guard and untouched destinations must survive. `round_half` has separate explicit nearest and toward-zero helpers, but packed16 does not use it. Compare the exact frozen reconstruction before applying code: this inspection used base-d and selected patch hunks, not a verified prepared engine tree.

Two independent acceptance intents:
- **Existing-output parity:** prove equality on the reachable bit domain, including old legacy conversion and special values. Do not assume op130 uses the same rounding as half arithmetic. A known exact half result is one possible sufficient finite-domain restriction if all other mode/exception conditions hold. The oracle demonstrates disagreements under modeled RTZ.
- **Guest ISA correctness:** use single-rounding RNE only when the full guest mode and host numerical behavior are proven. If old behavior differs, this is a separate semantic correction requiring explicit authorization and a different identity; do not label it a transparent optimization.

## Mode transfer and modifiers

RDNA2 MODE bits 3:2: 0 RNE, 1 toward +infinity, 2 toward -infinity, 3 toward zero. Bits 7:6: 0 flush input/output, 1 preserve input only, 2 preserve output only, 3 preserve both. FP16_OVFL bit23 can saturate finite overflow to max finite; actual infinity remains distinct. DX10_CLAMP bit8 and IEEE bit9 affect special-value rules. Model exception observability/traps; do not assume none.

Inspect `emit/lower/round16.rs::after/block_entries` and `Lower::mode16`: existing round facts alone do not prove denorms, overflow, IEEE or exception facts. Default and Unknown must not silently mean RNE. Joins accept equal facts only, including loops; partial/dynamic/unsupported MODE writes invalidate affected facts. Prove entry state from actual guest metadata or reaching writes. An explicit rounding write does not establish denorm or overflow. For first implementation reject every modifier except proven selectors; clamp, output modifier, negation, abs and inline special constants stay old path. Do not alter inactive EXEC lanes. Avoid `fast`, reassociation and contraction.

Counterexamples (hex half encodings):
- 3c01 + 1000 -> RNE 3c02; RTZ 3c01.
- 7bff * 4000 -> RNE 7c00; overflow saturation or RTZ 7bff.
- 0400 * 3800 -> 0200 vs output FTZ 0000; 0001 + 0001 -> 0002 vs input FTZ 0000.
- 8000 * 3c00 -> 8000; preserve signed zero.
- Fused 3c01 * 3bff + bc00 -> 0ffe; unfused half multiply then half add -> 0000.
- Fused 3c01 * 3e00 + 8001 -> 3e01; rounded f32 intermediate then half -> 3e02.
- Arithmetic NaN class tested, but payload/sign/quieting/exception bits not established; raw reinterpretation must preserve all 65,536 encodings. Keep FMA/FMAC and min/max rejected until their own exact proofs exist.

## DXIL and capabilities

Add typed half to TypeDef/Const/serializer/census/optimizer and exercise every type match; raw i16 bitcasts must preserve bits and width (not numeric conversion). Native half arithmetic uses actual half type, not min16float or FP32 with fewer conversion calls. Inspect `emit/bitcode.rs`, `emit/shader.rs::Types/Shader::finish`, optimizer and census. Verify emitted DXIL types, casts, metadata and legality after optimization. DXIL shader flag low-precision bit 5 and native-low-precision bit 23 must match actual module requirements; SFI0 native 16-bit requires flag 0x00040000 is distinct. Check against real DXC/validator on chosen shader model. Don't just set a flag. Query actual D3D12 device shader model and OPTIONS4 Native16BitShaderOpsSupported, not Radeon model name; unknown or failed query is false.

## Cache and integration obligations (lane 09)

Bind capability and semantic version to an immutable per-translation effective configuration. Inspect `emit/mod.rs::translation_fingerprint`, `leila-gpu/src/shader_cache.rs::build/variant_key/shader_variant_as/precompile` and `pipeline/make.rs::Pending::new_with`, plus all linked/masked/helper/precompile routes and PSO persistence. Same config used by key and emitted bytes. Include intent, effective enable, contract version, mode policy, selected device capability and adapter/driver where device-specific qualification matters. Old-path fallback must be keyed as legacy or explicitly identified; no cache pollution from failed native compile. Driver change invalidates adapter-specific qualification. No code outside this lane's ownership modified here.

## Run and promotion

`node oracle/half.mjs` and `node oracle/eligibility.mjs` from this delivery directory; see evidence JSON. `python kernels/compile.py --help` for compiler harness; only if DXC installed. Compare actual native shader output with independent fixtures, raw half bits, guard canaries and actual guest translator tests; record real GPU measurements independently. See acceptance-matrix.json. CPU reference tests are not device tests. The exact baseline reconstruction and native compiler/device verification remain open; keep runtime feature default-off.
