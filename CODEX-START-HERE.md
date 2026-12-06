# Codex: start implementation here

## Assignment

Work in the user's `machi47/Leila-personal-fork`, branch `performance/7900xt-4k`,
and carry the performance project forward.
The target is Ryzen 7 7800X3D / RX 7900 XT 20 GB / 64 GB RAM on Windows 11, using
the Series X game profile, 3840x2160 output and FSR Quality. The goal is 60 rendered
FPS with 2x FG producing a separately verified 120 displayed FPS experience.
Preserve the user's image-quality target. Start source work now; measurements
prioritize and validate it rather than replacing implementation with advice.

Read `WINDOWS-PERFORMANCE-HANDOFF.md`, `performance-provenance.json` and current
`VALIDATION.md` before changing code. Then read the texture, shader, FSR and fence
reports in root `engineering/` (also retained in resolved engine `docs/`). Root
`ASYNC-FG-DESIGN.md` remains the
deeper async-FG design; its older retirement findings must be reconciled with
the implemented fixes. Do not reimplement an existing optimization.

## First working session

1. Inspect repository status and user changes. Establish the fork branch and
   exact source/patch identities; preserve unrelated work. Build from the ordered,
   hash-checked `performance-provenance.json`, not just `engine/base-d`. The original
   upstream commit is `82424d15e4933df258169c953ff1a9598ddd549a`; the restored engine
   through patches 0021/0022 is `89e5b4b037f255ac3e7ea5215cec8ef66eef7627`. The final
   manifest contains the additional patches and is authoritative. The integrated
   stack is 26 patches: 20 baseline plus six candidate patches, through
   `0026-bounded-automatic-diagnostics.patch`.
2. Build the full automatic-capture launcher with `scripts/build-auto-capture.ps1`
   on Windows. Normal Play records and packages one bounded report; the user should
   not need a separate hotkey or collector for ordinary runs. Read
   `engineering/AUTOMATIC-DIAGNOSTICS.md`. For matched engine-only A/B work,
   run `scripts/build-performance.ps1 -Variant Both` on Windows. Retain separate
   baseline/candidate executables, resolved source trees, logs and manifests. Check
   that the candidate includes the new texture/shader/FSR/fence patches. The script
   builds CLI engines; launcher changes additionally use the launcher build path.
3. Run focused tests from the handoff. Require Windows DXIL validation and actual
   Radeon completion for native shader parity tests. Distinguish cargo type-check,
   release link, game startup and GPU execution. Do not report an unrun stage as
   passed. Fix concrete compiler/semantic failures before broad optional testing.
4. Reproduce the cutscene transition using the automatic-capture launcher and
   exact source save. Retrieve its single report with Show diagnostics. The
   separate collector remains available for specialized investigations. Verify
   abnormal exit, preload completion and provider lifetime fixes.
   Classify detected movie-plane transitions separately from rendered cutscenes.
5. Use the capture kit to record matched uncapped FG-off/FG-on runs at the same
   profile, explicitly `-RayTracing Software`; then capped target pacing. The
   Software default enables the software builder and disables hardware promotion.
   Old kit runs with all three RT switches zero were RT Off and need relabeling;
   an Off diagnostic changes the workload. Warm independent caches. Keep all frame
   intervals, including stalls, dropped work and failures. Record the actual output,
   internal dimensions and provider. Do not alter source saves or canonical assets.
6. In parallel, proceed with the next bounded implementation tasks below. Missing
   target captures do not block exact dataflow, error handling or contract work.
   Keep unmeasured larger paths opt-in and document the missing acceptance evidence.

The dirty-mip path is off by default. Use the capture GUI checkbox or script
`-TextureDirtyMips` switch to enable it explicitly; the kit isolates inherited
environment variables and records its selection. Compare off/on on the same
patched executable before combining it with other experiments.

## Work already implemented

Preserve immutable XOR plans; known-bit integer simplification; native high-word
multiply; native IBFE/UBFE with correct scalar/vector widths; packed-i16 wrapping
arithmetic simplification; optional dirty-mip CPU detile; FSR movie/history/reset/
retirement fixes; checked GPU fence waits; launcher preload/process/exit fixes;
the automatic bounded frame/process/log recorder and single-ZIP launcher workflow;
and the isolated capture/collector tools for specialized A/B work.

Portable results are 99 formats tests passed with seven existing ignored; 350
shader tests passed with six ignored and one untouched exhaustive float oracle
filtered; seven FSR lifecycle tests; six fence protocol tests; nine launcher helper
tests; 162 capture-kit checks. The full Windows engine target type-check passed
with normal native dependencies; evidence is under
`evidence/2026-12-06/windows-check/`. This does not establish a release link or
native execution. The Windows-specific shader tests and complete Tauri launcher also passed type-checking.
No target GPU FPS result or confirmed cutscene-crash cure was established by
these CPU tests.

Dirty-mip refresh still copies the whole source and uploads the same GPU
subresources. Its final example tail workload measured 2.139248→0.580288 ms for
copy plus detile on Linux EPYC, not on the user's PC; the all-dirty case was about
4.4% slower in that shared-host run. These final measurements supersede the
earlier sample. Native integer changes reduce synthetic
IR; the Radeon driver may already optimize some old forms. Keep these limits in
all summaries and avoid converting them into guessed game FPS.

## Screenshot-derived priorities

Read `engineering/SCREENSHOT-PRIORITIES.md`. The supplied Software-RT screenshots
point toward flight/dependency/readback work, expensive traversal/shader expansion,
and memory duplication/copies. The older RT-disabled audit ranking does not
establish the right order for this workload. GPU BUSY is a queue-empty estimate;
RT in the lower allocation band means render targets. Default capture includes
existing delayed list timestamp totals but does not measure each RT pass or
physical generated-frame delivery. Preserve these distinctions when selecting
and reporting the next optimization.

## Parallel implementation tracks

| Track | First concrete tasks | Ownership boundary |
|---|---|---|
| Texture/data movement | TEX-01/02: project 4 KiB journal parts, then merge selected conservative source spans and poison-test untouched scratch; TEX-03: carry immutable refresh results to GPU uploads. | `leila-formats`, `leila-gpu/texture.rs`, watch/prelude dataflow. Coordinate shared mapping changes explicitly. |
| Stability/presentation | P0-01/02 and FG-01: native error injection, remaining FSR lock ordering, input-frame/content ownership, crash attribution. | `host.rs`, fence helper, Streamline/FSR, presentation workers. |
| Shader execution | SHADER-01/02: target validation/hot-hash capture, then typed guarded native-half infrastructure and differential kernels. | `leila-shader`; coordinate metadata and cache identity. |
| Compilation/runtime | PSO-01/02: quantify residual duplicate misses and extend complete-key single-flight sharing only where existing prefetch/library locking does not cover it; audit observed hot HLE exports. | Pipeline/cache/compile-memory and HLE import boundaries. |

Do not have parallel agents edit the same host or pipeline integration point
without an explicit handoff. Share source findings and tests, then integrate
one change at a time into the combined candidate. The handoff contains the exact
functions, contracts, counters, acceptances and fallbacks for all task IDs.

Subsequent tasks are GPU-version forwarding/readback avoidance, local alias/mapping
generations, GPU partial detile, FSR-specific fixtures and async ownership,
complete faithful native RT, proven wave32 eligibility, native hot DLL/shim paths,
and build-keyed shader/game/asset replacements. Choose the next expensive captured
path while continuing prerequisites that are already demonstrably useful.

## Contracts that must survive optimization

- No wait removal without a replacement ordering/visibility dependency. Device
  removal and failed registration/wakes are errors, not successful completion.
- No FSR callback owner or aliased input-content reuse before its actual consumer
  finishes. COM retention preserves allocation lifetime, not immutable contents.
- No partial texture refresh without valid initialization, generation and coverage;
  first use, remap and unknown layouts retain full fallback.
- No incomplete PSO marked ready, silent dropped draw counted as faster rendering,
  or failed preload stamped complete. Existing dedup/caches are retained.
- No blanket fast math, FP16, wave32 or hardware-RT miss substitution labeled an
  equivalent optimization. Native-half and traversal changes require their exact
  semantic contracts and target GPU tests.
- Host presents, simulation updates, interpolation dispatches and displayed frames
  remain separate measurements. The FG multiplier is intent, not measured output.
- Any title patch or asset overlay is exact-build keyed, reversible and rejected
  on mismatch. RAGE prior art is a hypothesis source, not a verified layout map.

## Deliverable for this session

Produce working code, focused semantic/concurrency/error tests, an integrated
candidate with reproducible source/binary/provider identities, updated task
statuses and measured evidence where the target machine is available. Keep a
baseline fallback and isolate individual experiments. Finish the work already
authorized instead of ending with another general plan or a request to optimize
later. If a required input is inaccessible, state the precise missing item and
complete all useful work that does not depend on it.

The detailed backlog is `WINDOWS-PERFORMANCE-HANDOFF.md`; keep it current as tasks
move from implemented to validated to measured. A validated 60-real/120-displayed
result is the goal, not a promised consequence of generating more code.
