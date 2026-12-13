"""Per-zone GPA sums for a probe run: python -I opzones.py RUN [prefix]"""
import csv, glob, os, sys, collections
run = sys.argv[1]
prefix = sys.argv[2] if len(sys.argv) > 2 else ''
acc = collections.defaultdict(lambda: collections.defaultdict(list))  # what -> counter -> per-frame sums
for p in sorted(glob.glob(os.path.join(run, 'gpa-[0-9]*.csv'))):
    rows = list(csv.DictReader(open(p)))
    if not rows:
        continue
    ctrs = [k for k in rows[0] if k not in ('trigger', 'frame', 'sample', 'what')]
    per = collections.defaultdict(lambda: collections.defaultdict(float))
    cnt = collections.defaultdict(lambda: collections.defaultdict(int))
    frames = set()
    for r in rows:
        fr = int(r['frame'])
        if not (1 <= fr < 3):
            continue
        frames.add(fr)
        w = r['what']
        for k in ctrs:
            try:
                v = float(r[k])
            except ValueError:
                continue
            per[(w, fr)][k] += v
            cnt[(w, fr)][k] += 1
    for (w, fr), d in per.items():
        for k, v in d.items():
            if k.endswith('Busy'):
                v = v / max(1, cnt[(w, fr)][k])
            acc[w][k].append(v)
    acc['__frames__']['n'].append(len(frames))
def mean(xs):
    return sum(xs) / len(xs) if xs else 0.0
# per-frame mean: sums averaged over the frames that had the zone (zones absent in a frame count 0 is ignored)
rows = []
for w, d in acc.items():
    if w == '__frames__' or not w.startswith(prefix):
        continue
    rows.append((mean(d.get('GPUTime', [])) / 1e6, mean(d.get('WriteSize', [])) / 2**20, mean(d.get('FetchSize', [])) / 2**20, mean(d.get('MemUnitBusy', [])), len(d.get('GPUTime', [])), w))
rows.sort(reverse=True)
tot = sum(r[0] for r in rows)
print(f'zones {len(rows)}; GPUTime sum of shown zones {tot:.3f} ms/frame')
print('   ms/frame  writeMB fetchMB  mem%   n  what')
for r in rows[:45]:
    print(f'{r[0]:10.4f} {r[1]:8.1f} {r[2]:7.1f} {r[3]:5.1f} {r[4]:3d}  {r[5][:120]}')
