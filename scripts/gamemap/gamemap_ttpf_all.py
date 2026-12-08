"""All RDS5 packs: per-category disk/decoded size, block count, block-size histogram, kind (low 5 bits of byte 3)."""
import struct, os, sys, glob, collections
root = sys.argv[1]; rows = []
cat = collections.defaultdict(lambda: collections.Counter()); kinds = collections.defaultdict(lambda: [0, 0, 0]); hist = collections.Counter()
for f in sorted(glob.glob(os.path.join(root, '**', '*.ttpf'), recursive=True)):
    sz = os.path.getsize(f)
    with open(f, 'rb') as h:
        hdr = h.read(24)
        if hdr[:4] != b'RDS5': print('not RDS5', f); continue
        n, = struct.unpack_from('<I', hdr, 4); total, = struct.unpack_from('<Q', hdr, 8); total &= 2**48 - 1
        E = sorted((e for e in struct.unpack('<%dQ' % n, h.read(8 * n)) if e), key=lambda e: e & 0xFFFFFF)
    U = []; carry = 0; prev = 0
    for e in E:
        u = ((e >> 29) & 0x7FFFF) << 11
        if u < prev: carry += 1 << 30
        prev = u; U.append(u + carry)
    offs = [e & 0xFFFFFF for e in E] + [sz // 256]; U.append(total)
    c = os.path.relpath(f, root).replace(os.sep, '/').split('/')[0]
    cat[c]['files'] += 1; cat[c]['disk'] += sz; cat[c]['decoded'] += total; cat[c]['blocks'] += len(E)
    for i, e in enumerate(E):
        k = (e >> 24) & 31; d = (offs[i + 1] - offs[i]) * 256; u = U[i + 1] - U[i]
        kinds[k][0] += 1; kinds[k][1] += d; kinds[k][2] += u; hist[1 << max(0, (u - 1).bit_length())] += 1
    ok = U[-2] <= total
G = 2**30
print('%-12s %5s %9s %9s %8s %6s' % ('category', 'files', 'disk GB', 'dec GB', 'blocks', 'ratio'))
for c, v in sorted(cat.items(), key=lambda kv: -kv[1]['disk']):
    print('%-12s %5d %9.2f %9.2f %8d %6.2f' % (c, v['files'], v['disk'] / G, v['decoded'] / G, v['blocks'], v['decoded'] / v['disk']))
t = sum((v for v in cat.values()), collections.Counter()); print('%-12s %5d %9.2f %9.2f %8d %6.2f' % ('TOTAL', t['files'], t['disk'] / G, t['decoded'] / G, t['blocks'], t['decoded'] / t['disk']))
print('block kinds (byte3 low 5 bits): kind entries disk_GB decoded_GB ratio')
for k, (c, d, u) in sorted(kinds.items()): print('  %2d %8d %8.2f %8.2f %5.2f' % (k, c, d / G, u / G, u / max(1, d)))
print('decoded block size histogram (pow2 ceiling):', sorted(hist.items()))
