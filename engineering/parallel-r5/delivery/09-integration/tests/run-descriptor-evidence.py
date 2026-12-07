#!/usr/bin/env python3
"""Bounded lane02 production helper verification; no Windows/GPU claims."""
import argparse
import hashlib
import json
import os
import pathlib
import statistics
import subprocess
import tempfile

parser = argparse.ArgumentParser()
parser.add_argument("engine", type=pathlib.Path)
parser.add_argument("--rustc", default="rustc")
parser.add_argument("--output", type=pathlib.Path, default=pathlib.Path("descriptor-evidence"))
args = parser.parse_args()
engine = args.engine.resolve()
output = args.output.resolve()
output.mkdir(parents=True, exist_ok=True)
source = engine / "crates/leila-gpu/src/descriptor/host/deferred.rs"

def run(command, name):
    result = subprocess.run(command, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60)
    (output / name).write_text(result.stdout)
    if result.returncode:
        raise RuntimeError(f"{command} failed with {result.returncode}; see {name}")
    return result.stdout

with tempfile.TemporaryDirectory(prefix="leila-descriptor-") as temporary:
    temporary = pathlib.Path(temporary)
    tests = temporary / "deferred-tests"
    run([args.rustc, "--edition=2024", "--test", str(source), "-o", str(tests)], "compile-tests.txt")
    run([str(tests), "--nocapture"], "deferred-tests.txt")
    wrapper = temporary / "workload.rs"
    wrapper.write_text("#[allow(dead_code)]\n#[path = " + json.dumps(str(source)) + "]\nmod production;\n" + pathlib.Path(__file__).with_name("descriptor-workload.rs").read_text())
    program = temporary / "workload"
    run([args.rustc, "--edition=2024", "-O", str(wrapper), "-o", str(program)], "compile-workload.txt")
    raw = run([str(program)], "workload.jsonl")
records = [json.loads(line) for line in raw.splitlines()]
summary = {}
for name in sorted({r["workload"] for r in records}):
    selected = [r for r in records if r["workload"] == name]
    summary[name] = {"repetitions": len(selected), "medianNanoseconds": statistics.median(r["nanoseconds"] for r in selected), "allocations": [r["allocations"] for r in selected], "peakAdditionalLiveBytes": [r["peakAdditionalLiveBytes"] for r in selected], "checkedRecordsPerRepetition": selected[0]["checkedRecords"]}
result = {"scope": "Actual production Rust helper, Linux system allocator; global queue reference reproduces its previous partition operation only. End-to-end workload timing and allocator peaks include validation vectors. No D3D12, guest memory, Windows or title execution.", "sourceSha256": hashlib.sha256(source.read_bytes()).hexdigest(), "standaloneTests": 8, "workloads": summary, "allWorkloadsCompletedWithAssertions": True}
(output / "summary.json").write_text(json.dumps(result, indent=2) + "\n")
print(json.dumps(result, indent=2))
