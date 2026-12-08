"""Aggregate replay hardware counters (GPA, one row per timed command) into a per-pipeline memory/occupancy table.

usage: replay_counters.py COUNTERS.csv [top]
Columns expected (whatever subset was enabled): GPUTime (ns), FetchSize/WriteSize/LocalVidMemBytes (bytes),
L0/L1/L2CacheHit, MemUnitBusy, MemUnitStalled, WaveOccupancyPct, CSLimitedByVgpr (percent).
Per pipeline: GPU time, bytes moved to/from video memory, effective bandwidth vs the 7900 XT's 800 GB/s, and
GPU-time-weighted percentages. Classification is a screen, not proof: dram-bound >= 60 % of peak; stalled when the
memory unit is stalled >= 40 % of its time while bandwidth is low.
"""
import csv, sys, collections

PEAK = 800e9


def main():
    path = sys.argv[1]
    top = int(sys.argv[2]) if len(sys.argv) > 2 else 40
    rows = list(csv.DictReader(open(path, encoding='utf-8')))
    if not rows:
        print('no rows'); return
    cols = [c for c in rows[0] if c not in ('sample', 'kind', 'what')]
    pct = [c for c in cols if c.endswith('Hit') or c.endswith('Busy') or c.endswith('Stalled') or c.endswith('Pct') or c.startswith('CSLimited')]
    sums = [c for c in cols if c not in pct]
    g = collections.defaultdict(lambda: collections.defaultdict(float))
    kinds = collections.defaultdict(lambda: collections.defaultdict(float))
    for r in rows:
        what = r['what'] or r['kind']
        t = float(r.get('GPUTime') or 0)
        for key, table in ((what, g), (r['kind'], kinds)):
            e = table[key]
            e['n'] += 1
            for c in sums:
                e[c] += float(r[c] or 0)
            for c in pct:
                e[c + '*t'] += float(r[c] or 0) * t
    def line(name, e):
        t = e.get('GPUTime', 0)
        ms = t / 1e6
        moved = e.get('FetchSize', 0) + e.get('WriteSize', 0)
        bw = moved / (t / 1e9) if t else 0
        w = lambda c: e.get(c + '*t', 0) / t if t else 0
        cls = ''
        if bw >= 0.6 * PEAK:
            cls = 'dram-bound'
        elif w('MemUnitStalled') >= 40:
            cls = 'mem-stalled'
        elif w('MemUnitBusy') >= 60:
            cls = 'mem-busy'
        elif w('WaveOccupancyPct') and w('WaveOccupancyPct') < 30:
            cls = 'low-occupancy'
        return '%7.3f ms %5d  %7.1f MB  %5.0f GB/s %3.0f%%pk  L0 %3.0f L1 %3.0f L2 %3.0f  mem busy %3.0f stall %3.0f  occ %3.0f vgpr-lim %3.0f  %-13s %s' % (
            ms, e['n'], moved / 1e6, bw / 1e9, 100 * bw / PEAK, w('L0CacheHit'), w('L1CacheHit'), w('L2CacheHit'),
            w('MemUnitBusy'), w('MemUnitStalled'), w('WaveOccupancyPct'), w('CSLimitedByVgpr'), cls, name[:70])
    total = sum(e.get('GPUTime', 0) for e in kinds.values())
    print('%d samples; summed GPU time %.2f ms (serialised per sample by GPA)' % (len(rows), total / 1e6))
    print('\nby kind:')
    for k, e in sorted(kinds.items(), key=lambda kv: -kv[1].get('GPUTime', 0)):
        print('  ' + line(k, e))
    print('\nby pipeline / resource (top %d):' % top)
    for k, e in sorted(g.items(), key=lambda kv: -kv[1].get('GPUTime', 0))[:top]:
        print('  ' + line(k, e))
    agg = collections.defaultdict(float)
    for k, e in g.items():
        agg[line(k, e).split()[-2] if False else ''] += 0
    cls_t = collections.defaultdict(float)
    for k, e in g.items():
        l = line(k, e)
        for c in ('dram-bound', 'mem-stalled', 'mem-busy', 'low-occupancy'):
            if c in l:
                cls_t[c] += e.get('GPUTime', 0); break
        else:
            cls_t['other'] += e.get('GPUTime', 0)
    print('\nGPU time by screen class:')
    for c, t in sorted(cls_t.items(), key=lambda kv: -kv[1]):
        print('  %-14s %6.2f ms  %4.1f%%' % (c, t / 1e6, 100 * t / max(total, 1)))


if __name__ == '__main__':
    main()
