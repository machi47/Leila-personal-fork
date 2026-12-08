"""Functional streaming map from LEILA_DSTORAGE_LOG: per file/category bytes, codec option, rate over time, latency."""
import sys, collections, os
files = {}; R = []
for line in open(sys.argv[1], encoding='utf-8', errors='replace'):
    p = line.rstrip('\n').split('\t')
    if p[0] == 'F': files[p[1]] = p[2]
    elif p[0] == 'R' and len(p) >= 13:
        R.append((p[3], int(p[4]), int(p[5]), int(p[6]), int(p[7], 16), int(p[8]), int(p[9]), int(p[10]), int(p[11])))
def cat(path):
    b = path.replace(chr(92), '/').split('/')
    n = b[-1]
    if n.endswith('.ttpf'): return 'ttdb/' + (b[-2] if len(b) > 1 else n)
    return n
t0 = min(r[8] for r in R); t1 = max(r[8] for r in R); span = (t1 - t0) / 1000
print('requests %d over %.0f s' % (len(R), span))
agg = collections.defaultdict(lambda: [0, 0, 0, collections.Counter()])
for fh, off, src, dst, opt, enq, sub, start, done in R:
    a = agg[cat(files.get(fh, fh))]; a[0] += 1; a[1] += src; a[2] += dst; a[3][opt] += 1
M = 2**20
print('%-22s %8s %10s %10s  options' % ('source', 'requests', 'disk MB', 'decoded MB'))
for k, (n, s, d, o) in sorted(agg.items(), key=lambda kv: -kv[1][2])[:25]:
    print('%-22s %8d %10.1f %10.1f  %s' % (k, n, s / M, d / M, dict(o.most_common(4))))
# time profile in 10 s bins: decoded MB/s
bins = collections.Counter(); lat = []
for fh, off, src, dst, opt, enq, sub, start, done in R:
    bins[(done - t0) // 10000] += dst; lat.append(done - enq)
print('decoded MB/s per 10 s:', ' '.join('%.0f' % (bins[i] / M / 10) for i in range(max(bins) + 1)))
lat.sort(); n = len(lat)
print('enqueue->done ms p50 %d p90 %d p99 %d max %d' % (lat[n // 2], lat[9 * n // 10], lat[99 * n // 100], lat[-1]))
