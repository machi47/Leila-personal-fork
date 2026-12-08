"""First bytes of sample blocks per RDS5 block kind, with known-codec signature checks."""
import struct, os, sys, collections
SIG = {b'\x28\xb5\x2f\xfd': 'zstd', b'\x78\x9c': 'zlib', b'\x78\xda': 'zlib', b'\x78\x01': 'zlib', b'\x8c': 'oodle?', b'\xcc': 'oodle?'}
for f in sys.argv[1:]:
    sz = os.path.getsize(f)
    with open(f, 'rb') as h:
        n, = struct.unpack_from('<I', h.read(8), 4); h.seek(24)
        E = sorted((e for e in struct.unpack('<%dQ' % n, h.read(8 * n)) if e), key=lambda e: e & 0xFFFFFF)
        by = collections.defaultdict(list)
        for i, e in enumerate(E): by[(e >> 24) & 31].append(i)
        print('==', os.path.basename(f))
        for k, idx in sorted(by.items()):
            heads = collections.Counter(); shown = []
            for i in idx[:: max(1, len(idx) // 40)][:40]:
                h.seek((E[i] & 0xFFFFFF) * 256); b = h.read(16)
                heads[b[:2].hex()] += 1
                if len(shown) < 4: shown.append(b.hex(' '))
            print('  kind %2d n=%6d top first-2-bytes %s' % (k, len(idx), heads.most_common(5)))
            for s in shown: print('      ', s)
