"""In-game card time by title program (LEILA_CARD_METER_PIPELINES=1 report lines), averaged over the reports inside
the gameplay window, for one or two runs side by side.
usage: pipes_by_program.py RUN_A [RUN_B] [--from-s 170] [--kind program|pipeline]"""
import re, sys, os, datetime, collections
argv = sys.argv[1:]
opt = {argv[i]: argv[i + 1] for i in range(len(argv) - 1) if argv[i].startswith('--')}
args = [a for i, a in enumerate(argv) if not a.startswith('--') and not (i > 0 and argv[i - 1].startswith('--'))]
from_s = float(opt.get('--from-s', 170)); kind = opt.get('--kind', 'program')
TS = re.compile(r'^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z')
HEAD = re.compile(r'card pipelines over (\d+) frames .*?: ([\d.]+) ms a frame in ([\d.]+) bindings of (\d+) pipelines, ([\d.]+) draws')
ROW = {'program': re.compile(r'card program\s+([\d.]+) ms a frame,\s+([\d.]+) bindings\s+([\d.]+) draws/dispatches a frame, (\d+) pipelines: (.*)$'),
       'pipeline': re.compile(r'card pipeline\s+([\d.]+) ms a frame,\s+([\d.]+) bindings\s+([\d.]+) draws/dispatches a frame: (.*)$')}
def ts(line):
    m = TS.match(line); return datetime.datetime.fromisoformat(m.group(1)) if m else None
def load(run):
    lines = open(os.path.join(run, 'stderr.log'), encoding='utf-8', errors='replace').read().splitlines()
    t0 = next(ts(l) for l in lines if ts(l))
    reports = []; cur = None
    for l in lines:
        h = HEAD.search(l)
        if h:
            t = ts(l); cur = {'t': (t - t0).total_seconds(), 'total': float(h.group(2)), 'rows': {}}; reports.append(cur); continue
        m = ROW[kind].search(l)
        if m and cur is not None:
            name = m.group(5 if kind == 'program' else 4).strip()
            cur['rows'][name] = (float(m.group(1)), float(m.group(3)))
    win = [r for r in reports if r['t'] >= from_s] or reports[-2:]
    agg = collections.defaultdict(lambda: [0.0, 0.0])
    for r in win:
        for k, (ms, n) in r['rows'].items():
            agg[k][0] += ms / len(win); agg[k][1] += n / len(win)
    total = sum(r['total'] for r in win) / len(win)
    return total, dict(agg), len(win)
runs = [load(r) for r in args]
for r, (total, _, n) in zip(args, runs):
    print('%s: %d reports in window, %.2f ms a frame in timed pipelines' % (os.path.basename(r), n, total))
keys = sorted(set().union(*[set(x[1]) for x in runs]), key=lambda k: -runs[0][1].get(k, [0])[0])
print('%9s %9s %6s  %s' % tuple(['A ms', 'B ms' if len(runs) > 1 else '', 'A/B' if len(runs) > 1 else '', kind]))
for k in keys[:int(opt.get('--top', 60))]:
    a = runs[0][1].get(k, [0, 0]); b = runs[1][1].get(k, [0, 0]) if len(runs) > 1 else [0, 0]
    print('%9.2f %9.2f %6s  %s' % (a[0], b[0], ('%.2f' % (a[0] / b[0])) if b[0] > 0.02 else '-', k[:150]))
