# Windows build time and local build support, December 7, 2026

## Measured completed run

The successful Windows candidate for source
`8db292171a3a7f9a08add9d04d715d30c88faee5` is
[run 47876832452](https://github.com/machi47/Leila-personal-fork/actions/runs/47876832452).
It began at 17:16:59 UTC and completed at 18:04:18 UTC: **47 minutes 19 seconds**.
The published diagnostic-correction GUI executable is 152,664,576 bytes.

| Stage | Observed duration |
|---|---:|
| Runner setup, source preparation and cache restore | 1m54s |
| Native validation after setup | 12m21s |
| Full release build and packaging | 30m25s |
| Upload, cache preservation and publication | 2m39s |

Within the release-build stage, Cargo reported 10m13s for the normal game
runtime, 15m13s for the separate diagnostics helper, and 4m15s for the GUI.
Frontend Vite compilation took 3.69 seconds. Dead-code warnings were not build
failures; the workflow and publication subsequently succeeded.

Both npm and Rust caches restored successfully. The Rust target cache came from
source `6e87875f4695522371f07fb1288ed39900d00cf8`; it was not an entirely uncached
run. Cache restoration does not guarantee reuse when build inputs change.
The workflow uses a standard `windows-2022` runner and explicitly limits Cargo
to two jobs. GitHub documents four vCPUs and 16 GB RAM for this public-repository
runner class. Both engine release variants use fat LTO and one codegen unit.
The normal game and diagnostics helper have different feature sets and are
both needed by this single-file launcher.

## Bounded corrections

- Reuse the clean, provenance-verified prepared engine tree between CI native
  validation and release compilation, and between repeated local builds.
  Verify the vendored base recipe, ordered patch hashes, exact tree, and clean
  source before reuse. Refuse to delete or overwrite a mismatched directory.
- Give the engine a stable build label derived from its verified tree.
- Materialize and verify every Git metadata path watched by the GPU crate's
  build script. Previously `packed-refs` was missing; Cargo documents that a
  nonexistent `rerun-if-changed` input can cause repeated rebuilds. Successful
  reuse does not refresh the watched paths' timestamps.
- Use thin LTO and 16 codegen units for the GUI only. Preserve the game runtime
  and diagnostics helper's existing fat-LTO/one-unit release optimization.
- Print named phase durations and generate Cargo timing reports. Retain native
  Windows/DXIL gates, startup-contract checks, both engine feature variants,
  helper capability checks and launcher tests.
- Add a local Windows builder with private portable tools/caches and eight
  Cargo jobs by default. See [the local-build guide](../docs/LOCAL-BUILD.md).

These changes avoid demonstrated invalidation and reduce unnecessary GUI
link work; they are not a measured end-to-end speedup. Changing source paths
and the GUI profile can invalidate existing compiled targets on the first run.
The next CI build can therefore still take substantial time. A subsequent
unchanged or small local rebuild is the useful cache-reuse measurement.

## Validation and boundaries

PowerShell 7.4.13 parsed the three preparation/build scripts. Three executable
prepared-source tests checked clean reuse with unchanged Git HEAD/watched
metadata timestamps, refusal of tracked and untracked edits, changed base
recipes, and unrelated directories. A real reconstruction applied all 84
patches and produced tree `b0823df7f44df05c771124b520a733542162b979`; immediate
verified reuse succeeded. Preparation alone measured 6.38 seconds fresh versus
0.16 seconds reused on the development Linux host. This is not a Windows build
time estimate. The runtime's release profile was independently inspected and
remains unchanged.

Native Windows compilation of the follow-up and actual Radeon/gameplay
validation remain separate required evidence. A faster build is not a repair
of the observed device-hung crashes. Ordinary Rust/LLVM/MSVC compilation in
this repository has no configured Radeon GPU compilation path. The local
builder uses CPU parallelism and persistent caches; game shader preparation
is a different operation.

## Primary references

- [GitHub runner specifications](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)
- [Cargo rebuild causes](https://doc.rust-lang.org/cargo/faq.html#why-is-cargo-rebuilding-my-code)
- [Cargo LTO and codegen-unit profiles](https://doc.rust-lang.org/cargo/reference/profiles.html)
