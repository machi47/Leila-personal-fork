#!/usr/bin/env python3
"""Compile self-authored kernels when DXC exists; no fake device execution."""
import argparse, json, pathlib, shutil, subprocess, sys
p=argparse.ArgumentParser()
p.add_argument("--dxc", default="dxc")
p.add_argument("--out", type=pathlib.Path, required=True)
a=p.parse_args()
dxc=shutil.which(a.dxc)
a.out.mkdir(parents=True,exist_ok=True)
entries=("Native","Legacy","NativeChain","LegacyChain","RawRoundTrip")
if not dxc:
    print(json.dumps({"result":"unavailable","reason":"DXC missing","expected":len(entries)*2,"actual":0}))
    sys.exit(77)
src=pathlib.Path(__file__).with_name("packed.hlsl")
rows=[]
for entry in entries:
    for opt in ("-Od","-O3"):
        stem=entry+opt
        cmd=[dxc,"-T","cs_6_2","-E",entry,"-HV","2018","-enable-16bit-types","-Gis",opt,"-Fo",str(a.out/(stem+".dxil")),"-Fc",str(a.out/(stem+".ll")),str(src)]
        try:
            q=subprocess.run(cmd,capture_output=True,text=True,timeout=120)
            rows.append({"entry":entry,"opt":opt,"command":cmd,"returncode":q.returncode,"stdout":q.stdout,"stderr":q.stderr})
        except subprocess.TimeoutExpired:
            rows.append({"entry":entry,"opt":opt,"command":cmd,"returncode":124,"stderr":"timeout"})
report={"result":"pass" if all(r["returncode"]==0 for r in rows) else "fail","actual":len(rows),"rows":rows,"gpu_execution":"not_run"}
(a.out/"compile.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
print(json.dumps(report))
sys.exit(0 if report["result"]=="pass" else 1)
