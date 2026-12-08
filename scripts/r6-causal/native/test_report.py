"""Synthetic fixture tests for the native-probe timing report."""
import unittest
from copy import deepcopy
import report

MODES = {"separate": (1,1), "batch4": (1,4), "batch16": (1,16),
         "batch64": (1,64), "batchall": (1,512), "fused4": (4,512),
         "fused16": (16,512), "fused64": (64,512), "fusedall": (512,512)}

def rows():
    out = []
    for feed in ("live", "queued"):
        for mode, (per, batch) in MODES.items():
            n = (256 + per - 1) // per
            calls = (n + batch - 1) // batch
            for rep in (-1, 0, 1, 2, 3):
                out.append({k: str(v) for k, v in dict(
                    feed=feed, mode=mode, rep=rep, dispatches=256,
                    words=4096, loops=16, lists=n, execute_calls=calls,
                    enqueue_ms=calls*.01, gpu_bracket_ms=1+calls*.01,
                    wall_ms=2+calls*.02, valid=1, verified=1, debug=0).items()})
    return out

class ReportTests(unittest.TestCase):
    def test_matrix(self):
        result = report.analyze(rows())
        self.assertEqual(len(result["groups"]), 18)
        self.assertEqual(len(result["comparisons"]), 16)

    def test_paired(self):
        x = next(c for c in report.analyze(rows())["comparisons"]
                 if c["feed"]=="live" and c["mode"]=="batchall")
        self.assertAlmostEqual(x["enqueue_ms_paired_median_saving"], 2.55)

    def test_rejected(self):
        x = rows()
        x[1]["valid"] = "0"
        self.assertEqual(report.analyze(x)["rejected"], 1)

    def test_reject_invalid(self):
        cases = [
            ("mixed workload", lambda x: x[1].update(words="2048")),
            ("duplicate", lambda x: x.append(deepcopy(x[1]))),
            ("wrong layout", lambda x: x[1].update(execute_calls="1")),
            ("debug", lambda x: x[1].update(debug="1")),
            ("missing group", lambda x: x.__setitem__(slice(None),
                [r for r in x if not (r["mode"]=="batchall" and r["feed"]=="live")])),
            ("NaN", lambda x: x[1].update(gpu_bracket_ms="nan")),
            ("insufficient samples", lambda x: x.__setitem__(slice(None),
                [r for r in x if int(r["rep"])<2])),
        ]
        for name, mutate in cases:
            with self.subTest(name=name):
                x = rows()
                mutate(x)
                with self.assertRaises(ValueError):
                    report.analyze(x)

if __name__ == "__main__":
    unittest.main()
