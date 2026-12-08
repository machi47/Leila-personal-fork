"""RDS5 (.ttpf) table probe: header words, 8-byte entries; statistical field typing per bit range."""
import struct, sys, os
f = sys.argv[1]; sz = os.path.getsize(f)
with open(f, 'rb') as h: hdr = h.read(24); 
n, = struct.unpack_from('<I', hdr, 4); big, = struct.unpack_from('<Q', hdr, 8); n2, z = struct.unpack_from('<2I', hdr, 16)
with open(f, 'rb') as h: h.seek(24); tab = h.read(n * 8)
E = sorted((struct.unpack_from('<Q', tab, i * 8)[0] for i in range(n)), key=lambda e: e & 0xFFFFFF)
zeros = sum(1 for e in E if e == 0); E = [e for e in E if e]; n = len(E)
print('zero entries', zeros); print('%s size=%d entries=%d hdr_u64=%#x (low48=%d, top=%#x) u32@16=%d u32@20=%d' % (os.path.basename(f), sz, n, big, big & (2**48-1), big >> 56, n2, z))
def field(lo, bits): return [(e >> lo) & ((1 << bits) - 1) for e in E]
for lo, bits, name in [(0, 24, 'b0-2'), (24, 8, 'b3'), (29, 3, 'b3hi3'), (24, 5, 'b3lo5'), (32, 16, 'b4-5'), (48, 16, 'b6-7'), (32, 32, 'b4-7')]:
    v = field(lo, bits); mono = sum(1 for a, b in zip(v, v[1:]) if b >= a) / max(1, len(v) - 1)
    print('  %-6s min %-10d max %-10d distinct %-6d monotone %.3f' % (name, min(v), max(v), len(set(v)), mono))
off = field(0, 24); unit = sz / max(off)
print('  if b0-2 is an offset: unit = file/max = %.1f bytes' % unit)
U = []; carry = 0; prev = 0
for e in E:
    u = ((e >> 29) & 0x7FFFF) << 11
    if u < prev: carry += 1 << 30
    prev = u; U.append(u + carry)
U.append(big & (2**48 - 1)); off = off + [sz // 256]; E = E + [0]; n = len(E)
print('  hypothesis U=((e>>29)&0x7ffff)<<11: last %d vs header total %d; monotone %.4f' % (U[-1], big & (2**48-1), sum(1 for a, b in zip(U, U[1:]) if b >= a) / (n - 1)))
import collections
lo5 = collections.Counter((e >> 24) & 31 for e in E); print('  b3lo5 values:', dict(lo5))
csz = [(off[i + 1] - off[i]) * 256 for i in range(n - 1)]; usz = [U[i + 1] - U[i] for i in range(n - 1)]
ratio = sum(usz) / max(1, sum(csz)); print('  compressed %.1f MB -> decoded %.1f MB, ratio %.2f' % (sum(csz) / 2**20, sum(usz) / 2**20, ratio))
by = collections.defaultdict(lambda: [0, 0, 0])
for i in range(n - 1):
    k = (E[i] >> 24) & 31; by[k][0] += 1; by[k][1] += csz[i]; by[k][2] += usz[i]
for k, (c, a, b) in sorted(by.items()): print('    lo5=%2d entries %6d  disk %8.1f MB  decoded %8.1f MB  ratio %.2f' % (k, c, a / 2**20, b / 2**20, b / max(1, a)))
b67 = [(e >> 48) for e in E[:-1]]
print('  b6-7 vs decoded size: corr-ish sample', [(b67[i], usz[i], csz[i]) for i in range(0, n - 1, max(1, n // 8))][:8])
