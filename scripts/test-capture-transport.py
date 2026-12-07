#!/usr/bin/env python3
"""Exercise capture transport against the replayed engine's actual startup code.

This focused regression links the real launcher helper and copies the current
engine's startup filter, --set application, and environment replacement blocks
into an isolated single-threaded process. It deliberately does not claim to run
the full Clap command, GPU initialization, or a game. It rejects changed source
shapes instead of silently testing a second handwritten implementation.
"""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile


def between(source: str, start: str, end: str) -> str:
    begin = source.find(start)
    if begin < 0:
        raise ValueError(f"Engine source no longer contains required start: {start!r}")
    finish = source.find(end, begin + len(start))
    if finish < 0:
        raise ValueError(f"Engine source no longer contains required end: {end!r}")
    return source[begin:finish]


def make_fixture(engine: Path, repo: Path) -> str:
    play = (engine / "apps/leila/src/play.rs").read_text(encoding="utf-8")
    renamed = (engine / "crates/leila-core/src/renamed.rs").read_text(encoding="utf-8")
    if not re.search(
        r'#\[arg\(long\s*=\s*"set",\s*value_name\s*=\s*"NAME=VALUE"\)\]\s*more:\s*Vec<String>',
        play,
    ):
        raise ValueError("Engine --set argument declaration changed; update this cross-boundary fixture.")
    kept = between(play, "const KEPT: &[&str] = &[", "\nconst FG_TYPES:")
    leftovers = between(play, "fn leftovers(", "pub(crate) fn console_is_ours")
    override_start = "    let more: Vec<String> = o.more.iter().map(|m| leila_core::renamed::new_names(m)).collect();"
    overrides = between(play, override_start, "    if ultra {")
    if not play.index("fn settings_for_start(") < play.index(override_start) < play.index("pub(crate) fn prepare("):
        raise ValueError("The extracted override block is not inside current settings_for_start.")
    cleanup = between(
        play,
        "    let leftover = leftovers(std::env::vars_os().filter_map(|(k, _)| k.into_string().ok()));",
        "    keep_ram();",
    )
    rename_constants = between(renamed, "const OLD_PREFIX:", "const OLD_NAME:")
    rename_function = between(renamed, "pub fn new_names(", "pub fn carry_over(")
    helper = json.dumps(str(repo / "launcher/src-tauri/src/capture_transport.rs"), ensure_ascii=False)
    ownership = json.dumps(str(engine / "apps/leila/src/play/restart_settings.rs"), ensure_ascii=False)
    return f'''#![allow(dead_code)]
use std::collections::BTreeMap;
#[path = {helper}]
mod capture_transport;
#[path = {ownership}]
mod restart_settings;
mod leila_core {{ pub mod renamed {{
{rename_constants}
{rename_function}
}} }}
{kept}
{leftovers}
struct Play {{ more: Vec<String> }}

fn actual_settings_override(o: &Play, menu: &[(String, String)], restarted: bool, s: &mut BTreeMap<String, String>) {{
{overrides}
}}

fn actual_prepare_environment(s: BTreeMap<String, String>) {{
    // No other threads exist in this standalone child. Execute the engine's
    // actual removal/replacement block, not a mock map approximation.
{cleanup}
}}

fn main() {{
    let path = r"\\\\?\\C:\\Users\\machi 47\\Capture's folder\\session=one";
    let requested: Vec<(String, String)> = vec![
        ("LEILA_DIAGNOSTICS".into(), "1".into()),
        ("LEILA_BENCH_CSV".into(), format!("{{path}}\\\\frames.csv")),
        ("LEILA_D3D12_DRED".into(), "crumbs".into()),
        ("LEILA_EVIDENCE_DIR".into(), format!("{{path}}\\\\evidence")),
        ("LEILA_RECORD".into(), format!("{{path}}\\\\evidence\\\\replay")),
        ("LEILA_RECORD_AT".into(), "15".into()),
        ("LEILA_RECORD_FRAMES".into(), "1".into()),
        ("LEILA_RECORD_MAX_BYTES".into(), "234881024".into()),
        ("LEILA_RECORD_STAGING_BYTES".into(), "67108864".into()),
        ("LEILA_RECORD_CPU_BYTES".into(), "134217728".into()),
    ];
    for (key, value) in &requested {{ unsafe {{ std::env::set_var(key, value); }} }}
    actual_prepare_environment(BTreeMap::new());
    assert!(requested.iter().all(|(key, _)| std::env::var_os(key).is_none()),
        "Regression premise changed: environment-only controls are no longer erased by the actual engine startup.");

    let mut args = vec!["play".into(), "game.exe".into(), "--set".into(), "LEILA_FSR_ASYNC=0".into()];
    let forwarded = capture_transport::append(&mut args, &requested).unwrap();
    let more = args.windows(2).filter(|pair| pair[0] == "--set").map(|pair| pair[1].clone()).collect();
    let o = Play {{ more }};
    for restarted in [false, true] {{
        for (key, value) in &requested {{ unsafe {{ std::env::set_var(key, value); }} }}
        unsafe {{
            std::env::set_var("LEILA_HOME", "kept-home");
            std::env::set_var("LEILA_OBSOLETE_TEST_SWITCH", "discard");
        }}
        let mut s = BTreeMap::new();
        s.insert("LEILA_DIAGNOSTICS".into(), "0".into());
        let menu = vec![("LEILA_MENU_RT".into(), "software".into())];
        actual_settings_override(&o, &menu, restarted, &mut s);
        actual_prepare_environment(s);
        for (key, expected) in &forwarded {{
            assert_eq!(std::env::var(key).ok().as_deref(), Some(expected.as_str()),
                "capture control {{key}} lost across actual startup scrub (restarted={{restarted}})");
        }}
        assert_eq!(std::env::var("LEILA_HOME").unwrap(), "kept-home");
        assert!(std::env::var_os("LEILA_OBSOLETE_TEST_SWITCH").is_none());
        assert_eq!(std::env::var("LEILA_FSR_ASYNC").unwrap(), "0");
    }}
    println!("2 source-derived capture transport/startup checks passed; GPU runtime not exercised.");
}}
'''


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine-source", type=Path, required=True, help="Fully replayed candidate engine source")
    parser.add_argument("--rustc", default=os.environ.get("RUSTC", "rustc"))
    parser.add_argument("--emit-only", type=Path, help="Write the source-derived fixture without compiling it")
    args = parser.parse_args()
    repo = Path(__file__).resolve().parent.parent
    source = make_fixture(args.engine_source.resolve(), repo)
    if args.emit_only:
        args.emit_only.write_text(source, encoding="utf-8")
        print(f"Wrote source-derived fixture: {args.emit_only}")
        return
    with tempfile.TemporaryDirectory(prefix="leila-capture-transport-") as folder:
        fixture = Path(folder) / "capture-startup.rs"
        binary = Path(folder) / ("capture-startup.exe" if os.name == "nt" else "capture-startup")
        fixture.write_text(source, encoding="utf-8")
        subprocess.run([args.rustc, "--edition=2024", str(fixture), "-o", str(binary)], check=True, timeout=120)
        subprocess.run([str(binary)], check=True, timeout=30)


if __name__ == "__main__":
    main()
