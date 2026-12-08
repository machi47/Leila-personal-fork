"""Sampled entropy map: 4 KiB at evenly spaced offsets per file. >7.9 bits/byte = compressed or encrypted
(indistinguishable by entropy), lower = plain structured data."""
import os, sys, math, collections, glob
os.chdir(sys.argv[1]); N = int(sys.argv[2])
def ent(b):
    c = collections.Counter(b); n = len(b)
    return -sum(v / n * math.log2(v / n) for v in c.values()) if n else 0
for f in sorted(glob.glob('**/*.rpf', recursive=True) + glob.glob('**/*.ttpf', recursive=True), key=os.path.getsize, reverse=True)[:40]:
    sz = os.path.getsize(f); hi = mid = lo = 0; zero = 0
    with open(f, 'rb') as h:
        for i in range(N):
            h.seek(sz * i // N); b = h.read(4096)
            if b.count(0) == len(b): zero += 1; continue
            e = ent(b)
            if e > 7.9: hi += 1
            elif e > 6.0: mid += 1
            else: lo += 1
    print('%-55s %7.2fGB  high %3d%%  mid %3d%%  low %3d%%  zero %3d%%' % (f.replace(os.sep, '/')[-55:], sz / 2**30, 100*hi//N, 100*mid//N, 100*lo//N, 100*zero//N))
