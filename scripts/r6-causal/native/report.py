#!/usr/bin/env python3
"""Analyze verified samples from submit_probe. Does not infer title FPS."""
import argparse
import csv
import json
import math
import statistics
import sys
from collections import defaultdict

def percentile(xs, p):
    x = sorted(xs)
    k = (len(x) - 1) * p
    i = int(k)
    return x[i] + (x[min(i + 1, len(x) - 1)] - x[i]) * (k - i)

def analyze(rows):
    groups = defaultdict(dict)
    identity = None
    rejected = 0
    for r in rows:
        if int(r["rep"]) < 0:
            continue
        if r["valid"] != "1" or r["verified"] != "1":
            rejected += 1
            continue
        if r["debug"] != "0":
            raise ValueError("Debug runs are correctness-only, not timing acceptance")
        key = tuple(int(r[k]) for k in ("dispatches", "words", "loops"))
        if identity is None:
            identity = key
        if key != identity:
            raise ValueError("Mixed workloads")
        feed, mode, rep = r["feed"], r["mode"], int(r["rep"])
        if feed not in ("live", "queued"):
            raise ValueError("Invalid feed")
        d = {k: float(r[k]) for k in ("enqueue_ms", "gpu_bracket_ms", "wall_ms")}
        if any(not math.isfinite(x) or x < 0 for x in d.values()):
            raise ValueError("Invalid duration")
        d.update(lists=int(r["lists"]), execute_calls=int(r["execute_calls"]))
        if not 1 <= d["execute_calls"] <= d["lists"] <= key[0]:
            raise ValueError("Invalid command-list counts")
        if rep in groups[feed, mode]:
            raise ValueError("Duplicate replicate")
        groups[feed, mode][rep] = d
    expected_modes = {"separate": (1,1), "batch4": (1,4), "batch16": (1,16),
                      "batch64": (1,64), "batchall": (1,512), "fused4": (4,512),
                      "fused16": (16,512), "fused64": (64,512), "fusedall": (512,512)}
    if identity is None or min(identity) <= 0:
        raise ValueError("No valid workload")
    expected_groups = {(feed, mode) for feed in ("live", "queued") for mode in expected_modes}
    if set(groups) != expected_groups:
        raise ValueError("Incomplete or unknown probe groups")
    for (feed, mode), samples in groups.items():
        per_list, batch = expected_modes[mode]
        count = (identity[0] + per_list - 1) // per_list
        calls = (count + batch - 1) // batch
        if any((s["lists"], s["execute_calls"]) != (count, calls) for s in samples.values()):
            raise ValueError("Command-list layout mismatch: " + mode)
    result = {"workload": identity, "rejected": rejected, "groups": [], "comparisons": []}
    for (feed, mode), samples in sorted(groups.items()):
        if len(samples) < 3:
            raise ValueError("Need at least three valid replicates per group")
        rows = list(samples.values())
        if len({(x["lists"], x["execute_calls"]) for x in rows}) != 1:
            raise ValueError("Mixed command-list layout within group")
        result["groups"].append({"feed": feed, "mode": mode, "n": len(rows),
            "lists": rows[0]["lists"], "execute_calls": rows[0]["execute_calls"],
            **{k: {"median": statistics.median(x[k] for x in rows),
                   "p95": percentile([x[k] for x in rows], .95)}
               for k in ("enqueue_ms", "gpu_bracket_ms", "wall_ms")}})
    for (feed, mode), samples in sorted(groups.items()):
        if mode == "separate":
            continue
        baseline = groups.get((feed, "separate"), {})
        paired = sorted(set(baseline) & set(samples))
        if len(paired) < 3:
            raise ValueError("Missing matched separate-mode replicates")
        result["comparisons"].append({"feed": feed, "mode": mode, "pairs": len(paired),
            **{k + "_paired_median_saving": statistics.median(baseline[i][k] - samples[i][k] for i in paired)
               for k in ("enqueue_ms", "gpu_bracket_ms", "wall_ms")}})
    if not result["comparisons"]:
        raise ValueError("No comparisons")
    result["interpretation"] = [
        "Queued brackets include fixed marker boundaries; gate-forced rows excluded.",
        "Live brackets include CPU feed gaps. Both are submission brackets, not pure shader-active time.",
        "One-list-per-dispatch separate versus batchall isolates API call granularity.",
        "Batchall versus fused modes tests list granularity too; both have identical checked output.",
        "Native synthetic probe results do not predict gameplay FPS or establish title-boundary legality."
    ]
    return result

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("csv")
    args = p.parse_args()
    try:
        with open(args.csv, newline="", encoding="utf-8-sig") as f:
            print(json.dumps(analyze(csv.DictReader(f)), indent=2, allow_nan=False))
    except (OSError, ValueError, KeyError, TypeError) as e:
        print("probe report: " + str(e), file=sys.stderr)
        return 1
    return 0

if __name__ == "__main__":
    sys.exit(main())
