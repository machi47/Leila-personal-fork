import csv, sys, collections, re
r = list(csv.reader(open(sys.argv[1], encoding='utf-8', errors='replace'))); h = r[0]
rows = [x for x in r[1:] if len(x) == len(h)]
by = collections.defaultdict(list)
for i, name in enumerate(h[1:], 1):
    m = re.search(r'pid_(\d+)_.*engtype_([^)]*)\)', name)
    if m: by[(m.group(1), m.group(2))].append(i)
def series(cols):
    out = []
    for x in rows:
        v = 0.0
        for c in cols:
            try: v += float(x[c])
            except ValueError: pass
        out.append(v)
    return out
tot = {k: sum(series(c)) for k, c in by.items()}
pid = max((k for k in tot if k[1] == '3D'), key=tot.get)[0]; print('busiest pid', pid)
for (p, eng), cols in sorted(by.items()):
    if p != pid: continue
    s = series(cols); act = [v for v in s if v > 1]
    if not act: continue
    act_sorted = sorted(act); n = len(act)
    print('%-12s samples %3d  mean %5.1f%%  p50 %5.1f  p90 %5.1f  max %5.1f' % (eng, n, sum(act) / n, act_sorted[n // 2], act_sorted[9 * n // 10], act_sorted[-1]))
s3 = series(by[(pid, '3D')]); print('3D per-second series (last 200):', ' '.join('%.0f' % v for v in s3[-200:][::5]))
