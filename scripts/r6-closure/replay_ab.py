"""A/B per-pipeline GPU time from leila replay --report-json runs (A1..An, B1..Bn): means, spreads, totals.
usage: replay_ab.py PREFIX [N]"""
import json, re, sys, statistics as st
pre = sys.argv[1]; N = int(sys.argv[2]) if len(sys.argv) > 2 else 3
def load(n):
    r = json.load(open('%s_%s.json' % (pre, n), encoding='utf-8-sig'))['reports'][0][1]
    return r, {re.sub(r' \(DXIL.*', '', x[2]): x[0] for x in r['shaders']}
A = [load('A%d' % i) for i in range(1, N + 1)]; B = [load('B%d' % i) for i in range(1, N + 1)]
for tag, R in (('A', A), ('B', B)):
    for r, _ in R:
        print(tag, 'busy loops2-5 %.2f ms' % st.mean(r['busy_ms'][1:]), 'picture', r['pictures'][0][1][:8])
names = set.intersection(*[set(s) for _, s in A + B])
rows = sorted(((st.mean(a[1][k] for a in A), st.mean(b[1][k] for b in B), max(a[1][k] for a in A) - min(a[1][k] for a in A), k) for k in names), key=lambda x: -x[0])
print('%-60s %7s %7s %7s %6s' % ('pipeline', 'A ms', 'B ms', 'delta', 'spread'))
for a, b, s, k in rows[:40]:
    print('%-60s %7.3f %7.3f %+7.3f %6.3f' % (k[:60], a, b, b - a, s))
sh = [r for r in rows if not r[3].startswith(('copies', 'leila:'))]
cp = [r for r in rows if r[3].startswith('copies')]
print('shader pipelines common %d: A %.2f B %.2f delta %+.2f ms; copies (control) A %.2f B %.2f' % (len(sh), sum(r[0] for r in sh), sum(r[1] for r in sh), sum(r[1] - r[0] for r in sh), sum(r[0] for r in cp), sum(r[1] for r in cp)))
print('busy mean A %.2f B %.2f' % (st.mean(st.mean(r['busy_ms'][1:]) for r, _ in A), st.mean(st.mean(r['busy_ms'][1:]) for r, _ in B)))
