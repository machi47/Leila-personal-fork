#!/usr/bin/env python3
"""Validate a finished CI candidate and prepare its user-facing release files."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import struct
from pathlib import Path
from typing import BinaryIO


# The complete ordered 106-patch R5 recipe at fa7f2f8405c1c41a5bbf0286b6c60258cd0548aa.
# Later campaigns may append patches, but may not silently drop or replace that
# baseline. Hash canonical JSON rather than depending on indentation/key order.
R5_PATCH_COUNT = 106
R5_RECIPE_SHA256 = "c1bb1b515491191e9deaf31556f8a4a962dc3a5830a708617d28278043f63ffa"
R6_CAMPAIGN = "leila-r6-session-repair-2026-12-07"
R6_MANIFEST = "engineering/r6-session-audit/native-tests.json"
R6_INHERITED_PATCH_COUNT = 120
R6_INHERITED_RECIPE_SHA256 = "4d00c68a3f3bb5a022c9e583835b4063ad996e7c26bac79afd5d4e0c9299eb65"


def validate_patch_series(patches: list[dict]) -> None:
    if not isinstance(patches, list) or len(patches) < R5_PATCH_COUNT:
        raise ValueError("R5 source tree or ordered patch inventory is incomplete")
    for sequence, patch in enumerate(patches, 1):
        if not isinstance(patch, dict) or set(patch) != {"path", "sha256"}:
            raise ValueError("R5 source tree or ordered patch inventory has malformed entries")
        match = re.fullmatch(r"engine/patches/(\d{4})(?:-[^/\\]+)?\.patch", str(patch["path"]))
        if (not match or int(match[1]) != sequence
                or not re.fullmatch(r"[0-9a-f]{64}", str(patch["sha256"]))):
            raise ValueError("R5 source tree or ordered patch inventory has a gap, duplicate or invalid hash")
    prefix = json.dumps(patches[:R5_PATCH_COUNT], sort_keys=True, separators=(",", ":")).encode()
    if hashlib.sha256(prefix).hexdigest() != R5_RECIPE_SHA256:
        raise ValueError("R5 source tree or ordered patch inventory changed the inherited baseline")



def validate_gui_pe(stream: BinaryIO, file_size: int) -> None:
    """Read only 200 header bytes; reject a console runtime, DLL or wrong target."""
    def read_exact(length: int) -> bytes:
        data = stream.read(length)
        if len(data) != length:
            raise ValueError("GUI executable has a truncated PE header")
        return data

    stream.seek(0)
    dos = read_exact(64)
    if dos[:2] != b"MZ":
        raise ValueError("release download is not a Windows executable")
    pe_offset = struct.unpack_from("<I", dos, 0x3C)[0]
    if pe_offset < 64 or pe_offset > file_size - 24 - 112:
        raise ValueError("GUI executable PE header offset is outside the file")
    stream.seek(pe_offset)
    coff = read_exact(24)
    if coff[:4] != b"PE\0\0":
        raise ValueError("GUI executable has no PE signature")
    machine, sections = struct.unpack_from("<HH", coff, 4)
    optional_size, characteristics = struct.unpack_from("<HH", coff, 20)
    if machine != 0x8664:
        raise ValueError("GUI executable must target AMD64")
    if not characteristics & 0x0002 or characteristics & 0x2000:
        raise ValueError("GUI executable must be an executable image, not a DLL")
    if not 1 <= sections <= 96 or optional_size < 112:
        raise ValueError("GUI executable has invalid PE header dimensions")
    if pe_offset + 24 + optional_size + sections * 40 > file_size:
        raise ValueError("GUI executable PE headers extend outside the file")
    optional = read_exact(112)
    if struct.unpack_from("<H", optional, 0)[0] != 0x20B:
        raise ValueError("GUI executable must use PE32+")
    if struct.unpack_from("<H", optional, 68)[0] != 2:
        raise ValueError("release executable must use the Windows GUI subsystem; console runtime/helper refused")


def validate_r5(folder: Path, source: str, candidate: dict, build: dict, read) -> None:
    """Bind the published GUI to the checked-out source recipe and every required R5 test."""
    root = Path(__file__).resolve().parents[1]
    provenance = json.loads((root / "performance-provenance.json").read_text(encoding="utf-8-sig"))
    manifest = json.loads((root / "engineering/parallel-r5/delivery/09-integration/native-tests.json").read_text(encoding="utf-8-sig"))
    receipt = read("r5-native-results.json")
    campaign = "leila-r5-parallel-2026-12-07"
    patches = provenance["baselinePatches"] + provenance["performancePatches"]
    validate_patch_series(patches)
    if (provenance.get("round5", {}).get("campaign") != campaign
            or build.get("preparedEngineTree") != provenance.get("preparedEngineTree")
            or build.get("sourcePatches") != patches
            or build.get("upstreamCommit") != provenance.get("upstreamCommit")):
        raise ValueError("R5 embedded source tree or ordered patch inventory mismatch")
    if (build.get("schema") != 1 or build.get("profile") != "release"
            or build.get("analysisFeatures") != ["diagnostics", "record"]
            or not re.fullmatch(r"[0-9a-f]{64}", str(build.get("executableSha256", "")))
            or not re.fullmatch(r"[0-9a-f]+", str(build.get("translatorKey", "")))
            or build.get("automaticDiagnosticsSchema") != 1
            or build.get("gameValidated") is not False):
        raise ValueError("R5 embedded runtime, analysis features or build metadata invalid")
    if (manifest.get("schema") != 1 or manifest.get("campaign") != campaign
            or manifest.get("requiredSelectors") != 59 or manifest.get("requiredTests") != 68
            or len(manifest["required"]) != 59
            or sum(x["expectedCount"] for x in manifest["required"]) != 68):
        raise ValueError("R5 trusted native manifest is inconsistent")
    if (receipt.get("schema") != 1 or receipt.get("campaign") != campaign
            or receipt.get("sourceCommit") != source or receipt.get("status") != "passed"
            or receipt.get("requiredSelectors") != 59
            or any(receipt.get(key) != 68 for key in ("expectedTests", "selectedTests", "executedTests"))
            or candidate.get("r5NativeStatus") != "passed" or candidate.get("r5NativeTests") != 68):
        raise ValueError("R5 required native receipt is missing, failed, incomplete or from another source")
    rows = receipt.get("results")
    if not isinstance(rows, list) or len(rows) != 59:
        raise ValueError("R5 native selector results are missing or incomplete")
    seen = set()
    for required, actual in zip(manifest["required"], rows):
        if not isinstance(actual, dict):
            raise ValueError("R5 malformed selector result")
        key = tuple(required[k] for k in ("crate", "features", "selector"))
        count = required["expectedCount"]
        if (key in seen or tuple(actual.get(k) for k in ("crate", "features", "selector")) != key
                or count <= 0 or actual.get("status") != "passed"
                or any(actual.get(k) != count for k in ("expectedCount", "selectedCount", "passed"))
                or actual.get("failed") != 0 or actual.get("ignored") != 0):
            raise ValueError("R5 native selector identity or result mismatch")
        seen.add(key)
    if (any(receipt.get(k) is not False for k in ("nativeHalfProductionEnabled",
            "producerHeapProductionEnabled", "storageIocpDefaultEnabled", "targetGpuValidated", "gameValidated"))
            or any(candidate.get(k) is not False for k in ("nativeHalfLoweringEnabled",
            "producerHeapEnabled", "storageIocpDefaultEnabled", "gameValidated",
            "hardwareGpuValidated", "radeonGpuValidated"))):
        raise ValueError("R5 unqualified activation or target hardware claim")
    for filename, field in (("r5-native-results.json", "r5NativeSha256"),
                            ("performance-build.json", "performanceBuildSha256")):
        if candidate.get(field) != hashlib.sha256((folder / filename).read_bytes()).hexdigest():
            raise ValueError(f"R5 artifact metadata hash mismatch: {filename}")
    if candidate.get("launcherSizeBytes") != (folder / "leila.exe").stat().st_size:
        raise ValueError("R5 GUI size does not match the validated candidate")


def validate_r6(folder: Path, source: str, candidate: dict, build: dict, read) -> dict | None:
    """Require the appended campaign's own native receipt, not just the R5 gate."""
    if len(build["sourcePatches"]) == R5_PATCH_COUNT:
        return None
    root = Path(__file__).resolve().parents[1]
    provenance = json.loads((root / "performance-provenance.json").read_text(encoding="utf-8-sig"))
    campaign = provenance.get("round6", {})
    inherited = build["sourcePatches"][:R6_INHERITED_PATCH_COUNT]
    inherited_hash = hashlib.sha256(json.dumps(inherited, sort_keys=True, separators=(",", ":")).encode()).hexdigest()
    if (campaign.get("campaign") != R6_CAMPAIGN or campaign.get("nativeTests") != R6_MANIFEST
            or len(inherited) != R6_INHERITED_PATCH_COUNT or inherited_hash != R6_INHERITED_RECIPE_SHA256):
        raise ValueError("R6 campaign or preserved exported engine patch inventory is inconsistent")
    manifest = json.loads((root / R6_MANIFEST).read_text(encoding="utf-8-sig"))
    required = manifest.get("required")
    if (manifest.get("schema") != 1 or manifest.get("campaign") != R6_CAMPAIGN
            or not isinstance(required, list) or not required):
        raise ValueError("R6 trusted native manifest is invalid")
    for row in required:
        if (not isinstance(row, dict) or not all(isinstance(row.get(k), str) and row[k]
                for k in ("crate", "selector"))
                or not isinstance(row.get("features"), str)
                or type(row.get("expectedCount")) is not int or row["expectedCount"] <= 0
                or type(row.get("runIgnored", False)) is not bool):
            raise ValueError("R6 trusted native manifest contains an invalid selector")
    selectors = len(required)
    count = sum(row["expectedCount"] for row in required)
    if manifest.get("requiredSelectors") != selectors or manifest.get("requiredTests") != count:
        raise ValueError("R6 trusted native manifest declared counts are inconsistent")
    receipt = read("r6-native-results.json")
    if (receipt.get("schema") != 1 or receipt.get("campaign") != R6_CAMPAIGN
            or receipt.get("requiredEnvironment", {}) != manifest.get("requiredEnvironment", {})
            or receipt.get("sourceCommit") != source or receipt.get("status") != "passed"
            or receipt.get("requiredSelectors") != selectors
            or any(receipt.get(k) != count for k in ("expectedTests", "selectedTests", "executedTests"))
            or candidate.get("r6NativeStatus") != "passed" or candidate.get("r6NativeTests") != count):
        raise ValueError("R6 required native receipt is failed, incomplete or from another source")
    actual = receipt.get("results")
    if not isinstance(actual, list) or len(actual) != selectors:
        raise ValueError("R6 native selector results are missing or incomplete")
    seen = set()
    for expected, result in zip(required, actual):
        key = tuple(expected[k] for k in ("crate", "features", "selector"))
        if (key in seen or not isinstance(result, dict)
                or result.get("runIgnored", False) is not expected.get("runIgnored", False)
                or tuple(result.get(k) for k in ("crate", "features", "selector")) != key
                or result.get("status") != "passed"
                or any(result.get(k) != expected["expectedCount"] for k in ("expectedCount", "selectedCount", "passed"))
                or result.get("failed") != 0 or result.get("ignored") != 0):
            raise ValueError("R6 native selector identity or result mismatch")
        seen.add(key)
    if any(receipt.get(k) is not False for k in ("nativeHalfProductionEnabled",
            "producerHeapProductionEnabled", "storageIocpDefaultEnabled", "targetGpuValidated", "gameValidated")):
        raise ValueError("R6 unqualified activation or target hardware claim")
    if candidate.get("r6NativeSha256") != hashlib.sha256((folder / "r6-native-results.json").read_bytes()).hexdigest():
        raise ValueError("R6 artifact metadata hash mismatch")
    return receipt


def prepare(folder: Path, source: str, repository: str, run_id: str) -> str:
    if not re.fullmatch(r"[0-9a-f]{40}", source):
        raise ValueError("release source must be a complete Git commit SHA")
    if not re.fullmatch(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", repository):
        raise ValueError("invalid release repository")
    if not run_id.isdecimal():
        raise ValueError("invalid workflow run ID")

    def read(name: str) -> dict:
        path = folder / name
        if path.is_symlink() or not path.is_file() or path.stat().st_size > 1024 * 1024:
            raise ValueError(f"missing, nonregular or oversized release metadata: {name}")
        value = json.loads(path.read_text(encoding="utf-8-sig"))
        if not isinstance(value, dict):
            raise ValueError(f"release metadata is not an object: {name}")
        return value

    candidate = read("candidate.json")
    build = read("performance-build.json")
    native = read("native-replay.json")
    if candidate.get("sourceCommit") != source or build.get("sourceCommit") != source:
        raise ValueError("candidate or embedded runtime was built from a different commit")
    if build.get("sourceDirty") is not False:
        raise ValueError("embedded runtime source was not recorded as clean")
    if candidate.get("nativeWindowsCpuValidated") is not True or candidate.get("nativeDxilCompilerValidated") is not True:
        raise ValueError("required native CPU/DXIL validation did not pass")
    if native.get("sourceCommit") != source or native.get("status") not in ("passed", "unavailable"):
        raise ValueError("native replay result is missing, failed or belongs to another source")
    if candidate.get("nativeReplayStatus") != native["status"]:
        raise ValueError("candidate and native replay status disagree")
    if build.get("automaticEvidenceSchema") != 1 or build.get("archiveMaxBytes") != 448 * 1024 * 1024:
        raise ValueError("candidate does not declare the expected automatic evidence contract")
    if not re.fullmatch(r"[0-9a-f]{64}", str(build.get("analysisExecutableSha256", ""))):
        raise ValueError("candidate has no identified bundled analysis helper")

    executable = folder / "leila.exe"
    if executable.is_symlink() or not executable.is_file():
        raise ValueError("GUI launcher executable is missing or nonregular")
    validate_r5(folder, source, candidate, build, read)
    r6 = validate_r6(folder, source, candidate, build, read)
    digest = hashlib.sha256()
    with executable.open("rb") as stream:
        validate_gui_pe(stream, os.fstat(stream.fileno()).st_size)
        stream.seek(0)
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    sha256 = digest.hexdigest()
    if candidate.get("launcherSha256") != sha256:
        raise ValueError("GUI executable does not match the validated candidate hash")

    (folder / "SHA256SUMS.txt").write_text(f"{sha256}  leila.exe\n", encoding="utf-8")
    instructions = """Leila performance preview

1. Close the existing Leila launcher and game.
2. Download and open this release's leila.exe using the same Windows account.
3. Keep your existing game folder and installation location, then press Play.

For the personal 7800X3D / RX 7900 XT profile, Settings > Your PC > Use
suggested settings now selects Series X, 4K FSR Quality, FSR 2x generation
and a 60 rendered-FPS cap. Existing saved choices remain until you apply it.
The cap does not guarantee that the game can render 60 FPS.

The EXE contains the updated runtime and report helper. You do not need a
terminal, Codex, compiler, access token or separate helper download. This update
does not require unpacking or rebuilding the game. If shader translation changed
since your installed version, the launcher prepares compatible shaders
automatically; this is separate from your game files and saves.

Reports are collected automatically. About every 15 minutes of play, a completed
ZIP becomes available through Show diagnostics while the game keeps running.
The latest two live reports are retained per session. Exit or Stop creates the
final report, including available post-run analysis. Each ZIP is at most 448 MiB.
Attach that ZIP to chat; do not extract or select its internal files yourself.
Reports stay on your computer until you choose to share them.

This is an experimental performance/evidence build. Native Windows build/tests
passed; no particular Radeon gameplay FPS or cutscene repair is promised.
"""
    (folder / "READ-ME-FIRST.txt").write_text(instructions, encoding="utf-8")
    r6_summary = (f"- R6 runtime and evidence gates: **{r6['executedTests']} required tests across "
                  f"{r6['requiredSelectors']} selectors passed**; exact receipt attached.\n" if r6 else "")
    notes = f"""## Download and play

Download **leila.exe** below. Close the old launcher/game, open the new EXE using
the same Windows account, keep your existing folders, and press **Play**.
The updated runtime and report helper are included. No terminal, code or token
is needed. Your existing extracted game and save locations are reused.

Shader preparation may run automatically when translation changes; it does not
rebuild the game. Reports are saved about every 15 minutes during play and on
exit. Use **Show diagnostics** to select the ZIP and attach it to chat. The ZIP
limit is 448 MiB, and the latest two live reports are kept per session.

## Implemented in this build

- Preserve automatic frame, phase, shader and replay capture requests through engine startup by passing explicit launcher-owned settings.
- Enable GPU command breadcrumbs before device creation, while keeping the release runtime and shader translator feature set unchanged.
- Preserve complete retained one-MiB log segments when the shared report budget permits, and distinguish requested capture from confirmed recorder startup.
- Correct recommendations for the personal 7800X3D / RX 7900 XT hardware: Series X, 4K FSR Quality, FSR 2x frame generation, 60 rendered-FPS cap, and the existing RT-off graphics profile. Existing saved choices are preserved until Recommended is applied.
- Serialize settings saves and wait for the latest choice before Launch or Build shaders; report failed writes instead of launching with a stale selection.
- Label FSR Quality and requested generation accurately, expose 30/60/unlocked rendered-frame caps, and connect the title slow-load watchdog option to its engine setting.
- Record game-settings application results and prevent concurrent settings writes from overwriting active-run shader receipts.

This corrects missing evidence and launcher defects found while investigating
the cutscene-skip and later marina gameplay crash reports.
It does not claim that the GPU hang itself has been repaired. The earlier capture
transport correction preserved the translator; R5 changes shader source identity,
so compatible shader preparation can run automatically after updating.

R5 adds guarded host-owned XMA carry and bounded audio pump steps, generation-aware async admission and result ownership, and heap-owned descriptor retirement/deferred work. IOCP source reads remain experimental and default-off. Native-half representation/cache identity is integrated, but native-half lowering is disabled; producer-fed heap runtime is excluded. The build does not establish a target-game speedup or crash cure.

The existing runtime retains these changes:

- Cancel abandoned, not-started DirectStorage reads with the title's exact tag/mask contract; keep running-job ownership and completion order.
- Reuse the successful decode scratch already required by fragmented physical destinations across remaps; contiguous direct decoding stays direct.
- Bound optional fitting-request bypass and reuse page-list storage during waits.
- Qualify physical aliases by allocation generation, replace/reannounce views safely, and remove per-page tiny allocations and streaming-write temporary vectors.
- Reuse immutable wave/workgroup analysis separately, schedule changed path/postdom facts, and replace quadratic shader-support membership scans.
- Retain a bounded set of ready first-use graphics pipelines, with system-memory and DXGI-budget pressure release.

These source changes are enabled in their normal eligible paths; the existing
optional fitting-lane scheduler keeps its existing switch. Series X profile,
4K output and your saved rendering choices are preserved. The complete
implementation report is in `engineering/IMPLEMENTATION-ROUND-4.md`.

## Build result

- Source: [`{source[:12]}`](https://github.com/{repository}/commit/{source})
- [Windows build and checks](https://github.com/{repository}/actions/runs/{run_id})
- Native Windows CPU and DXIL checks passed.
- R5 ownership and semantic gates: **68 required tests across 59 selectors passed**; exact receipt attached.
{r6_summary}- Software WARP shader replay: **{native['status']}**.
- Actual Radeon/game performance of this candidate remains unmeasured. This preview does not promise 60/120 FPS or a repaired GPU hang.
- `leila.exe` SHA-256: `{sha256}`

The JSON/validation attachments record the build; **leila.exe is the only program
you need to download**. Source is available in the repository and source archives.
"""
    (folder / "RELEASE-NOTES.md").write_text(notes, encoding="utf-8")
    return sha256


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("source")
    parser.add_argument("repository")
    parser.add_argument("run_id")
    args = parser.parse_args()
    try:
        digest = prepare(args.folder, args.source, args.repository, args.run_id)
    except (OSError, ValueError) as error:
        parser.exit(1, f"Release preparation failed: {error}\n")
    print(f"Verified GUI release payload: {digest}")


if __name__ == "__main__":
    main()
