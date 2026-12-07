#!/usr/bin/env python3
"""Verify immutable campaign inputs with Git's parser, without fetching or editing.

Partial receipts are preserved as partial. This checks transport and ownership;
it deliberately does not confer implementation or native qualification.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import subprocess
import sys


class ValidationError(RuntimeError):
    pass


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValidationError(message)


def git(repo: Path, *args: str, data: bytes | None = None) -> bytes:
    result = subprocess.run(["git", "-C", str(repo), *args], input=data,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if result.returncode:
        raise ValidationError(f"git {' '.join(args)}: {result.stderr.decode(errors='replace')}")
    return result.stdout


def safe_path(path: str) -> str:
    parts = PurePosixPath(path).parts
    require(bool(path) and not path.startswith("/") and "\\" not in path and ":" not in path
            and all(ord(c) >= 32 for c in path)
            and all(p not in ("", ".", "..", ".git") for p in parts)
            and str(PurePosixPath(path)) == path,
            f"Non-canonical relative path: {path!r}")
    return path


def patch_paths(repo: Path, payload: bytes) -> list[str]:
    # git apply reports the destination for a rename/copy. Parse both directions
    # so an owned destination cannot conceal a read/removal outside ownership.
    return sorted(set(_patch_paths(repo, payload, False) + _patch_paths(repo, payload, True)))


def _patch_paths(repo: Path, payload: bytes, reverse: bool) -> list[str]:
    options = ("--reverse",) if reverse else ()
    records = git(repo, "apply", *options, "--numstat", "-z", "-", data=payload).split(b"\0")
    paths: list[str] = []
    index = 0
    while index < len(records) - 1:
        record = records[index]
        index += 1
        fields = record.split(b"\t", 2)
        require(len(fields) == 3, "Malformed Git numstat output")
        if fields[2]:
            paths.append(safe_path(fields[2].decode("utf-8")))
        else:
            require(index + 1 < len(records), "Truncated rename/copy inventory")
            paths.extend(safe_path(p.decode("utf-8")) for p in records[index:index + 2])
            index += 2
    require(bool(paths), "Empty patch inventory is not a runtime patch")
    return paths


def owned(path: str, patterns: list[str]) -> bool:
    return any(path == pattern or (pattern.endswith("/**")
               and path.startswith(pattern[:-2])) for pattern in patterns)


def verify(repo: Path, lock: dict) -> dict:
    campaign_path = "engineering/parallel-r5/campaign.json"
    campaign = json.loads(git(repo, "show", f"{lock['anchorCommit']}:{campaign_path}"))
    require(lock["campaign"] == campaign["campaign"], "Campaign identity mismatch")
    for key in ("sourceBaseline", "engineBaselineTree"):
        require(lock[key] == campaign[key], f"Baseline mismatch: {key}")
    entries = lock["inputs"]
    require(len(entries) == 8 and len({entry['lane'] for entry in entries}) == 8,
            "Expected exactly eight distinct worker input locks")
    pins = {entry["lane"]: entry["commit"] for entry in entries}
    lanes = {lane["id"]: lane for lane in campaign["lanes"]}
    reports = []
    for entry in entries:
        lane = lanes[entry["lane"]]
        require(entry["lane"][:2] in {f"{i:02}" for i in range(1, 9)}, "Not a worker input")
        require(entry["branch"] == lane["branch"], "Unexpected input branch")
        commit, prefix = entry["commit"], lane["deliveryPrefix"]
        require(len(commit) == 40 and all(c in "0123456789abcdef" for c in commit), "Not an immutable commit")
        git(repo, "merge-base", "--is-ancestor", lock["anchorCommit"], commit)
        changed = [p.decode() for p in git(repo, "diff", "--name-only", "-z", lock["anchorCommit"], commit).split(b"\0") if p]
        require(bool(changed) and all(safe_path(p).startswith(prefix) for p in changed),
                f"{entry['lane']}: write outside namespaced delivery")
        require(set(entry["files"]) == {p[len(prefix):] for p in changed}, "Locked inventory differs from commit")
        contents = {}
        for relative, identity in entry["files"].items():
            path = prefix + safe_path(relative)
            data = git(repo, "show", f"{commit}:{path}")
            mode_record = git(repo, "ls-tree", "-z", commit, "--", path)
            require(mode_record.startswith((b"100644 blob ", b"100755 blob ")), "Input must be a regular file")
            require(hashlib.sha256(data).hexdigest() == identity["sha256"] and len(data) == identity["bytes"],
                    f"Locked file hash/size mismatch: {path}")
            require(git(repo, "rev-parse", f"{commit}:{path}").decode().strip() == identity["gitBlob"],
                    f"Git blob identity mismatch: {path}")
            # Verify the immutable payload is also present unchanged in the integrated worktree.
            require((repo / path).read_bytes() == data, f"Merged input was modified: {path}")
            contents[relative] = data
        receipt_bytes = contents["handoff.json"]
        receipt = json.loads(receipt_bytes)
        require(hashlib.sha256(receipt_bytes).hexdigest() == entry["receiptSha256"], "Receipt hash mismatch")
        require(entry["receiptPath"] == prefix + "handoff.json", "Receipt path mismatch")
        for key, expected in (("schema", 1), ("campaign", lock["campaign"]), ("lane", entry["lane"]),
                              ("sourceBaseline", lock["sourceBaseline"]), ("engineBaselineTree", lock["engineBaselineTree"]),
                              ("state", entry["state"]), ("testedEngineTree", entry["testedEngineTree"])):
            require(receipt[key] == expected, f"Receipt field mismatch: {entry['lane']}/{key}")
        require(receipt["state"] in ("ready", "partial", "blocked"), "Unknown readiness")
        dependencies = receipt["dependencyCommits"]
        require(dependencies == entry["dependencyCommits"], "Dependency receipt/lock mismatch")
        if dependencies:
            require(isinstance(dependencies, dict) and set(dependencies) == set(lane["dependencies"]), "Dependency set mismatch")
            require(all(pins.get(name) == sha for name, sha in dependencies.items()), "Dependency pin differs from locked input")
        else:
            require(not lane["dependencies"], "Missing dependency pins")
        for artifact in receipt["orderedPatches"] + receipt["integrationAttachments"] + receipt["artifacts"]:
            path = safe_path(artifact["path"])
            require(path in contents and hashlib.sha256(contents[path]).hexdigest() == artifact["sha256"],
                    f"Receipt payload hash mismatch: {entry['lane']}/{path}")
        patch_inventory = []
        core_paths: set[str] = set()
        for artifact in receipt["orderedPatches"]:
            paths = patch_paths(repo, contents[artifact["path"]])
            require(all(owned(path, lane["engineOwnedPaths"]) for path in paths),
                    f"Runtime ownership conflict: {entry['lane']}/{artifact['path']}: {paths}")
            core_paths.update(paths)
            patch_inventory.append({"path": artifact["path"], "kind": "core", "paths": paths})
        require(core_paths == set(receipt["touchedEnginePaths"]), f"Touched path receipt mismatch: {entry['lane']}")
        for artifact in receipt["integrationAttachments"]:
            paths = patch_paths(repo, contents[artifact["path"]])
            require(set(paths) == set(artifact["targetPaths"]), "Shared attachment target inventory mismatch")
            require(bool(artifact.get("purpose")) and bool(artifact.get("after")), "Attachment lacks purpose/order")
            patch_inventory.append({"path": artifact["path"], "kind": "shared-attachment", "paths": paths})
        reports.append({"lane": entry["lane"], "commit": commit, "receiptState": receipt["state"],
                        "verifiedFiles": len(contents), "patchInventory": patch_inventory})
    return {"schema": 1, "result": "passed", "scope": "immutable input, ancestry, complete inventory, hashes and Git-parsed patch ownership only",
            "inputCount": len(reports), "fileCount": sum(r["verifiedFiles"] for r in reports), "inputs": reports}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--lock", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    lock_path = args.lock or args.repo / "engineering/parallel-r5/delivery/09-integration/inputs.lock.json"
    try:
        result = verify(args.repo.resolve(), json.loads(lock_path.read_text(encoding="utf-8")))
    except (ValidationError, KeyError, ValueError, OSError) as error:
        print(f"R5 input validation FAILED: {error}", file=sys.stderr)
        return 1
    encoded = json.dumps(result, indent=2) + "\n"
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(encoded, encoding="utf-8")
    print(f"Verified {result['inputCount']} immutable inputs, {result['fileCount']} files and every Git-parsed patch path; receipt states preserved.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
