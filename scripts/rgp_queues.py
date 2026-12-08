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
if freq == 0:
    raise ValueError('Capture has no valid GPU timestamp frequency')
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
    span = (max(b for _, b, _ in s) - s[0][0]) / freq * 1e3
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

# Do not map capture timestamps using this analysis computer's QPC frequency.
# The original r62 clock-calibration interpretation was withdrawn in R6-STATE.
# Queue timestamps support interval/gap analysis, but do not by themselves say
# whether a gap was CPU starvation or a dependency on a different GPU queue.
print('CPU-to-GPU submit latency: unavailable (capture clock mapping is not validated)')
main = max(set(r[1] for r in subs), key=lambda q: sum(1 for r in subs if r[1] == q))
s = sorted((r[5], r[6], r[4]) for r in subs if r[1] == main)

# Observed gaps between queue intervals; the causal wait is not known.
gaps = []
end = s[0][1]
for t0, t1, _ in s[1:]:
    if t0 > end:
        gaps.append((t0 - end) / freq * 1e3)
    end = max(end, t1)
small = [g for g in gaps if g < 1.0]
print('gaps between submissions: %d; under 1 ms: %d summing %.1f ms (median %.3f ms); 1 ms or more: %d summing %.1f ms' % (
    len(gaps), len(small), sum(small), sorted(small)[len(small) // 2] if small else 0, len(gaps) - len(small), sum(g for g in gaps if g >= 1.0)))
