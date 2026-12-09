"""Per-pipeline GPU time of two replayed frames (leila replay --report-json), joined by pipeline: which work grows
with the scene's pixels and which does not. usage: scale_ledger.py LOW.json HIGH.json [pixel_ratio=2.25] [top=40]"""
import json, re, sys
def load(p):
    r = json.load(open(p, encoding='utf-8-sig'))['reports'][0][1]
    busy = sum(r['busy_ms'][1:]) / max(1, len(r['busy_ms'][1:]))
    return busy, {re.sub(r' \(DXIL.*', '', x[2]): x[0] for x in r['shaders']}
lo_busy, lo = load(sys.argv[1]); hi_busy, hi = load(sys.argv[2])
ratio = float(sys.argv[3]) if len(sys.argv) > 3 else 2.25
top = int(sys.argv[4]) if len(sys.argv) > 4 else 40
print('busy (loops 2+): low %.2f ms, high %.2f ms' % (lo_busy, hi_busy))
def kind(k):
    if k.startswith('copies'): return 'copies'
    if k.startswith('leila:'): return 'ours'
    if 'mesh' in k or 'vertex' in k or 'pixel' in k: return 'draws'
    return 'compute'
classes = {}
rows = []
for k in set(lo) | set(hi):
    a, b = lo.get(k, 0.0), hi.get(k, 0.0)
    g = b / a if a > 0.02 else None
    c = 'new' if a == 0 else 'gone' if b == 0 else 'pixels' if g >= 0.75 * ratio else 'fixed' if g <= 1.25 else 'partly'
    classes.setdefault((kind(k), c), [0.0, 0.0, 0]); e = classes[(kind(k), c)]; e[0] += a; e[1] += b; e[2] += 1
    rows.append((b, a, k, c))
print('\n%-8s %-7s %5s %9s %9s' % ('kind', 'scaling', 'n', 'low ms', 'high ms'))
for (kd, c), (a, b, n) in sorted(classes.items(), key=lambda x: -x[1][1]):
    print('%-8s %-7s %5d %9.2f %9.2f' % (kd, c, n, a, b))
print('\n%-70s %8s %8s %6s %s' % ('pipeline', 'low ms', 'high ms', 'x', 'scaling'))
for b, a, k, c in sorted(rows, reverse=True)[:top]:
    print('%-70s %8.3f %8.3f %6s %s' % (k[:70], a, b, '%.2f' % (b / a) if a > 0.02 else '-', c))
print('\nsum of pipelines: low %.2f ms, high %.2f ms' % (sum(lo.values()), sum(hi.values())))
