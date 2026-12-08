"""Adversarial evidence fixtures, not title/GPU performance measurements."""
from __future__ import annotations

import copy
import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).with_name("compare-runs.py")
SPEC = importlib.util.spec_from_file_location("compare_runs", SCRIPT)
assert SPEC and SPEC.loader
compare = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(compare)


def digest(value: str) -> str:
    return hashlib.sha256(value.encode()).hexdigest()


def fixture(label: str = "A", fps: float = 20.0) -> dict:
    # The exact key names come from Start-Leila-Performance.ps1 and
    # Analyze-LeilaRun.ps1. These synthetic summaries test admission rules only.
    count, seconds = 2400, 120.0
    profile = {
        "console": "series-x", "outputWidth": 3840, "outputHeight": 2160,
        "expectedQualityInputWidth": 2560, "expectedQualityInputHeight": 1440,
        "upscaler": "PC FidelityFX Quality", "titleFpsCap": 1000,
        "rayTracing": "software", "rayTracingSwitches": {"LEILA_BVH_BUILDER": "1"},
        "requestedFrameGenerationFactor": 1,
    }
    scene = {"notes": "fixed save, route A, daytime, repeated warm traversal", "seedDataSha256": digest("save"), "preparedDataSha256": digest("prepared"), "qualityVerified": False, "automatedInputReplay": False}
    manifest = {
        "schemaVersion": 1, "runLabel": label, "mode": "DiagnosticUncapped",
        "engine": {"sha256": digest(label)}, "gameExe": {"sha256": digest("game")},
        "requestedProfile": profile, "scene": scene,
        "capture": {"status": "completed", "analysisStatus": "written", "startUnixUs": 1000000000000, "endUnixUs": 1000120000000, "snapshot": {"sha256": digest("csv")}},
        "process": {"exitCode": 0, "loggingErrors": []},
        "system": {"cpu": [{"Name": "fixture cpu"}], "gpu": [{"Name": "fixture GPU", "DriverVersion": "fixture"}], "os": {"BuildNumber": "fixture"}, "memoryBytes": 64 * 1024 ** 3, "errors": []},
        "sdk": [{"path": r"D:\engine\amd\amd_fidelityfx_framegeneration_dx12.dll", "sha256": digest("sdk")}],
        "arguments": ["play", r"D:\game\game_scarlett_master.exe", "--res", "4k", "--fps", "1000", "--set", "LEILA_PC_FSR=1", "--set", "LEILA_BENCH_CSV=" + label + "/engine-frames.csv"],
        "environment": {"LEILA_HOME": label + "/home"},
        "cache": {"existedBeforeLaunch": True},
        "finalMenu": "# Isolated capture: command-line profile is authoritative.\n",
    }
    analysis = {
        "schemaVersion": 1, "engine": copy.deepcopy(manifest["engine"]),
        "requestedProfile": copy.deepcopy(profile), "scene": copy.deepcopy(scene),
        "capture": {"startUnixUs": 1000000000000, "endUnixUs": 1000120000000, "requestedSeconds": seconds, "recordedIntervalSeconds": seconds, "coverageFraction": 1.0},
        "samples": {"selected": count}, "assessment": {"integrityIssues": 0},
        "timing": {"averageHostFps": fps, "meanMs": 1000 / fps, "p50Ms": 1000 / fps, "p95Ms": 2000 / fps, "p99Ms": 2400 / fps},
        "counters": {key: {"value": 0, "observedRows": count, "missingRows": 0, "aggregation": "sum"} for key in compare.WORK_COUNTERS + compare.WARM_COUNTERS},
        "inputIdentity": {"sha256": digest("csv")},
    }
    return {"manifest": manifest, "analysis": analysis, "loadIssues": [], "identity": {}}


class ComparisonTests(unittest.TestCase):
    def setUp(self) -> None:
        self.a = fixture("A")
        self.b = fixture("B", 34.0)

    def result(self) -> dict:
        return compare.compare_runs(self.a, self.b)

    def rejected(self, expected: str) -> dict:
        result = self.result()
        self.assertFalse(result["comparisonAdmissible"])
        self.assertIn(expected, " ".join(issue["reason"] for issue in result["issues"]))
        self.assertEqual(result["metrics"]["averageHostFps"]["candidate"], self.b["analysis"]["timing"]["averageHostFps"])
        return result

    def test_matched_protocol_retains_values_but_never_proves_rendered_fps(self) -> None:
        result = self.result()
        self.assertTrue(result["comparisonAdmissible"], result["issues"])
        self.assertAlmostEqual(result["metrics"]["averageHostFps"]["changePercent"], 70)
        self.assertFalse(result["equivalentWorkVerified"])
        self.assertFalse(result["renderedPerformanceTargetVerified"])
        self.assertNotIn("generatedFps", result["metrics"])

    def test_r55_style_different_scene_rejects_apparent_34_fps_gain(self) -> None:
        self.b["manifest"]["scene"]["notes"] = "different camera and dog cutscene"
        self.b["analysis"]["scene"] = copy.deepcopy(self.b["manifest"]["scene"])
        self.rejected("scene.notes differs")

    def test_same_notes_with_a_different_save_or_settings_are_rejected(self) -> None:
        for key in ("seedDataSha256", "preparedDataSha256"):
            with self.subTest(key=key):
                self.b = fixture("B", 34)
                self.b["manifest"]["scene"][key] = digest("different")
                self.b["analysis"]["scene"] = copy.deepcopy(self.b["manifest"]["scene"])
                self.rejected(key + " differs")

    def test_fg_on_claimed_off_in_manifest_still_rejected(self) -> None:
        self.b["manifest"]["arguments"] += ["--framegen", "2"]
        self.rejected("Frame generation is enabled in the actual arguments")

    def test_equal_fg_on_runs_are_not_native_performance_acceptance(self) -> None:
        for run in (self.a, self.b):
            run["manifest"]["requestedProfile"]["requestedFrameGenerationFactor"] = 2
            run["analysis"]["requestedProfile"]["requestedFrameGenerationFactor"] = 2
        self.rejected("not explicitly 1")

    def test_changed_rt_upscale_or_cap_rejects_quality_confounds(self) -> None:
        for key, value in (("rayTracing", "off"), ("upscaler", "Performance"), ("outputWidth", 1920), ("titleFpsCap", 60)):
            with self.subTest(key=key):
                self.b = fixture("B", 34)
                self.b["manifest"]["requestedProfile"][key] = value
                self.b["analysis"]["requestedProfile"][key] = value
                self.rejected("profile " + key + " differs")

    def test_stale_analysis_of_another_build_is_rejected(self) -> None:
        self.b["analysis"]["engine"]["sha256"] = digest("old")
        self.rejected("different engine identity")

    def test_matching_wrong_arguments_do_not_validate_false_profile(self) -> None:
        for run in (self.a, self.b):
            run["manifest"]["arguments"][3] = "1080p"
        self.rejected("Actual output selection disagrees")

    def test_omitted_quality_identity_is_unknown_not_equal(self) -> None:
        for run in (self.a, self.b):
            run["manifest"]["scene"]["seedDataSha256"] = None
            run["analysis"]["scene"]["seedDataSha256"] = None
        self.rejected("Missing full SHA-256 identity")

    def test_blank_and_nonfinite_timing_values_are_not_zero(self) -> None:
        for value in (None, float("nan"), float("inf"), True, 0):
            with self.subTest(value=value):
                self.b = fixture("B")
                self.b["analysis"]["timing"]["meanMs"] = value
                self.rejected("invalid: meanMs")

    def test_compilation_and_missing_counters_reject_cache_existence_shortcut(self) -> None:
        for key in compare.WARM_COUNTERS:
            with self.subTest(key=key):
                self.b = fixture("B")
                self.b["analysis"]["counters"][key]["value"] = 1
                self.rejected("not a warmed-route comparison")
                self.b["analysis"]["counters"].pop(key)
                self.rejected("unknown is not zero")

    def test_erased_dropped_or_lost_work_invalidates_even_fast_cadence(self) -> None:
        for key in compare.WORK_COUNTERS:
            with self.subTest(key=key):
                self.b = fixture("B", 120)
                self.b["analysis"]["counters"][key]["value"] = 1
                self.rejected("lost or incomplete rendering work")

    def test_high_overhead_recording_is_not_accepted_on_either_run(self) -> None:
        self.a["manifest"]["environment"]["LEILA_RECORD"] = r"D:\capture"
        self.b["manifest"]["environment"]["LEILA_RECORD"] = r"D:\capture"
        self.rejected("High-overhead analysis control LEILA_RECORD")

    def test_runtime_switch_differences_cannot_hide_behind_equal_profile_labels(self) -> None:
        self.b["manifest"]["arguments"] += ["--set", "LEILA_BVH_BUILDER=0"]
        self.rejected("Actual non-path runtime controls differs")

    def test_declared_implementation_control_allows_actual_feature_ab(self) -> None:
        self.a["manifest"]["arguments"] += ["--set", "LEILA_READBACK_JOIN=0"]
        self.b["manifest"]["arguments"] += ["--set", "LEILA_READBACK_JOIN=1"]
        result = compare.compare_runs(self.a, self.b, ("LEILA_READBACK_JOIN",))
        self.assertTrue(result["comparisonAdmissible"], result["issues"])
        self.assertEqual(result["declaredImplementationChanges"], [{"control": "LEILA_READBACK_JOIN", "baseline": "0", "candidate": "1"}])
        self.assertFalse(result["equivalentWorkVerified"])

    def test_declaring_one_control_does_not_hide_a_second_change(self) -> None:
        self.a["manifest"]["arguments"] += ["--set", "LEILA_READBACK_JOIN=0", "--set", "LEILA_TEXTURE_DIRTY_MIPS=0"]
        self.b["manifest"]["arguments"] += ["--set", "LEILA_READBACK_JOIN=1", "--set", "LEILA_TEXTURE_DIRTY_MIPS=1"]
        result = compare.compare_runs(self.a, self.b, ("LEILA_READBACK_JOIN",))
        self.assertFalse(result["comparisonAdmissible"])

    def test_changed_control_requires_explicit_values_not_guessed_defaults(self) -> None:
        for supplied in (False, True):
            with self.subTest(supplied=supplied):
                self.b = fixture("B")
                if supplied:
                    self.b["manifest"]["arguments"] += ["--set", "LEILA_READBACK_JOIN=1"]
                result = compare.compare_runs(self.a, self.b, ("LEILA_READBACK_JOIN",))
                self.assertFalse(result["comparisonAdmissible"])
                self.assertIn("omitted defaults are unknown", str(result["issues"]))

    def test_rendering_and_instrumentation_controls_cannot_be_declared_away(self) -> None:
        for key in ("LEILA_RECORD", "LEILA_FSR_ASYNC", "LEILA_BVH_BUILDER", "LEILA_DLSS_MODE", "LEILA_HDR", "LEILA_HOME", "VICTORY_SKIP"):
            with self.subTest(key=key):
                result = compare.compare_runs(self.a, self.b, (key,))
                self.assertFalse(result["comparisonAdmissible"])
                self.assertIn("exception is forbidden", str(result["issues"]))

    def test_duplicate_set_and_environment_contradiction_rejected(self) -> None:
        self.b["manifest"]["arguments"] += ["--set", "LEILA_PC_FSR=0"]
        self.b["manifest"]["environment"]["LEILA_PC_FSR"] = "2"
        self.rejected("Duplicate or empty --set")
        self.rejected("Environment and --set disagree")

    def test_driver_sdk_and_input_binding_changes_rejected(self) -> None:
        for kind in ("gpu", "sdk", "bindings"):
            with self.subTest(kind=kind):
                self.b = fixture("B")
                if kind == "gpu":
                    self.b["manifest"]["system"]["gpu"][0]["DriverVersion"] = "different"
                elif kind == "sdk":
                    self.b["manifest"]["sdk"][0]["sha256"] = digest("new sdk")
                else:
                    self.b["identity"]["bindingsSha256"] = digest("different keys")
                self.assertFalse(self.result()["comparisonAdmissible"])

    def test_pending_or_crashed_runtime_does_not_claim_stability(self) -> None:
        for value in (None, 1, -1):
            with self.subTest(value=value):
                self.b["manifest"]["process"]["exitCode"] = value
                self.rejected("Runtime has not exited successfully")

    def test_overlap_is_preserved_without_a_fictional_critical_path_sum(self) -> None:
        for run in (self.a, self.b):
            for key, value in (("card_lists_ms", 36.2), ("copyback_ms", 32.7), ("waited_card_ms", 23.1), ("prep_ms", 13)):
                run["analysis"]["counters"][key] = {"value": value, "aggregation": "mean", "observedRows": 2400, "missingRows": 0}
        result = self.result()
        self.assertTrue(result["comparisonAdmissible"])
        self.assertEqual(result["phaseCounters"]["card_lists_ms"]["candidate"]["value"], 36.2)
        self.assertNotIn("translationMs", result)
        self.assertNotIn("criticalPathMs", result)
        self.assertIn("must not be added", " ".join(result["interpretation"]))

    def test_input_file_hashes_and_cli_exit_codes(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            paths = []
            for run in (self.a, self.b):
                directory = root / run["manifest"]["runLabel"]
                directory.mkdir()
                paths.append(directory)
                (directory / "engine-frames.snapshot.csv").write_text("csv", encoding="utf-8")
                for name in ("manifest", "analysis"):
                    (directory / (name + ".json")).write_text(json.dumps(run[name]), encoding="utf-8")
            output = root / "comparison.json"
            done = subprocess.run([sys.executable, str(SCRIPT), *(str(p) for p in paths), "--output", str(output)], capture_output=True, text=True)
            self.assertEqual(done.returncode, 0, done.stderr + done.stdout)
            report = json.loads(output.read_text())
            self.assertEqual(report["baseline"]["files"]["snapshotSha256"], digest("csv"))
            (paths[1] / "engine-frames.snapshot.csv").write_text("changed", encoding="utf-8")
            stale = subprocess.run([sys.executable, str(SCRIPT), *(str(p) for p in paths)], capture_output=True, text=True)
            self.assertEqual(stale.returncode, 2)
            self.assertIn("stale or the snapshot changed", stale.stdout)
            self.assertIn('"candidate": 34.0', stale.stdout)
            original = (paths[0] / "analysis.json").read_bytes()
            protected = subprocess.run([sys.executable, str(SCRIPT), *(str(p) for p in paths), "--output", str(paths[0] / "analysis.json")], capture_output=True, text=True)
            self.assertEqual(protected.returncode, 2)
            self.assertEqual((paths[0] / "analysis.json").read_bytes(), original)

    def test_json_rejects_duplicate_or_nonfinite_evidence_members(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "invalid.json"
            for text in ('{"fps": NaN}', '{"fps": 20, "fps": 60}'):
                path.write_text(text)
                with self.assertRaises(ValueError):
                    compare.read_json(path)


if __name__ == "__main__":
    unittest.main()
