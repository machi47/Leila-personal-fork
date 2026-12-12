"""The frame pass by pass: each program or pipeline in two runs' card-window.csv (clancy_analyze.py --world),
named from the title's program containers (entry-point names embedded in the saved .cdxil), with its card time
in both runs and the ratio. usage: python -I pass_map.py NATIVE_RUN OTHER_RUN SHADER_DIR OUT.csv [top=60]
"""
import csv, os, re, sys

native_run, other_run, shader_dir, out = sys.argv[1:5]
top = int(sys.argv[5]) if len(sys.argv) > 5 else 60
NAME = re.compile(rb'\b((?:CS|PS|VS|MS|AS|GS|HS|DS)_[A-Za-z0-9_]{3,120})')
names = {}


def name_of(h, stage):
    if (h, stage) in names:
        return names[(h, stage)]
    found = ''
    p = os.path.join(shader_dir, f'{h}.{stage}.cdxil')
    if os.path.exists(p):
        data = open(p, 'rb').read()
        hits = [m.decode() for m in NAME.findall(data)]
        if hits:
            found = max(set(hits), key=hits.count)
    names[(h, stage)] = found
    return found


def label(what):
    parts = re.findall(r'(compute|vertex|pixel|mesh|amplification|hull|domain|geometry) ([0-9a-f]{16})', what)
    if not parts:
        return what
    named = [name_of(h, s) or f'{s} {h[:8]}' for s, h in parts]
    return ' + '.join(named)


def load(run):
    rows = csv.DictReader(open(os.path.join(run, 'card-window.csv'), encoding='utf-8'))
    return {r['what']: float(r['ms_per_frame']) for r in rows}


def kind(what):
    if what.startswith(('between lists', 'list start')) or 'read-backs' in what:
        return 'idle'
    if what.startswith('layer'):
        return 'layer'
    return 'draw' if what.startswith('draws') else 'compute' if what.startswith('compute') else 'other'


a, b = load(native_run), load(other_run)
rows = []
for what, ms in a.items():
    if kind(what) == 'idle' and what != 'between lists' and not what.startswith('list start') and 'read-backs' not in what:
        continue
    o = b.get(what, 0.0)
    rows.append((ms, o, ms / o if o > 0.003 else 0.0, kind(what), label(what), what))
rows.sort(key=lambda r: -r[0])
with open(out, 'w', encoding='utf-8', newline='\n') as f:
    w = csv.writer(f, lineterminator='\n')
    w.writerow(['native_ms', 'other_ms', 'ratio', 'kind', 'name', 'what'])
    for r in rows:
        w.writerow([f'{r[0]:.4f}', f'{r[1]:.4f}', f'{r[2]:.2f}', r[3], r[4], r[5]])
total = sum(r[0] for r in rows)
print(f'{len(rows)} entries, {total:.2f} ms a frame native; named {sum(1 for r in rows if r[4] != r[5])}')
for r in rows[:top]:
    print(f'{r[0]:7.3f} {r[1]:7.3f}  x{r[2]:4.2f}  {r[3]:7s} {r[4][:95]}')
