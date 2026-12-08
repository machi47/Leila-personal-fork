"""Streaming churn: how much decoded data is requested again (same file+offset) after first load — eviction re-reads
that a larger resident cache would remove; plus unique working set."""
import sys, collections
files = {}; seen = {}; first = rep = 0; rep_n = 0; uniq_by = collections.Counter(); rep_by = collections.Counter()
gaps = []
t0 = None
for line in open(sys.argv[1], encoding='utf-8', errors='replace'):
    p = line.rstrip('\n').split('\t')
    if p[0] == 'F': files[p[1]] = p[2].replace(chr(92), '/').split('/')[-1]; continue
    if p[0] != 'R' or len(p) < 13: continue
    fh, off, dst, done = p[3], int(p[4]), int(p[6]), int(p[11])
    t0 = t0 or done
    k = (fh, off); name = files.get(fh, fh)
    cat = name.split('_')[1] if name.startswith('ttdb_') else name
    if k in seen:
        rep += dst; rep_n += 1; rep_by[cat] += dst; gaps.append((done - seen[k]) / 1000)
    else:
        first += dst; uniq_by[cat] += dst
    seen[k] = done
G = 2**30
print('unique decoded working set %.2f GB; re-requested %.2f GB in %d requests (%.0f%% of all decoded bytes)' % (first / G, rep / G, rep_n, 100 * rep / (first + rep)))
for c, v in rep_by.most_common(10): print('  %-24s unique %6.2f GB  re-read %6.2f GB' % (c, uniq_by[c] / G, v / G))
gaps.sort(); n = len(gaps)
if n: print('time between first load and re-request (s): p10 %.0f p50 %.0f p90 %.0f' % (gaps[n // 10], gaps[n // 2], gaps[9 * n // 10]))
