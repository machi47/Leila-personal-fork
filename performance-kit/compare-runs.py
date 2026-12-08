#!/usr/bin/env python3
"""Compare the existing capture kit's outputs without accepting a confounded gain.

This is an offline companion to Analyze-LeilaRun.ps1, not a recorder. It never
launches the title, changes a save, sums overlapping timers, infers generated
frames from image damage, or promotes host presents to unique rendered frames.
"""
from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import math
import os
from pathlib import Path, PureWindowsPath
import re
import sys
import tempfile
from typing import Any


HASH = re.compile(r"^[0-9a-fA-F]{64}$")
RUN_PATHS = {
    "LEILA_BENCH_CSV", "LEILA_HOME", "LEILA_CONFIG", "LEILA_CACHE_DIR",
    "LEILA_DATA_DIR", "LEILA_GAME_DIR", "LEILA_FIDELITYFX_DIR",
    "LEILA_MNK_BINDINGS",
}
# These are the controls used by this repo's high-overhead evidence/FG capture.
# Ordinary frame CSV logging is deliberately not classified as raw GPU capture.
INSTRUMENTATION = {
    "LEILA_RECORD", "LEILA_EVIDENCE_DIR", "LEILA_FG_DEBUG_CHECK",
    "LEILA_FSR_FRAMEGEN_DEBUG", "LEILA_LAND_READS",
}
PROFILE_FIELDS = (
    "console", "outputWidth", "outputHeight", "expectedQualityInputWidth",
    "expectedQualityInputHeight", "upscaler", "titleFpsCap", "rayTracing",
    "rayTracingSwitches", "requestedFrameGenerationFactor",
)
WARM_COUNTERS = ("pipe_made", "pipe_queued", "shader_misses")
WORK_COUNTERS = ("rows_lost", "dropped", "close_failures", "empty_recoveries")
PHASE_COUNTERS = (
    "card_lists_ms", "card_idle_ms", "waited_card_ms", "copyback_ms",
    "prep_ms", "submit_before_prep_ms", "copies_ms",
)
IMMUTABLE_CONTROLS = RUN_PATHS | INSTRUMENTATION | {
    "LEILA_PC_FSR", "LEILA_HW_RT", "LEILA_SERIES_S", "LEILA_FULLSCREEN",
    "LEILA_HDR", "LEILA_VSYNC", "LEILA_FPS", "LEILA_TITLE_FPS", "LEILA_RES",
}
IMMUTABLE_PREFIXES = (
    "LEILA_RECORD", "LEILA_EVIDENCE", "LEILA_FSR", "LEILA_DLSS",
    "LEILA_FRAMEGEN", "LEILA_BVH", "LEILA_RT_", "LEILA_MENU_",
)


def get(obj: Any, path: str, default: Any = None) -> Any:
    for key in path.split("."):
        if not isinstance(obj, dict) or key not in obj:
            return default
        obj = obj[key]
    return obj


def finite(value: Any) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool) and math.isfinite(value)


def sha256(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def read_json(path: Path) -> dict[str, Any]:
    # Reject NaN/Infinity rather than allowing them to bypass threshold checks.
    def invalid(value: str) -> None:
        raise ValueError(f"Non-finite JSON number: {value}")

    def unique(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
        result: dict[str, Any] = {}
        for key, value in pairs:
            if key in result:
                raise ValueError(f"Duplicate JSON member: {key}")
            result[key] = value
        return result

    with path.open(encoding="utf-8-sig") as stream:
        result = json.load(stream, parse_constant=invalid, object_pairs_hook=unique)
    if not isinstance(result, dict):
        raise ValueError(f"Expected a JSON object: {path.name}")
    return result


def read_run(directory: Path) -> dict[str, Any]:
    directory = directory.resolve(strict=True)
    manifest_path = directory / "manifest.json"
    analysis_path = directory / "analysis.json"
    manifest = read_json(manifest_path)
    analysis = read_json(analysis_path)
    issues: list[str] = []
    # Only read the known capture file inside the supplied run directory; do not
    # follow arbitrary absolute Windows paths embedded in an attached manifest.
    snapshot = directory / "engine-frames.snapshot.csv"
    if not snapshot.is_file():
        issues.append("Stable engine-frames.snapshot.csv is missing; a live writer is not a stable comparison input.")
        snapshot_hash = None
    else:
        snapshot_hash = sha256(snapshot)
        for label, identity in (
            ("manifest capture snapshot", get(manifest, "capture.snapshot.sha256")),
            ("analysis input identity", get(analysis, "inputIdentity.sha256")),
        ):
            if not isinstance(identity, str) or not HASH.fullmatch(identity):
                issues.append(f"Missing {label}; rerun Analyze-LeilaRun.ps1 on the retained snapshot.")
            elif identity.lower() != snapshot_hash:
                issues.append(f"{label} does not match the retained CSV bytes; analysis is stale or the snapshot changed.")
    return {
        "directory": str(directory), "manifest": manifest, "analysis": analysis,
        "loadIssues": issues, "identity": {
            "manifestSha256": sha256(manifest_path), "analysisSha256": sha256(analysis_path),
            "snapshotSha256": snapshot_hash,
            "bindingsSha256": sha256(directory / "home" / "bindings.ini") if (directory / "home" / "bindings.ini").is_file() else None,
        },
    }


def controls(manifest: dict[str, Any], issues: list[str]) -> tuple[dict[str, str], list[str]]:
    arguments = manifest.get("arguments")
    environment = manifest.get("environment")
    if not isinstance(arguments, list) or not all(isinstance(x, str) for x in arguments):
        issues.append("Exact launch argument array is missing.")
        arguments = []
    if not isinstance(environment, dict) or not all(isinstance(k, str) and isinstance(v, str) for k, v in environment.items()):
        issues.append("Exact child environment is missing.")
        environment = {}
    settings = {key: value for key, value in environment.items() if key.startswith(("LEILA_", "VICTORY_"))}
    command: list[str] = []
    seen: set[str] = set()
    index = 0
    while index < len(arguments):
        token = arguments[index]
        if token == "--set":
            index += 1
            if index >= len(arguments) or "=" not in arguments[index]:
                issues.append("Malformed --set argument.")
                break
            key, value = arguments[index].split("=", 1)
            if not key or key in seen:
                issues.append(f"Duplicate or empty --set key: {key!r}.")
            seen.add(key)
            if key in settings and settings[key] != value:
                issues.append(f"Environment and --set disagree for {key}.")
            settings[key] = value
        else:
            command.append(token)
        index += 1
    if len(command) < 2 or command[0] != "play":
        issues.append("Launch is not an identifiable engine play command.")
    else:
        # Game content is compared by gameExe.sha256, not its machine-local path.
        command[1] = "<game executable, hash checked separately>"
    if "--framegen" in command or any(x.startswith("--framegen=") for x in command):
        issues.append("Frame generation is enabled in the actual arguments; this is not an FG-off rendered-performance comparison.")
    def option(name: str) -> str | None:
        if command.count(name) != 1:
            issues.append(f"Expected exactly one actual {name} option.")
            return None
        at = command.index(name) + 1
        return command[at] if at < len(command) else None
    cap = option("--fps")
    if cap != str(get(manifest, "requestedProfile.titleFpsCap")):
        issues.append("Actual FPS cap differs from the requested-profile identity.")
    resolution = option("--res")
    if get(manifest, "requestedProfile.outputWidth") == 3840 and get(manifest, "requestedProfile.outputHeight") == 2160 and resolution != "4k":
        issues.append("Actual output selection disagrees with the recorded 4K profile.")
    if get(manifest, "requestedProfile.console") == "series-x" and "--series-s" in command:
        issues.append("Actual console selection is Series S despite the Series X profile.")
    for key in sorted(INSTRUMENTATION):
        value = settings.get(key, "").strip().lower()
        if value not in ("", "0", "false", "off"):
            issues.append(f"High-overhead analysis control {key} is active; retain this run as diagnostics, not performance acceptance.")
    return {key: value for key, value in settings.items() if key not in RUN_PATHS}, command


def sdk_identity(manifest: dict[str, Any]) -> list[tuple[str, str]] | None:
    files = manifest.get("sdk")
    if not isinstance(files, list) or not files:
        return None
    identity = []
    for file in files:
        name, digest = get(file, "path"), get(file, "sha256")
        if not isinstance(name, str) or not isinstance(digest, str) or not HASH.fullmatch(digest):
            return None
        identity.append((PureWindowsPath(name).name.lower(), digest.lower()))
    return sorted(identity)


def validate_run(run: dict[str, Any]) -> list[str]:
    m, a = run["manifest"], run["analysis"]
    issues = list(run.get("loadIssues", []))
    if m.get("schemaVersion") != 1 or a.get("schemaVersion") != 1:
        issues.append("Unsupported or missing capture-kit schemaVersion.")
    for name in ("engine.sha256", "gameExe.sha256", "scene.seedDataSha256", "scene.preparedDataSha256"):
        value = get(m, name)
        if not isinstance(value, str) or not HASH.fullmatch(value):
            issues.append(f"Missing full SHA-256 identity: {name}.")
    if get(m, "engine.sha256") != get(a, "engine.sha256"):
        issues.append("Analysis belongs to a different engine identity.")
    if get(m, "requestedProfile") != get(a, "requestedProfile") or get(m, "scene") != get(a, "scene"):
        issues.append("Analysis profile/scene differs from the manifest; regenerate analysis.")
    for marker in ("startUnixUs", "endUnixUs"):
        value = get(m, f"capture.{marker}")
        if not finite(value) or value != get(a, f"capture.{marker}"):
            issues.append(f"Analysis and completed capture marker disagree: {marker}.")
    if get(m, "capture.status") != "completed" or get(m, "capture.analysisStatus") != "written":
        issues.append("Capture/analysis is not completed.")
    if get(m, "process.exitCode") != 0:
        issues.append("Runtime has not exited successfully; full-run stability and log completion are unverified.")
    if get(m, "process.loggingErrors") != []:
        issues.append("Asynchronous process logging is incomplete or reports errors.")
    if not isinstance(get(m, "finalMenu"), str):
        issues.append("Final engine settings are missing; in-run menu changes are unreviewable.")
    if get(m, "requestedProfile.requestedFrameGenerationFactor") != 1:
        issues.append("Requested frame-generation factor is not explicitly 1 (FG off).")
    for field in PROFILE_FIELDS:
        if get(m, f"requestedProfile.{field}") is None:
            issues.append(f"Requested rendering profile is incomplete: {field}.")
    if not isinstance(get(m, "scene.notes"), str) or not get(m, "scene.notes").strip():
        issues.append("Scene/save/route notes are missing; the run label cannot establish a matched workload.")
    system = get(m, "system", {})
    if not isinstance(system, dict) or get(system, "errors") != []:
        issues.append("Machine/driver acquisition is missing or failed.")
    for key in ("cpu", "gpu", "os", "memoryBytes"):
        if not get(system, key):
            issues.append(f"Machine identity is incomplete: {key}.")
    if sdk_identity(m) is None:
        issues.append("Actual FidelityFX SDK file hashes are missing.")
    count = get(a, "samples.selected")
    seconds = get(a, "capture.requestedSeconds")
    coverage = get(a, "capture.coverageFraction")
    if not finite(count) or count < 1000 or not finite(seconds) or seconds < 60:
        issues.append("Capture is too short for sustained comparison (requires 1,000 intervals and 60 seconds).")
    if not finite(coverage) or not 0.97 <= coverage <= 1.02:
        issues.append("Marked interval coverage is incomplete or inconsistent.")
    if get(a, "assessment.integrityIssues") != 0:
        issues.append("The existing analyzer reports capture-integrity failures or no integrity result.")
    for key in WORK_COUNTERS + WARM_COUNTERS:
        counter = get(a, f"counters.{key}")
        if get(counter, "observedRows") != count or get(counter, "missingRows") != 0 or not finite(get(counter, "value")):
            issues.append(f"{key} telemetry is missing; unknown is not zero.")
        elif get(counter, "value") != 0:
            kind = "compilation-active / not a warmed-route comparison" if key in WARM_COUNTERS else "lost or incomplete rendering work"
            issues.append(f"{key}={get(counter, 'value')}: {kind}.")
    for key in ("averageHostFps", "meanMs", "p50Ms", "p95Ms", "p99Ms"):
        if not finite(get(a, f"timing.{key}")) or get(a, f"timing.{key}") <= 0:
            issues.append(f"Timing metric is absent or invalid: {key}.")
    return issues


def compare_runs(baseline: dict[str, Any], candidate: dict[str, Any], changed_controls: tuple[str, ...] = ()) -> dict[str, Any]:
    issues: list[dict[str, str]] = []
    settings: list[dict[str, str]] = []
    commands: list[list[str]] = []
    for name, run in (("baseline", baseline), ("candidate", candidate)):
        local = validate_run(run)
        switches, command = controls(run["manifest"], local)
        settings.append(switches)
        commands.append(command)
        issues.extend({"run": name, "reason": reason} for reason in local)
    b, c = baseline["manifest"], candidate["manifest"]
    def same(label: str, left: Any, right: Any) -> None:
        if left != right:
            issues.append({"run": "comparison", "reason": f"{label} differs between runs."})
    for field in PROFILE_FIELDS:
        same(f"Requested profile {field}", get(b, f"requestedProfile.{field}"), get(c, f"requestedProfile.{field}"))
    for field in ("gameExe.sha256", "scene.seedDataSha256", "scene.preparedDataSha256", "scene.notes"):
        same(field, get(b, field), get(c, field))
    same("Final saved engine menu", get(b, "finalMenu"), get(c, "finalMenu"))
    same("Copied input bindings", get(baseline, "identity.bindingsSha256"), get(candidate, "identity.bindingsSha256"))
    for key in ("cpu", "gpu", "os", "memoryBytes"):
        # Array order from CIM can change without changing the machine.
        left, right = get(b, f"system.{key}"), get(c, f"system.{key}")
        if isinstance(left, list) and isinstance(right, list):
            left = sorted(json.dumps(x, sort_keys=True) for x in left)
            right = sorted(json.dumps(x, sort_keys=True) for x in right)
        same(f"Machine/driver {key}", left, right)
    same("FidelityFX SDK binaries", sdk_identity(b), sdk_identity(c))
    allowed: set[str] = set()
    treatments = []
    for key in sorted(set(changed_controls)):
        if (not re.fullmatch(r"LEILA_[A-Z0-9_]+", key)
                or key in IMMUTABLE_CONTROLS or key.startswith(IMMUTABLE_PREFIXES)):
            issues.append({"run": "comparison", "reason": f"Changed-control exception is forbidden for rendering, presentation, instrumentation or non-LEILA control {key}."})
            continue
        left, right = settings[0].get(key), settings[1].get(key)
        if left is None or right is None or left == right:
            issues.append({"run": "comparison", "reason": f"Declared changed control {key} must have two explicit, different recorded values; omitted defaults are unknown."})
            continue
        allowed.add(key)
        treatments.append({"control": key, "baseline": left, "candidate": right})
    same("Actual non-path runtime controls", {k: v for k, v in settings[0].items() if k not in allowed}, {k: v for k, v in settings[1].items() if k not in allowed})
    same("Actual launch profile arguments", commands[0], commands[1])
    metrics = {}
    for field in ("averageHostFps", "meanMs", "p50Ms", "p95Ms", "p99Ms"):
        left, right = get(baseline["analysis"], f"timing.{field}"), get(candidate["analysis"], f"timing.{field}")
        change = 100 * (right / left - 1) if finite(left) and finite(right) and left > 0 else None
        metrics[field] = {"baseline": left, "candidate": right, "changePercent": change}
    phase_values = {
        key: {"baseline": get(baseline["analysis"], f"counters.{key}"), "candidate": get(candidate["analysis"], f"counters.{key}")}
        for key in PHASE_COUNTERS
    }
    return {
        "schemaVersion": 1,
        "status": "evidence_rejected" if issues else "recorded_protocol_matches",
        "comparisonAdmissible": not issues,
        "equivalentWorkVerified": False,
        "renderedPerformanceTargetVerified": False,
        "measurement": "Host/application present cadence only; not uniquely rendered or generated/displayed frames.",
        "baseline": {"runLabel": b.get("runLabel"), "engine": b.get("engine"), "files": baseline.get("identity")},
        "candidate": {"runLabel": c.get("runLabel"), "engine": c.get("engine"), "files": candidate.get("identity")},
        "metrics": metrics, "issues": issues,
        "declaredImplementationChanges": treatments,
        "phaseCounters": phase_values,
        "interpretation": [
            "Rejected comparisons retain raw values; an apparent increase is not an accepted speedup.",
            "Matched notes/save/settings do not prove the same camera, route, workload or visual correctness; inspect corresponding gameplay evidence and repeat A-B-B-A runs.",
            "Zero compilation counters support pipeline warmth only for the marked capture. A pre-existing cache alone does not establish warmth.",
            "Requested FSR selector, dimensions and flags are not observed provider activation; verify actual provider, render/output dimensions and path counters in runtime logs.",
            "card_lists_ms includes original rendering and translated GPU work. It does not isolate translation overhead. CPU waits and GPU phase counters overlap and must not be added.",
            "An external desktop burst does not identify real/generated frames by alternation or by which image is damaged; use presentation identity evidence.",
        ],
    }


def write_json(path: Path, value: dict[str, Any]) -> None:
    path = path.resolve()
    # Per-call temp files and replacement make concurrent writers leave either
    # complete report. No global mutable state or shared staging filename.
    temporary: str | None = None
    try:
        with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", dir=path.parent, prefix=path.name + ".", suffix=".tmp", delete=False) as stream:
            temporary = stream.name
            json.dump(value, stream, indent=2, allow_nan=False)
            stream.write("\n")
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temporary, path)
    finally:
        if temporary and os.path.exists(temporary):
            os.unlink(temporary)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path, help="Baseline run folder with manifest.json, analysis.json and stable CSV")
    parser.add_argument("candidate", type=Path, help="Candidate run folder produced by the same existing kit")
    parser.add_argument("--output", type=Path, help="Optional comparison JSON; prints JSON to stdout if omitted")
    parser.add_argument("--changed-control", action="append", default=[], metavar="LEILA_NAME", help="Explicit implementation control intentionally changed between A/B; both values must be recorded. Rendering/FG/instrumentation exceptions are forbidden.")
    args = parser.parse_args(argv)
    try:
        with ThreadPoolExecutor(max_workers=2) as pool:
            baseline, candidate = pool.map(read_run, (args.baseline, args.candidate))
        result = compare_runs(baseline, candidate, tuple(args.changed_control))
        if args.output:
            protected = {Path(run["directory"]) / name for run in (baseline, candidate) for name in ("manifest.json", "analysis.json", "engine-frames.snapshot.csv", "engine-frames.csv")}
            if args.output.resolve() in protected:
                raise ValueError("Output must not overwrite a capture input.")
            write_json(args.output, result)
            print(f"{result['status']}: {len(result['issues'])} issue(s); report: {args.output}")
        else:
            print(json.dumps(result, indent=2, allow_nan=False))
        return 0 if result["comparisonAdmissible"] else 2
    except (OSError, ValueError, TypeError) as error:
        print(f"Comparison could not read valid capture evidence: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
