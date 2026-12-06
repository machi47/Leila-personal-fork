# Phase 2: shader lowering, software RT, and automatic GPU evidence

This change is based on resolved engine commit `373953a700754f7cf0f0be375c05e8dfcb711e97`.
It targets the supplied Ryzen 7 7800X3D / RX 7900 XT setup while retaining the
Series X workload, software traversal, and the selected output resolution.
No title assets, executable, lighting model, ray count, or render settings are
changed. GPU performance on the user's machine remains unmeasured.

## Implemented work and ticket states

| Area | Implementation | Current state |
| --- | --- | --- |
| SHADER-01 | Restore all ten production translation-mode scopes during unwinding; add an exact u32 BVH address lowering; automatically report sampled hot pipeline hashes | Implemented, CPU semantics and Windows source compilation checked |
| SHADER-02 | Inspect native-half capability and all conversion/rounding entrypoints; define concrete eligibility barriers below | Native-half emission is not enabled |
| SHADER-03 | Preserve the existing wave-width eligibility and fallback decisions | No new wave32 promotion |
| RT-01 | Simplify software node addressing without changing intersection arithmetic, traversal coverage, or builder selection | Address change implemented; complete hardware traversal remains unfinished |
| GPU evidence | Replace one-second query-age guessing with actual producer-fence ownership; bound automatic pipeline sampling | Implemented; real Windows GPU timing/driver validation still required |

### Panic-safe translation modes

`emit/lower.rs::with_mode` uses a scope guard to restore the previous thread-local
value, including nested scopes and unwinding. The eight lowerer modes are half
meets, pair meetings, local-any, folded, exact LDS, local waves, pixel masks, and
first-half pairs. `emit/mod.rs::with_wide_fallback` and
`emit/lds.rs::with_last_resort` now use the same guard. Previously a caught
translation panic could leave a mode enabled for a later shader translated on
the same worker. Tests exercise both nested and outer failures. This prevents
cross-shader state contamination; it does not make arbitrary panicking shaders
translate successfully.

### Exact u32 software-BVH addresses

`emit/intersect.rs::bvh_address` formerly joined the descriptor and node pointer
into i64 values, shifted them, added them, and split the result. The new
`bvh_address32` computes the same modulo-2^64 address with two u32 limbs and an
explicit carry. It preserves the descriptor's low eight high-address bits,
clears the pointer's three tag bits, handles carry into the high word, and
preserves wrapping of the 64-bit result. Box and triangle tests are unchanged.
`LEILA_BVH_U32_ADDRESS=0` restores the old implementation.

The emitted IR, before and after the existing optimizer, agrees with an
independent u128/division reference on 482,944 boundary and seeded-random cases
covering both pointer widths. A second test decodes actual console BVH32/BVH64
instruction words, translates full kernels, checks the fallback, and checks that
the new address site no longer requires the Int64Ops feature. On Windows that
test additionally requires DXIL validation.

| Synthetic complete kernel | Old / new IR instructions | Old / new DXIL bytes |
| --- | ---: | ---: |
| BVH32 node test | 719 / 715 | 7,628 / 7,600 |
| BVH64 node test | 724 / 719 | 7,652 / 7,620 |

These are compiler measurements, not Radeon ISA or title frame times. A driver
may already recognize parts of the old expansion. The integrated shader-cache
key must include `LEILA_BVH_U32_ADDRESS`, just as it must include the existing
native-bitfield and packed-integer switches; build-time switch discovery alone
does not update the older manual GPU `KEYED` list. The integration work adds
those keys. Warm variants separately when comparing them.

### Query retirement uses completed work

The old `cardmeter::collect` read mapped query results one second after the CPU
recorded them, treated unchanged timestamp bytes as missing results, and reused
slots on that schedule. Recording time is not GPU completion. This was especially
unsafe for the supplied slideshow/long-queue workload. Microsoft's
[readback documentation](https://learn.microsoft.com/en-us/windows/win32/direct3d12/readback-data-using-heaps)
requires completion synchronization: `Map` does not wait for the GPU.

The new `cardmeter/retirement.rs` owns slots by command-list recording. Host
submission and signal wrappers hold the same meter lock across the actual
`ExecuteCommandLists` / successful queue `Signal` and their bookkeeping, so later
work cannot be attributed to an earlier fence. Existing fences are reused;
there is no added GPU signal, GPU wait, or CPU fence wait. `collect` reads only
completed, resolved samples. A failed signal retains pending ownership. The
[device-removed return value](https://learn.microsoft.com/en-us/windows/win32/api/d3d12/nf-d3d12-id3d12fence-getcompletedvalue)
is discarded instead of being treated as successful completion.

A live closed command list retains its slots because it can execute again.
Reset/drop detaches its old recording, but in-flight generations retain their
slots until completed. Repeated executions before collection produce one latest
sample and an explicit coalesced-sample count. Repetition updates a bounded
per-recording queue state instead of creating an ever-growing batch list. If the
same recording has multiple queue producers, its result is marked unreadable
because the shared query locations can have overlapping writers. All tracked
producer fences still have to complete before ordinary retirement.

The coarse timestamp counters remain asynchronous. Their read-up-to-present
marker is conservative; they are different from the overlay's queue-nonempty
GPU BUSY estimate. A completed list duration includes work inside that list,
and overlapping nested spans are not exclusive costs. The older microsecond
conversion still caps an individual span at ten seconds; the frame recorder
retains longer host stalls independently. Per-queue clock calibration is listed
below as follow-on work.

### Automatic sampled hot pipelines

Normal diagnostic launches (`LEILA_DIAGNOSTICS=1`) now use a mixed selection
sequence with approximately one candidate per 256 pipeline bindings and a shared
hard limit of 32 selected spans per host-present index. Multiple recording
threads share that limit. A stalled present cannot fill an unlimited number of
pipeline queries. At least 128 free slots are reserved for coarse list/sync/check
measurement. The ordinary 32,768-pair heap is used; automatic capture does not
enable the 262,144-pair full profile or pipeline-statistics/pixel-query mode.

The program-name map is bounded at 8,192 entries with 128-character names. Sample
pipeline names are limited to 320 characters. Each reporting interval keeps at
most 1,024 named pipeline buckets plus one overflow bucket. About every two
seconds of active `collect` callbacks, the existing log stream records observed
sample count, sampled microseconds, skipped/capped/unread/coalesced counts, and
the top 16 pipeline hashes and program names. The launcher's existing rotating
log capture and result bundle carry these reports automatically. No new upload,
credentials, game-binary dump, or bundle filename is needed.

The reports deliberately do not multiply samples into an estimated whole-frame
cost. Binding selection, duration, list completion, repeated execution, and the
per-present cap introduce bias. Hashes identify candidates for controlled follow-up;
small or missing samples do not prove that a pass is cheap. `LEILA_CARD_METER_SAMPLED=0`
opts out of automatic pipeline spans. Existing explicit full pipeline/pixel modes
remain separate. The native overhead of sampling has not yet been measured on
RDNA3 and must be held equal in compared builds.

## Native half: the precise remaining work

The host already probes `D3D12_OPTIONS4.Native16BitShaderOpsSupported` in
`pipeline/refused.rs::read_caps` and logs it. The missing piece is not merely
recognizing that RDNA3 supports FP16. `emit/bitcode.rs::TypeDef` currently has
Float and Double but no Half type, and the shader type/feature emission does not
represent native half operations. `Lower::packed16` converts each selected half
to f32, executes the operation, then uses the legacy f32-to-half conversion;
it does not route through `round_half`. `round_half` separately handles explicit
nearest/toward-zero modes, and `round16::block_entries` detects unknown joins.

Microsoft's [native 16-bit type specification](https://github.com/microsoft/DirectXShaderCompiler/wiki/16-Bit-Scalar-Types)
places true half types in SM 6.2 and requires FP16 denormal preservation. The
[denormal-mode contract](https://github.com/microsoft/DirectXShaderCompiler/wiki/Denorm-Mode)
does not permit the FP32 FTZ mode to silently change that FP16 requirement.
Eligible chains must therefore have a proven rounding state, preserved required
intermediate rounding, defined NaN/signed-zero behavior, correct selection and
modifiers, and host support. Unknown state joins, contractions with different
rounding, or observable packed bits keep the original path. No current change
promotes arbitrary f32 ray/intersection arithmetic to half precision.

## New source-grounded follow-on opportunities

These are implementation tickets derived from this audit, not measured wins.
They are more specific than the existing broad native-half/hardware-RT tickets.

1. **Shorten the live range of decoded box bounds.** `bvh_boxes` constructs all
   24 float coordinates and 24 merge phis before testing four children. Emit
   child-sized groups or split the intersection computation into the wide/half
   branches so only six coordinates are live at a time. Dependency: preserve
   page-mapping guards and exactly the existing arithmetic order. Test half/wide
   nodes, all child masks, NaNs, signed zero, equal-distance sorting and boundary
   pages; compare VGPR/spill counts before accepting a scheduling change.
2. **Hoist ray invariants across repeated node tests.** `bvh_triangle` rebuilds
   dominant-axis selection, sign-dependent permutation and shear factors;
   `bvh_boxes` reclamps inverse directions. Key reusable values by SSA ray
   identity and a dominating block, not the register number. Dependency:
   instance transforms and mutated rays invalidate the key. Test loops that
   replace the ray, divergent branches and nested instances; require unchanged
   hit fields and a lower driver instruction count on a sampled hot shader.
3. **Reuse proven node-page mappings across the second half of a wide node.**
   `bvh_second_words` contains the within-page and crossing-page paths;
   `bvh_memory` / `Lower::memory_near` create or reuse handles. Carry the mapping
   proof with node-address SSA values rather than repeat equivalent lookups.
   Dependency: exact low/high address and page generation, including 64-bit
   carry. Test nodes at offsets 0xff80/0xffc0, unmapped second pages, address
   wrap and changes to the title mapping; count mapping loads and live handles.
4. **Keep eligible packed-half values in a typed internal representation.**
   Track the two selected lanes through `packed_src`, `packed16`, and consumers
   instead of packing to u32 and reconstructing f32 after each operation.
   Dependency: Half bitcode/casts/metadata plus the contract above. Begin with
   selection/negation and explicitly proven arithmetic chains. Exhaust all
   65,536 unary encodings; use stratified binary/FMA cases and unknown-mode joins,
   then hardware readback and temporal image comparisons. NaN payloads prevent
   treating every half-to-float-to-half round trip as an identity.
5. **Bound and join compiler census data to sampled hot hashes.**
   `bitcode/census.rs::note` and `pipeline::Shader::translated` already expose the
   two sides. Keep a fixed number of operation-count summaries keyed by complete
   shader identity and report them only for observed hot hashes. Dependency:
   distinguish fresh translations from cache hits and stage/masked variants;
   the current census TLS queue must also be bounded. Test warm-cache runs,
   high shader cardinality and truncated logs. Do not enable raw shader dumps
   or make diagnostic settings split translation-cache variants needlessly.
6. **Make timestamp reporting queue-aware and stall-faithful.** `Meter.frequency`
   currently comes from the main host queue, while query ownership now knows
   each actual producer. Associate its queue clock/frequency with each recording,
   avoid cross-queue unions without calibration, and remove the legacy ten-second
   per-span clamp using saturating arithmetic and explicit invalid-clock counts.
   Test differing fake frequencies, zero/reversed/very-long timestamps, and
   independent producer queues; native acceptance needs real queue timestamps.
7. **Capture bounded traversal refusal shapes before extending the recognizer.**
   `rayquery::analyze_bvh32_structure`, `analyze_bvh64_structure`,
   `finalize_candidate` and `classify_live_outs` reject specific control/dataflow
   shapes. Aggregate a bounded set of refusal reason + shader identity + live-out
   categories, then prioritize those observed hot by the sampler. Dependency:
   matching run/cache identity and no game-code dump. Tests must preserve refusals
   for side-effecting callbacks, unknown attributes, and unmatched loop exits.
8. **Maintain valid software structures during partial native coverage.**
   `hwrt::requested` disables the console builder, while `intersect::bvh_miss`
   supplies misses for unlifted operations in hardware mode. A useful hybrid
   requires separate current software/native structure generations and build,
   refit, alias and geometry-lifetime dependencies. Start with per-dispatch
   coverage and structure-generation checks; test mixed lifted/unlifted shaders,
   dynamic refits, alpha callbacks and alias reuse. Re-enabling a miss shortcut
   or hiding unlifted work is not a faithful performance improvement.

## Reproducible checks

From this resolved engine tree:

```sh
cargo test --locked -p leila-shader --lib --jobs 2 -- --skip oracle64::legacy_mul_forms_are_exact
cargo test --locked -p leila-shader --lib address_tests -- --nocapture
rustc --edition=2024 --test tests/fixtures/cardmeter-retirement.rs -o cardmeter-retirement-tests
./cardmeter-retirement-tests
cargo check --locked -p leila --features bench-remote --target x86_64-pc-windows-msvc
```

Results captured in `docs/validation/phase2-shader-*.txt`:

- Shader library: **356 passed, 6 ignored, 1 filtered**, no failures. The filtered
  unchanged `oracle64::legacy_mul_forms_are_exact` performs complete u32-domain
  sweeps; this is not an unqualified full-suite pass.
- Exact production query tracker and sampler: **10 passed**, including two-queue
  completion, reset generations, failed signals, device loss, 10,000 repeated
  submissions without unbounded retirement growth, and shared sampling caps.
- Full engine Windows target check: passed with only the existing unused
  `Bench::start` warning. This is a cross-compilation/typecheck, not native GPU
  execution or a game benchmark.

The portable fixture directly includes production modules, without copying their
implementation. On Windows, run `address_tests` with the actual DXIL validator
available, then the existing `emit::intersect_tests` GPU kernels on both hardware
and WARP. Require hardware results on the RX 7900 XT for driver acceptance; WARP
alone cannot establish that. A controlled title run must still establish frame
pacing, real/rendered FPS, image parity and crash behavior.
