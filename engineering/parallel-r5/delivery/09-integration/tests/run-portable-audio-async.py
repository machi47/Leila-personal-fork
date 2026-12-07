#!/usr/bin/env python3
"""Execute the actual audio/xasync source modules without the Windows GPU crate.

This is a portable module fixture, not a substitute for the native HLE gate.
The queue, provider, heap, carry, codec and tests are included unchanged.
Adapters provide only unrelated export registration, address logging and OOM
reporting. Dependencies are built from the candidate's existing Cargo.lock.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys


def between(text: str, start: str, end: str) -> str:
    return text[text.index(start):text.index(end)]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--target-dir", type=Path)
    parser.add_argument("--cargo", default="cargo")
    parser.add_argument("--rustc", default="rustc")
    parser.add_argument("--expected-count", type=int, default=58)
    args = parser.parse_args()
    if sys.platform != "linux":
        parser.error("This fixture has a Linux contract; Windows must use the complete native HLE test harness.")
    engine, output = args.engine.resolve(), args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    target = (args.target_dir or output / "target").resolve()
    env = os.environ.copy()
    env.update(CARGO_TARGET_DIR=str(target), CARGO_BUILD_JOBS="2",
               CARGO_PROFILE_DEV_DEBUG="0", CARGO_PROFILE_TEST_DEBUG="0", CARGO_INCREMENTAL="0")
    build_command = [args.cargo, "build", "--locked", "--manifest-path", str(engine / "Cargo.toml"),
                     "-p", "leila-formats", "-p", "leila-core", "--message-format=json"]
    build = subprocess.run(build_command, cwd=engine, env=env, capture_output=True, text=True, timeout=600)
    (output / "dependencies.jsonl").write_text(build.stdout)
    (output / "dependencies.log").write_text(build.stderr)
    if build.returncode:
        sys.stderr.write(build.stderr)
        return build.returncode
    libraries: dict[str, str] = {}
    for line in build.stdout.splitlines():
        item = json.loads(line)
        if item.get("reason") == "compiler-artifact":
            name = item["target"]["name"]
            if name in ("tracing", "leila_formats"):
                libraries[name] = next(f for f in item["filenames"] if f.endswith(".rlib"))
    if set(libraries) != {"tracing", "leila_formats"}:
        raise RuntimeError("Cargo did not report both required production dependency artifacts")
    source = engine / "crates/leila-hle/src"
    xg = (source / "modules/xgameruntime.rs").read_text()
    registry = (source / "registry.rs").read_text()
    layout = (source / "lib.rs").read_text().split("\nmod host;")[0]
    rust = "#![allow(dead_code, unused_imports)]\n" + layout
    rust += between(registry, "#[derive(Debug, Clone, Copy)]", "impl HleModule")
    rust += between(registry, "#[macro_export]", "static REGISTRY:")
    rust += "\npub mod runtime { pub fn main_image() -> Option<usize> { None } }\n"
    rust += "pub mod modules {\n pub mod xmem { pub fn report_allocator_refusal(_: usize) {} }\n"
    rust += " pub mod xgameruntime { use super::xasync; pub type HRESULT = i32; pub const S_OK: HRESULT = 0;\n"
    rust += between(xg, "#[repr(C)]", "const AREAS:")
    rust += between(xg, 'pub extern "system" fn add_ref', "pub fn put<T>")
    rust += between(xg, "#[cfg(test)]\npub(crate) fn method", 'pub extern "system" fn XGameRuntimeInitialize')
    rust += " }\n"
    for name in ("xasync", "audio"):
        rust += f" #[path = {json.dumps(str(source / 'modules' / (name + '.rs')))}] pub mod {name};\n"
    rust += "}\n"
    harness = output / "portable_audio_async.rs"
    harness.write_text(rust)
    binary = output / "portable_audio_async_tests"
    compile_command = [args.rustc, "--edition=2024", "--test", str(harness),
                       "--extern", "tracing=" + libraries["tracing"],
                       "--extern", "leila_formats=" + libraries["leila_formats"],
                       "-L", "dependency=" + str(target / "debug/deps"), "-o", str(binary)]
    compiled = subprocess.run(compile_command, cwd=engine, env=env, capture_output=True, text=True, timeout=180)
    (output / "compile.log").write_text(compiled.stdout + compiled.stderr)
    if compiled.returncode:
        sys.stderr.write(compiled.stderr)
        return compiled.returncode
    test_command = [str(binary), "--test-threads=2"]
    tested = subprocess.run(test_command, cwd=engine, env=env, capture_output=True, text=True, timeout=90)
    log = tested.stdout + tested.stderr
    (output / "tests.log").write_text(log)
    match = re.search(r"test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out", log)
    counts = dict(zip(("passed", "failed", "ignored", "measured", "filteredOut"), map(int, match.groups()))) if match else None
    expected = {"passed": args.expected_count, "failed": 0, "ignored": 0, "measured": 0, "filteredOut": 0}
    passed = tested.returncode == 0 and counts == expected
    files = [source / "modules/audio.rs", source / "modules/xasync.rs", source / "modules/xgameruntime.rs",
             engine / "crates/leila-formats/src/xma.rs", engine / "Cargo.lock", harness, output / "tests.log"]
    receipt = {
        "kind": "production source module harness", "platform": "Linux x86_64", "result": "passed" if passed else "failed",
        "counts": counts, "expected": expected, "commands": [build_command, compile_command, test_command],
        "limitations": ["Source-module execution only; full native Windows HLE compilation and runtime remain required.",
                        "Windows queue-wait and DirectStorage IOCP fixtures are not executed by this portable harness."],
        "files": [{"path": str(f), "sha256": hashlib.sha256(f.read_bytes()).hexdigest()} for f in files],
    }
    (output / "validation.json").write_text(json.dumps(receipt, indent=2) + "\n")
    print(json.dumps({"result": receipt["result"], "counts": counts, "receipt": str(output / "validation.json")}))
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
