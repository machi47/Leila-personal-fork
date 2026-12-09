"""Vector-ALU instruction mix: console disassembly (leila shader-info --disasm) vs RGA gfx1100 ISA.
usage: isa_diff.py console.txt pc.isa [rows]"""
import re, sys, collections
rows = int(sys.argv[3]) if len(sys.argv) > 3 else 30
def norm(op): return re.sub(r'_e(32|64|64_dpp|32_dpp|_sdwa)$', '', op)
def console(path):
    c = collections.Counter()
    for line in open(path, encoding='utf-8', errors='replace'):
        m = re.match(r'\s*[0-9a-f]{6}:\s+(?:[0-9A-F]{8}\s+)+\s*(v_[a-z0-9_]+)', line)
        if m and m.group(1) not in ('v_nop',): c[norm(m.group(1))] += 1
    return c
def pc(path):
    c = collections.Counter()
    for line in open(path, encoding='utf-8', errors='replace'):
        code = line.split(';')[0].split('//')[0]
        ds = re.findall(r'v_dual_([a-z0-9_]+)', code)
        if ds:
            for d in ds: c[norm('v_' + d)] += 1
            continue
        m = re.match(r'\s*(v_[a-z0-9_]+)', code)
        if m and m.group(1) not in ('v_nop',): c[norm(m.group(1))] += 1
    return c
a, b = console(sys.argv[1]), pc(sys.argv[2])
print('console VALU', sum(a.values()), ' PC VALU', sum(b.values()))
keys = sorted(set(a) | set(b), key=lambda k: -(b[k] - a[k]))
for k in keys[:rows]: print(f"{k:26} {a[k]:6} {b[k]:6} {b[k]-a[k]:+6}")
print('fewer on PC:')
for k in keys[-10:]: print(f"{k:26} {a[k]:6} {b[k]:6} {b[k]-a[k]:+6}")
