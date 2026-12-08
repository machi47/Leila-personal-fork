"""Queue-level timing from a Radeon GPU Profiler capture (RDF v3): per-submission GPU start/end, busy, idle.

usage: rgp_queues.py FILE.rgp
"""
import struct, sys, collections
path = sys.argv[1]
f = open(path, 'rb')
magic, ver, _, dir_off, dir_size = struct.unpack('<8sIIQQ', f.read(32))
f.seek(dir_off); d = f.read(dir_size)
ents = []
for i in range(0, len(d) - 63, 64):
    e = d[i:i + 64]
    name = e[:16].split(b'\0')[0].decode('latin1')
    idx, v = struct.unpack('<II', e[16:24]); ho, hs, do, ds = struct.unpack('<qqqq', e[24:56])
    ents.append((name, idx, v, ho, hs, do, ds))
def chunks(name):
    for e in ents:
        if e[0] == name:
            f.seek(e[5]); yield f.read(e[6])
asic = next(chunks('AsicInfo'))
freq = struct.unpack('<Q', asic[24:32])[0]
queues = {}
for q in chunks('QueueInfo'):
    queues[len(queues)] = q[:48].hex()
recs = []
for b in chunks('QueueEvent'):
    kind, = struct.unpack('<I', b[16:20])
    cb, = struct.unpack('<Q', b[24:32])
    frame, = struct.unpack('<I', b[36:40])
    queue, = struct.unpack('<Q', b[8:16])
    cpu, t0, t1 = struct.unpack('<QQQ', b[48:72])
    recs.append((kind, queue, cb, frame, cpu, t0, t1))
print('timestamp frequency', freq, 'records', len(recs), collections.Counter(r[0] for r in recs))
print('queues', collections.Counter(hex(r[1]) for r in recs))
subs = [r for r in recs if r[0] == 0 and r[6] > r[5]]
if not subs:
    sys.exit()
for q in sorted(set(r[1] for r in subs)):
    s = sorted((r[5], r[6], r[3]) for r in subs if r[1] == q)
    span = (s[-1][1] - s[0][0]) / freq * 1e3
    busy = 0; idle = []; end = s[0][0]
    for a, b, _ in s:
        if a > end:
            idle.append((a - end) / freq * 1e3)
        busy += max(0, b - max(a, end)); end = max(end, b)
    busy_ms = busy / freq * 1e3
    frames = sorted(set(x[2] for x in s))
    durs = sorted(((b - a) / freq * 1e3) for a, b, _ in s)
    print(f'queue {q:#x}: {len(s)} submissions over {span:.1f} ms, frames {frames[0]}..{frames[-1]} ({len(frames)}), '
          f'busy {busy_ms:.1f} ms, idle {span - busy_ms:.1f} ms in {len(idle)} gaps (largest {max(idle or [0]):.2f} ms)')
    print('   submission durations ms: p50 %.3f p90 %.3f p99 %.3f max %.2f sum %.1f' % (
        durs[len(durs) // 2], durs[int(len(durs) * .9)], durs[int(len(durs) * .99)], durs[-1], sum(durs)))
    per = collections.defaultdict(float)
    for a, b, fr in s:
        per[fr] += (b - a) / freq * 1e3
    print('   per frame summed ms:', ' '.join('%d:%.1f' % (k, per[k]) for k in sorted(per)[:12]))
pres = sorted(r[4] for r in recs if r[0] == 3)
print('presents', len(pres))

# Starved or backlogged: GPU start minus CPU submit (clock calibration maps CPU ticks to GPU ticks).
cal = next(chunks('ClockCalibration'))
cpu_ref, gpu_ref = struct.unpack('<QQ', cal[8:24])
import ctypes
qpf = ctypes.c_int64(); ctypes.windll.kernel32.QueryPerformanceFrequency(ctypes.byref(qpf))
main = max(set(r[1] for r in subs), key=lambda q: sum(1 for r in subs if r[1] == q))
s = sorted((r[5], r[6], r[4]) for r in subs if r[1] == main)
lags = []
for t0, t1, cpu in s:
    gpu_of_cpu = gpu_ref + (cpu - cpu_ref) * freq / qpf.value
    lags.append((t0 - gpu_of_cpu) / freq * 1e3)
lags.sort()
n = len(lags)
print('GPU start after CPU submit, ms (main queue): p10 %.2f p50 %.2f p90 %.2f p99 %.2f; share starting within 0.05 ms of submit (GPU was waiting): %.0f%%' % (
    lags[n // 10], lags[n // 2], lags[n * 9 // 10], lags[n * 99 // 100], 100 * sum(1 for l in lags if l < 0.05) / n))

# Bubbles between consecutive submissions while work was already queued (the GPU had the next one).
gaps = []
end = s[0][1]
for (t0, t1, cpu), lag in zip(s[1:], lags[1:] if False else [None] * (len(s) - 1)):
    if t0 > end:
        gaps.append((t0 - end) / freq * 1e3)
    end = max(end, t1)
small = [g for g in gaps if g < 1.0]
print('gaps between submissions: %d; under 1 ms: %d summing %.1f ms (median %.3f ms); 1 ms or more: %d summing %.1f ms' % (
    len(gaps), len(small), sum(small), sorted(small)[len(small) // 2] if small else 0, len(gaps) - len(small), sum(g for g in gaps if g >= 1.0)))
