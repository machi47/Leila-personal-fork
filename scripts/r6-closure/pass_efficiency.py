"""Per-pipeline memory efficiency of one replayed frame from per-command hardware counters (GPUPerfAPI, each command
sampled alone): time, bytes to/from memory, achieved GB/s against the card's DRAM peak, unit busy shares, and how much
of the frame runs far below the memory limit. usage: pass_efficiency.py MERGED_COUNTERS.csv OUT.md [peak_GBps=800]
GPUTime is ns; FetchSize/WriteSize are bytes. Commands that ran away under counter sampling are dropped (--drop HASH)."""
import collections, csv, sys
src, out = sys.argv[1], sys.argv[2]
peak = float(sys.argv[3]) if len(sys.argv) > 3 and not sys.argv[3].startswith('--') else 800.0
drop = [a for i, a in enumerate(sys.argv) if i and sys.argv[i - 1] == '--drop']
rows = [r for r in csv.DictReader(open(src, encoding='utf-8-sig')) if not any(d in r['what'] for d in drop)]
f = lambda r, k: float(r[k] or 0)
B = lambda r: f(r, 'FetchSize') + f(r, 'WriteSize')
def kind(r):
    w = r['what'] or r['kind']
    if w.startswith('leila'): return 'ours'
    if r['kind'].startswith(('cop', 'clear')): return r['kind'] if r['kind'].startswith('clear') else 'copies'
    if any(s in w for s in ('mesh', 'vertex', 'pixel')): return 'draw'
    return 'compute'
key = lambda r: (r['what'].split(' (DXIL')[0] if kind(r) in ('draw', 'compute', 'ours') else kind(r))
tot = sum(f(r, 'GPUTime') for r in rows)
L = ['# Pass efficiency (derived counters)', '',
     'Source: %s, %d commands, %.2f ms sampled (commands timed one at a time, so tiny commands look costlier than '
     'in the overlapped frame). Peak taken as %.0f GB/s (RX 7900 XT DRAM). Bytes are L2 traffic to/from memory.' % (src.split('/')[-1], len(rows), tot / 1e6, peak), '']
cls = collections.defaultdict(lambda: [0.0, 0])
for r in rows:
    t = f(r, 'GPUTime'); bw = B(r) / t if t else 0
    c = ('>=50%% of peak' if bw >= peak / 2 else '19-50%%' if bw >= 150 else '<150 GB/s') % ()
    c += ', memory unit busy %s' % ('>=60%' if f(r, 'MemUnitBusy') >= 60 else '<60%')
    c += ', ' + ('<20 us' if t < 2e4 else '>=20 us')
    cls[c][0] += t; cls[c][1] += 1
L += ['| class | ms | share | commands |', '|---|---:|---:|---:|']
L += ['| %s | %.2f | %.0f%% | %d |' % (c, t / 1e6, 100 * t / tot, n) for c, (t, n) in sorted(cls.items(), key=lambda x: -x[1][0])]
g = collections.defaultdict(lambda: [0.0] * 9)
for r in rows:
    t = f(r, 'GPUTime'); e = g[(kind(r), key(r))]
    e[0] += t; e[1] += f(r, 'FetchSize'); e[2] += f(r, 'WriteSize'); e[3] += 1
    for i, k in enumerate(('MemUnitBusy', 'TexUnitBusy', 'CSBusy', 'L0CacheHit', 'L2CacheHit'), 4): e[i] += f(r, k) * t
L += ['', '| kind | pipeline | commands | ms | read MB | write MB | GB/s | % peak | mem busy | tex busy | CS busy | L0 hit | L2 hit |',
      '|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|']
for (k, p), e in sorted(g.items(), key=lambda x: -x[1][0])[:60]:
    t = e[0] or 1
    L.append('| %s | %s | %d | %.3f | %.1f | %.1f | %.0f | %.0f | %.0f | %.0f | %.0f | %.0f | %.0f |' % (
        k, p, e[3], t / 1e6, e[1] / 1e6, e[2] / 1e6, (e[1] + e[2]) / t, 100 * (e[1] + e[2]) / t / peak,
        e[4] / t, e[5] / t, e[6] / t, e[7] / t, e[8] / t))
open(out, 'w', encoding='utf-8').write('\n'.join(L) + '\n')
print('\n'.join(L[:16]))
