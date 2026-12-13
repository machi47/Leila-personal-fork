"""The frame pass by pass: each program or pipeline in two runs' card-window.csv (clancy_analyze.py --world),
named from the title's program containers (entry-point names embedded in the saved .cdxil), with its card time
in both runs and the ratio. usage: python -I pass_map.py NATIVE_RUN OTHER_RUN SHADER_DIR OUT.csv [top=60]
With --gpa RUN SHADER_DIR OUT.csv [top] [TIMED_RUN]: the hardware counters of the frames clancy sampled
(CLANCY_GPA; RUN/gpa.csv or gpa-<set>.csv) by pass, per frame (summed over the frames sampled whole, then averaged),
joined to each pass's card time per frame from TIMED_RUN/card-window.csv (a timed run of the same build): bytes from
and to memory, the rate they moved at in the real frame, unit busy shares and cache hits (plain means of samples).
"""
import csv, os, re, sys
from collections import defaultdict

gpa_mode = sys.argv[1] == '--gpa'
if gpa_mode:
    gpa_run, shader_dir, out = sys.argv[2:5]
    top = int(sys.argv[5]) if len(sys.argv) > 5 else 60
    timed_run = sys.argv[6] if len(sys.argv) > 6 else None
else:
    native_run, other_run, shader_dir, out = sys.argv[1:5]
    top = int(sys.argv[5]) if len(sys.argv) > 5 else 60
NAME = re.compile(rb'\b((?:CS|PS|VS|MS|AS|GS|HS|DS)_[A-Za-z0-9_]{3,120})')
names = {}


def name_of(h, stage):
    if (h, stage) in names:
        return names[(h, stage)]
    found = ''
    p = os.path.join(shader_dir, f'{h}.{stage}.cdxil')
    if os.path.exists(p):
        data = open(p, 'rb').read()
        hits = [m.decode() for m in NAME.findall(data)]
        if hits:
            found = max(set(hits), key=hits.count)
    names[(h, stage)] = found
    return found


def label(what):
    parts = re.findall(r'(compute|vertex|pixel|mesh|amplification|hull|domain|geometry) ([0-9a-f]{16})', what)
    if not parts:
        return what
    named = [name_of(h, s) or f'{s} {h[:8]}' for s, h in parts]
    return ' + '.join(named)


def load(run):
    rows = csv.DictReader(open(os.path.join(run, 'card-window.csv'), encoding='utf-8'))
    return {r['what']: float(r['ms_per_frame']) for r in rows}


def kind(what):
    if what.startswith(('between lists', 'list start')) or 'read-backs' in what:
        return 'idle'
    if what.startswith('layer'):
        return 'layer'
    return 'draw' if what.startswith('draws') else 'compute' if what.startswith('compute') else 'other'


def gpa():
    """GPA counters by pass, per whole sampled frame, joined to card times."""
    import glob
    files = sorted(glob.glob(os.path.join(gpa_run, 'gpa-[0-9]*.csv'))) or [os.path.join(gpa_run, 'gpa.csv')]
    frames_whole = int(os.environ.get('GPA_FRAMES', '3'))
    per = defaultdict(lambda: defaultdict(list))  # what -> counter -> value per frame, one per file
    shares = ('Busy', 'Hit', 'Stalled', 'Pct')
    totals = {}
    for f in files:
        # Frame 0 is the trigger's present interval: the title recorded most of it before (lists began at marks after).
        rows = [r for r in csv.DictReader(open(f, encoding='utf-8')) if 1 <= int(r['frame']) < frames_whole]
        if not rows:
            continue
        counters = [k for k in rows[0] if k not in ('trigger', 'frame', 'sample', 'what')]
        nframes = len({(r['trigger'], r['frame']) for r in rows})
        sums, counts = defaultdict(lambda: defaultdict(float)), defaultdict(int)
        by_frame = defaultdict(float)
        for r in rows:
            counts[r['what']] += 1
            for c in counters:
                sums[r['what']][c] += float(r[c] or 0)
            for c in ('FetchSize', 'WriteSize', 'PcieBytes', 'LocalVidMemBytes'):
                if c in counters:
                    by_frame[(r['trigger'], r['frame'])] += float(r[c] or 0) / 2**20
            if 'GPUTime' in counters:
                by_frame[(r['trigger'], r['frame'])] += float(r['GPUTime'] or 0) / 1e6
        for k, d in sums.items():
            for c in counters:
                per[k][c].append(d[c] / counts[k] if c.endswith(shares) else d[c] / nframes)
            per[k]['samples'].append(counts[k] / nframes)
        totals[os.path.basename(f)] = (nframes, counters, sorted(by_frame.values()))
    for name, (n, counters, v) in totals.items():
        unit = 'MB' if set(counters) & {'FetchSize', 'WriteSize', 'PcieBytes', 'LocalVidMemBytes'} else 'ms' if 'GPUTime' in counters else ''
        print(f'{name}: {n} frames whole; counters {", ".join(counters)}' + (f'; a frame {", ".join(f"{x:.0f}" for x in v)} {unit}' if unit else ''))
    per = {k: {c: sum(v) / len(v) for c, v in e.items()} for k, e in per.items()}
    card = {}
    if timed_run:
        card = {r['what']: float(r['ms_per_frame']) for r in csv.DictReader(open(os.path.join(timed_run, 'card-window.csv'), encoding='utf-8'))}
    # GPA's FetchSize and WriteSize are bytes.
    mb = lambda e: (e.get('FetchSize', 0) + e.get('WriteSize', 0)) / 2**20
    table = sorted(per.items(), key=lambda x: -mb(x[1]))
    cols = sorted({c for _, e in table for c in e})
    with open(out, 'w', encoding='utf-8', newline='\n') as f:
        w = csv.writer(f, lineterminator='\n')
        w.writerow(['mb', 'card_ms', 'gb_s', 'kind', 'name'] + cols + ['what'])
        for k, e in table:
            ms = card.get(k, 0)
            w.writerow([f'{mb(e):.2f}', f'{ms:.4f}', f'{mb(e) / 1024 / (ms / 1e3):.1f}' if ms > 0 else '', kind(k), label(k)]
                       + [f'{e.get(c, 0):.4g}' for c in cols] + [k])
    MB = lambda e, c: e.get(c, 0) / 2**20
    joined = sum(card.get(k, 0) for k, _ in table)
    print(f'{len(table)} passes; card time joined {joined:.2f} ms. A frame, MB: ' + ', '.join(
        f'{c} {sum(MB(e, c) for _, e in table):.0f}' for c in ('FetchSize', 'WriteSize', 'LocalVidMemBytes', 'PcieBytes')))
    # By pass size (card ms a frame in TIMED_RUN): where the bytes over PCIe go.
    if card:
        for lo, hi in ((0, .01), (.01, .03), (.03, .1), (.1, .3), (.3, 99)):
            sel = [(k, e) for k, e in table if lo <= card.get(k, -1) < hi]
            print(f'  passes {lo * 1e3:4.0f}-{hi * 1e3:5.0f} us: {len(sel):4d}, card {sum(card[k] for k, _ in sel):5.2f} ms, ' + ', '.join(
                f'{c} {sum(MB(e, c) for _, e in sel):6.0f}' for c in ('FetchSize', 'WriteSize', 'LocalVidMemBytes', 'PcieBytes')) + ' MB')
    hdr = ('fetch', 'write', 'vram', 'pcie', 'ms', 'GB/s', 'mem%', 'stal', 'tex%', 'cs%', 'ps%', 'K$%', 'L0%', 'L2%', 'gpams')
    print(' '.join(f'{h:>6}' for h in hdr) + '  name')
    for k, e in sorted(table, key=lambda x: -card.get(x[0], 0))[:top]:
        ms = card.get(k, 0)
        g = lambda c: e.get(c, 0)
        vals = (MB(e, 'FetchSize'), MB(e, 'WriteSize'), MB(e, 'LocalVidMemBytes'), MB(e, 'PcieBytes'), ms,
                mb(e) / 1024 / (ms / 1e3) if ms else 0, g('MemUnitBusy'), g('MemUnitStalled'), g('TexUnitBusy'), g('CSBusy'),
                g('PSBusy'), g('ScalarCacheHit'), g('L0CacheHit'), g('L2CacheHit'), g('GPUTime') / 1e6)
        print(' '.join(f'{v:6.1f}' if i not in (4, 14) else f'{v:6.3f}' for i, v in enumerate(vals)) + f'  {kind(k):7s} {label(k)[:60]}')


if gpa_mode:
    gpa()
    sys.exit(0)
a, b = load(native_run), load(other_run)
rows = []
for what, ms in a.items():
    if kind(what) == 'idle' and what != 'between lists' and not what.startswith('list start') and 'read-backs' not in what:
        continue
    o = b.get(what, 0.0)
    rows.append((ms, o, ms / o if o > 0.003 else 0.0, kind(what), label(what), what))
rows.sort(key=lambda r: -r[0])
with open(out, 'w', encoding='utf-8', newline='\n') as f:
    w = csv.writer(f, lineterminator='\n')
    w.writerow(['native_ms', 'other_ms', 'ratio', 'kind', 'name', 'what'])
    for r in rows:
        w.writerow([f'{r[0]:.4f}', f'{r[1]:.4f}', f'{r[2]:.2f}', r[3], r[4], r[5]])
total = sum(r[0] for r in rows)
print(f'{len(rows)} entries, {total:.2f} ms a frame native; named {sum(1 for r in rows if r[4] != r[5])}')
for r in rows[:top]:
    print(f'{r[0]:7.3f} {r[1]:7.3f}  x{r[2]:4.2f}  {r[3]:7s} {r[4][:95]}')
