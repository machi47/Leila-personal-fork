# Round four: shader analysis work elimination

Implementation: `382213d47b55cd3209cbcd91447dff0882f8a689`. Test-only helper cleanup: `bf58fa2980752a38b3fec94367b8d0e04618e6a1`.

## What changed

- **BDD support traversal:** replace growing linear membership scans with hashed visitation while preserving the existing DFS and first-use variable order. Constant and single-variable conditions bypass the hash sets. The explicit-stack ITE implementation, node caps and overflow behavior remain intact.
- **Path conditions:** revisit a block only after an incoming condition changes. Dirty state is local to one solve; mask/phi retries start fresh. Reuse loop-forgetting scratch storage, clearing it for every edge threshold.
- **Postdominators:** store bitsets in one flat allocation, reuse one intersection row, encode at most two successors directly and schedule predecessors only when a dependency row changes. Pending membership bounds the work stack to one entry per block. Indirect or malformed successors conservatively refuse analysis.
- **Divergence-region storage:** fold regions directly into the convergence union when individual regions are unnecessary. This removes the temporary blocks-by-branches matrix and reuses the traversal stack.
- **Repeated lowering queries:** initialize immutable convergence facts once per lowering attempt. Wave and workgroup policies have separate lazy caches, including conservative failure results; fallbacks with a different structured program cannot reuse stale facts.

The changes target CPU translation and preparation work. They do not replace game files, change shader arithmetic, remove draws or establish a particular gameplay frame rate. The pinned Larp AMD compiler (`0b5e87d5934daf5894eece85d96cf49dcaa04abd`) informed the comparison; no whole compiler/runtime module was imported.

## Correctness evidence

The final implementation passed **368 tests**, with **0 failures, 8 ignored and 1 explicit filter**. Seven active tests are new, along with two explicitly ignored component benchmarks. Six ignores already existed.

The one filter is `oracle64::legacy_mul_forms_are_exact`, a pre-existing exhaustive arithmetic test with repeated full 2³²-pattern sweeps. An initial unfiltered run was interrupted; that test is **not** represented as passed. This change does not modify its arithmetic.

New coverage includes 512 randomized BDD expressions checked for first-use ordering; a 32,768-variable deep BDD/ITE case; 152 graph/policy path solves checked against the old solver, including canonical node arenas; and 528 postdom graph/policy cases checked against independent nested-row storage. Cycles, back edges, duplicate successors, word boundaries, malformed edges, distinct wave/group policies, cache isolation and overflow propagation are covered.

The helper cleanup also passed the non-test Linux shader check without warnings. Windows DXIL and Radeon gameplay checks remain the release integration and user-validation boundaries; no byte-for-byte DXIL or measured game-FPS claim is made here.

## Synthetic component measurements

Both reference and candidate paths were compiled in the same workspace release-profile test binary, with fat LTO. Three sequential repetitions used one test thread. The full raw values, units, exact commands and test counts are in [round4-shader-analysis-validation.json](round4-shader-analysis-validation.json).

| Stress fixture | Reference median | Candidate median |
| --- | ---: | ---: |
| 8,192-node BDD chain, 20 support traversals | 315.548 ms | 5.644 ms |
| Reverse-ordered 512-block CFG, 10 postdom analyses | 72.623 ms | 0.283 ms |
| 10,000 already-initialized convergence queries | — | 11.784 µs |

The reverse-ordered graph intentionally stresses the old full-rescan schedule. These are component scaling measurements, not representative per-shader timings or gameplay results. One BDD candidate repetition took 30.714 ms; the receipt preserves that outlier rather than discarding it.

## Reproduction

```sh
env CARGO_HOME=/tmp/leila-cargo RUSTUP_HOME=/tmp/leila-rustup CARGO_TARGET_DIR=/tmp/leila-shader-target /tmp/leila-cargo/bin/cargo test -p leila-shader --lib --target x86_64-unknown-linux-gnu --no-default-features -- --skip oracle64::legacy_mul_forms_are_exact --quiet
env CARGO_HOME=/tmp/leila-cargo RUSTUP_HOME=/tmp/leila-rustup CARGO_TARGET_DIR=/tmp/leila-shader-release-target /tmp/leila-cargo/bin/cargo test -p leila-shader --lib --release --target x86_64-unknown-linux-gnu --no-default-features benchmark_ -- --ignored --nocapture --test-threads=1
```
