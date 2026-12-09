"""Translation audit: the title's console code against the code the PC driver builds from our translation.

For the programs that hold most of the card's time in a run's pipeline report (LEILA_CARD_METER_PIPELINES=1), each
compute shader's original RDNA2 code (from our pipeline book, disassembled by `leila shader-info --disasm`) is
counted against the gfx1100 code that AMD's compiler makes of our DXIL (Radeon GPU Analyzer, live driver).
Counts per class: vector ALU, scalar ALU, vector memory (image/buffer/global), scalar memory, LDS; registers.

Usage: python -I translation_audit.py <run dir> --leila <leila.exe with shader-info> --book <known-shaders.bin>
         --dxil <folder of <hash>.dxil> --rga <rga.exe> --dxc <dxc.exe> --work <scratch dir> [--share 0.9]
Everything read is local; nothing is written outside --work.
"""
import csv
import os
import re
import subprocess
import sys
from collections import Counter

REPORT = re.compile(r"card pipeline\s+([\d.]+) ms a frame,.*?: (.*?) \[(.*)\]\s*$")
OP = re.compile(r"\b([sv]_[a-z0-9_]+|image_[a-z0-9_]+|buffer_[a-z0-9_]+|global_[a-z0-9_]+|ds_[a-z0-9_]+|tbuffer_[a-z0-9_]+)")
FREE = ("s_delay_alu", "s_code_end", "s_nop", "v_nop", "s_waitcnt", "s_waitcnt_depctr", "s_clause", "s_inst_prefetch",
        "s_set_inst_prefetch_distance", "s_sendmsg", "s_endpgm")


def classify(op):
    if op in FREE or op.startswith("s_waitcnt"):
        return None
    if op.startswith(("image_", "buffer_", "global_", "tbuffer_")):
        return "vmem"
    if op.startswith(("s_load", "s_buffer_load")):
        return "smem"
    if op.startswith("ds_"):
        return "lds"
    if op.startswith("v_dual_"):
        return "valu2"
    if op.startswith("v_"):
        return "valu"
    return "salu"


def count(text):
    c = Counter()
    for line in text.splitlines():
        s = line.strip()
        if not s or s.startswith((";", "//", "RootParam", "UsedResource", "Cs stage", "Ps stage", "Vs stage")):
            continue
        m = OP.match(s) or OP.search(s.split("//")[0])
        if m:
            k = classify(m.group(1))
            if k:
                c[k] += 1
                if m.group(1).startswith("v_mul_legacy"):
                    c["legacy_mul"] += 1
    return c


def run_report(run):
    """The last full pipeline report of a run: [(ms, name, {stage: hash})]."""
    lines = open(os.path.join(run, "stderr.log"), encoding="utf-8", errors="replace").read().splitlines()
    starts = [i for i, l in enumerate(lines) if "card pipelines over" in l or "card pipeline " in l and " a frame," in l]
    rows, last = [], {}
    for l in lines:
        m = REPORT.search(l)
        if not m:
            continue
        stages = dict(p.strip().split(" ", 1) for p in m.group(3).split(",") if " " in p.strip())
        last[(m.group(2), m.group(3))] = (float(m.group(1)), m.group(2), stages)
    return sorted(last.values(), key=lambda r: -r[0]) if starts else []


def pick(book, want, out):
    with open(book, "rb") as f:
        while True:
            head = f.read(37)
            if len(head) < 37:
                return False
            size = int.from_bytes(head[33:37], "little")
            if head[1:33].hex().startswith(want):
                with open(out, "wb") as o:
                    o.write(f.read(size))
                return True
            f.seek(size, 1)


def root_signature(dxc, dxil, work, name):
    dump = subprocess.run([dxc, "-dumpbin", dxil], capture_output=True, text=True).stdout
    table, inside = [], False
    for row in dump.split("; Resource Bindings:", 1)[-1].splitlines() if "; Resource Bindings:" in dump else []:
        if row.startswith("; ---"):
            inside = True
        elif inside and row.strip() in (";", ""):
            break
        elif inside:
            table.append(row)
    parts = ["RootFlags(CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED | SAMPLER_HEAP_DIRECTLY_INDEXED)"]
    sizes = {m.group(1): int(m.group(2)) for m in re.finditer(r"!\{i32 (\d+), %UserData\* undef, !\"\", i32 \d+, i32 \d+, i32 1, i32 (\d+)", dump)}
    for row in table:
        f = row.strip("; ").split()
        if len(f) < 6:
            continue
        kind, bind = f[-6] if len(f) >= 6 else "", f[-2]
        m = re.match(r"([a-z]+)(\d+)(?:,space(\d+))?", bind)
        if not m:
            continue
        reg, n, space = m.group(1), m.group(2), m.group(3) or "0"
        if reg == "cb":
            dwords = max(1, sizes.get("0", 16) // 4) if n == "0" and space == "0" else 0
            parts.append(f"RootConstants(num32BitConstants={dwords}, b{n}, space={space})" if dwords else f"CBV(b{n}, space={space})")
        elif reg == "s":
            parts.append(f"StaticSampler(s{n}, space={space})")
        elif reg == "t":
            parts.append(f"SRV(t{n}, space={space})")
        elif reg == "u":
            parts.append(f"UAV(u{n}, space={space})")
    hlsl = os.path.join(work, name + ".rs.hlsl")
    with open(hlsl, "w") as o:
        o.write('#define RS "' + ", ".join(parts) + '"\n')
    out = os.path.join(work, name + ".rs.bin")
    subprocess.run([dxc, "-T", "rootsig_1_1", "-E", "RS", hlsl, "-Fo", out], capture_output=True)
    return out if os.path.exists(out) else None


def pc_code(rga, dxc, dxil, work, name):
    rs = root_signature(dxc, dxil, work, name)
    if not rs:
        return None, {}
    isa, stats = os.path.join(work, name + ".isa"), os.path.join(work, name + ".csv")
    subprocess.run([rga, "-s", "dx12", "-c", "gfx1100", "--cs-blob", dxil, "--rs-bin", rs, "--isa", isa, "-a", stats],
                   capture_output=True, text=True, cwd=work)
    made = [f for f in os.listdir(work) if f.startswith("gfx1100_" + name) or f.startswith(name) and f.endswith(".isa") and "gfx1100" in f]
    isa_file = next((os.path.join(work, f) for f in os.listdir(work) if f.startswith("gfx1100_" + name) and f.endswith(".isa")), None)
    csv_file = next((os.path.join(work, f) for f in os.listdir(work) if f.startswith("gfx1100_" + name) and f.endswith(".csv")), None)
    if not isa_file:
        return None, {}
    regs = {}
    if csv_file:
        row = next(csv.DictReader(open(csv_file)))
        regs = {k: row.get(k) for k in ("USED_VGPRs", "USED_SGPRs", "VGPR_SPILLS", "SCRATCH_MEM", "USED_LDS_BYTES")}
    return open(isa_file, encoding="utf-8", errors="replace").read(), regs


def main(argv):
    run = argv[1]
    opt = {argv[i]: argv[i + 1] for i in range(2, len(argv) - 1) if argv[i].startswith("--")}
    share = float(opt.get("--share", "0.9"))
    work = opt["--work"]
    os.makedirs(work, exist_ok=True)
    rows = run_report(run)
    total = sum(r[0] for r in rows)
    print(f"{run}: {total:.2f} ms in {len(rows)} programs; auditing compute programs up to {share:.0%} of card time")
    out = []
    seen = 0.0
    for ms, name, stages in rows:
        if seen > share * total:
            break
        seen += ms
        h = stages.get("compute")
        if not h:
            continue
        orig = os.path.join(work, h + ".orig")
        dxil = os.path.join(opt["--dxil"], h + ".dxil")
        if not os.path.exists(dxil) or not (os.path.exists(orig) or pick(opt["--book"], h, orig)):
            out.append((ms, name, h, None, None, {}))
            continue
        console = subprocess.run([opt["--leila"], "shader-info", orig, "--disasm"], capture_output=True, text=True,
                                 encoding="utf-8", errors="replace").stdout
        pc, regs = pc_code(opt["--rga"], opt["--dxc"], dxil, work, h)
        out.append((ms, name, h, count(console), count(pc) if pc else None, regs))
    print(f"{'ms':>6} {'program':44} {'VALU c/pc':>11} {'x':>5} {'VMEM c/pc':>10} {'SMEM c/pc':>10} {'legacy':>6} {'VGPR':>4} {'spill':>5}")
    w = Counter()
    for ms, name, h, c, p, regs in out:
        if not c or not p:
            print(f"{ms:6.2f} {name[:44]:44} (no {'DXIL dump' if c is None else 'PC code'})")
            continue
        cv, pv = c["valu"] + c["valu2"], p["valu"] + 2 * p["valu2"]
        print(f"{ms:6.2f} {name[:44]:44} {cv:5}/{pv:<5} {pv / max(cv, 1):5.2f} {c['vmem']:4}/{p['vmem']:<5} {c['smem']:4}/{p['smem']:<5} "
              f"{c['legacy_mul']:6} {regs.get('USED_VGPRs', '?'):>4} {regs.get('VGPR_SPILLS', '?'):>5}")
        w["ms"] += ms
        w["valu_x_ms"] += ms * pv / max(cv, 1)
        w["vmem_x_ms"] += ms * p["vmem"] / max(c["vmem"], 1)
    if w["ms"]:
        print(f"time-weighted over {w['ms']:.2f} ms of audited compute: VALU x{w['valu_x_ms'] / w['ms']:.2f}, "
              f"vector memory x{w['vmem_x_ms'] / w['ms']:.2f} (PC dual-issue counted as two operations)")


if __name__ == "__main__":
    main(sys.argv)
