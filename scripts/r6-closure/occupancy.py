"""Time-weighted occupancy: console RDNA2 original vs translated RDNA3 (gfx1100). Lanes in flight per SIMD:
RDNA2 1024 wave32-VGPR file, RDNA3 (Navi31) 1536; both capped at 16 waves/SIMD (wave32). VGPRs allocated in
blocks of 8 (RDNA2 wave64: two wave32 halves share count). Scratch use flagged separately."""
import csv, sys
def lanes(v, file):
    v = max(8, -(-v // 8) * 8)
    return min(16, file // v) * 32
rows = [r for r in csv.DictReader(open(sys.argv[1])) if r['t_vgprs'] and r['o_vgprs']]
T = sum(float(r['ms']) for r in rows)
acc = {'ratio': 0, 'o': 0, 't': 0, 'scratch_ms': 0, 'worse_ms': 0}
worst = []
for r in rows:
    ms = float(r['ms']); o = lanes(int(r['o_vgprs']), 1024); t = lanes(int(r['t_vgprs']), 1536)
    acc['o'] += ms * o; acc['t'] += ms * t; acc['ratio'] += ms * t / o
    if int(r['t_scratch'] or 0) > 0: acc['scratch_ms'] += ms
    if t < o: acc['worse_ms'] += ms
    worst.append((ms * (1 - t / o), r['name'], r['o_vgprs'], r['t_vgprs'], o, t, r['t_scratch'], ms))
print('%s: %d shaders, %.1f ms metered' % (sys.argv[1], len(rows), T))
print('time-weighted lanes in flight/SIMD: console %.0f, translated %.0f; mean ratio %.2f' % (acc['o'] / T, acc['t'] / T, acc['ratio'] / T))
print('ms in shaders with fewer lanes than console: %.1f (%.0f%%); ms in shaders with scratch spills: %.1f' % (acc['worse_ms'], 100 * acc['worse_ms'] / T, acc['scratch_ms']))
for w in sorted(worst, reverse=True)[:12]:
    print('  loss %.2f  %-45s console v%-4s translated v%-4s lanes %3d -> %3d scratch %-5s ms %.2f' % w)
