# R6 boundary causality — independent execution-contract lane

Run with Node 18+ (Node is already needed by the launcher build). No package installation, proprietary assets, elevated privileges or network access are required. All output remains local.

```powershell
node scripts/r6-causal/run.mjs selftest
node scripts/r6-causal/run.mjs graph scripts/r6-causal/fixtures/parallel.json --scale gpu_work=0.5
node scripts/r6-causal/run.mjs boundaries scripts/r6-causal/fixtures/boundaries.json
node scripts/r6-causal/run.mjs timeline D:\Dev\leila-bench\your-timeline.json --out D:\Dev\leila-bench\causal-summary.json
```

For a real capture use the existing diagnostics build and `LEILA_TIMELINE` through its actual `--set` transport (see integration dossier). Supply `--lost N` only from the exact matching timeline summary/recorder. Do not silently supply zero when unknown. This tool understands the actual existing Chrome trace schema in `timeline/report.rs`. It deliberately does not infer edges from wake flow IDs, raw pointer equality, numeric fence equality across queues, or overlapping spans. Existing timestamp spans are bracket intervals, not GPU utilization. It reports matched, ambiguous, missing, orphan and clock-inconsistent observations.

The explicit graph accepts schema 1, nodes with stable string id, lane, kind, observed start_us/end_us (nonnegative microseconds from common origin), and deps with id, reason, evidence, optional lag_us. Declare only genuinely serial lanes in serial_lanes. Sinks are ordered output events. A graph with inconsistent chronology, cycles, missing nodes or overlaps in a declared serial lane is rejected. Baseline replay must reproduce every observed event. Relative and frozen-gap replays retain uncertainty in different ways; idealized drops unexplained gaps and is NOT a hardware bound. Single and paired zero-service cuts reveal interacting constraints, not predictions. Do not infer graph edges from time proximity. See the synthetic fixture (translation, GPU work, readback converging on present) to understand the contract.

The boundaries mode uses complete, explicitly certified accesses and lifecycle constraints to propose adjacent grouping. The certificate is a contract supplied by a runtime producer, not inferred by this oracle. It defaults to retaining every unknown semantic boundary. It is intentionally narrower than a production D3D12 hazard tracker. Real integration must derive all accesses including indirect accesses, descriptor updates, hidden resource use and alias generations; absence of evidence is not proof of independence. Use this as independent test oracle for production planner, not permission to enable a new path.

Native A/B qualification and a source-bound implementation sequence are in `engineering/r6-causal-closure/`. The code has no dependency on active R6 branches or game files; do not merge or overwrite current development work automatically.
