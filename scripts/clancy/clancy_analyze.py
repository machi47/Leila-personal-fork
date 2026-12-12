"""Summarize a Clancy reference run (clancy_bench.ps1): gameplay FPS and frame percentiles from CLANCY_METRICS,
memory columns, and the per-program card times of the last CLANCY_CARD_TIMES_CSV report.

usage: python -I clancy_analyze.py RUN_DIR [--from-s S | --world S] [--top N]
--world S: the 100 s window from S seconds after the world frame (compare runs with this: same scene time).
Window: from S seconds of the metrics clock (default: 100 s before the last row minus 5 s) to the last row minus 5 s,
the same length as analyze.py --gameplay's window (last cutscene skip + 30 s to the end - 5 s) in a 240 s world run.
"""
import csv, os, sys

run = sys.argv[1]
arg = lambda k, d: float(sys.argv[sys.argv.index(k) + 1]) if k in sys.argv else d
rows = list(csv.DictReader(open(os.path.join(run, 'metrics.csv'), newline='')))
f = lambda r, k: float(r[k]) if r.get(k) not in (None, '') else 0.0
world = next((f(r, 'time_ms') for r in rows if f(r, 'draws') >= 500), None)
end = f(rows[-1], 'time_ms') - 5000
lo = arg('--from-s', (end - 100000) / 1000) * 1000
if '--world' in sys.argv and world is not None:
    # Anchored to the metrics' own world frame (the first of 500+ draws), not to the run's end: the bench
    # script notices the world by polling, so run ends (and end-anchored windows) differ by ~6 s between runs.
    lo = world + arg('--world', 66) * 1000
    end = min(end, lo + 100000)
w = [r for r in rows if lo <= f(r, 'time_ms') < end]
heavy = sum(1 for r in w if f(r, 'draws') >= 500)
span = sum(f(r, 'frame_ms') for r in w) / 1000
ft = sorted(f(r, 'frame_ms') for r in w)
pct = lambda p: ft[min(len(ft) - 1, int(p * len(ft)))]
print('run %s  world(first 500-draw frame)@%.0fs  window %.0f-%.0fs  presents %d (%d of 500+ draws)' % (
    os.path.basename(run), (world or 0) / 1000, lo / 1000, end / 1000, len(w), heavy))
print('FPS %.2f  frame ms mean %.1f p50 %.1f p95 %.1f p99 %.1f  draws/frame %.0f' % (
    len(w) / span, 1000 * span / len(w), pct(.5), pct(.95), pct(.99), sum(f(r, 'draws') for r in w) / len(w)))
mem = ['ram_commit_mb', 'ram_working_set_mb', 'vram_used_mb', 'vram_budget_mb', 'shared_used_mb', 'card_raytracing_mb']
print('  memory (window mean): ' + '  '.join('%s=%.0f' % (k, sum(f(r, k) for r in w) / len(w)) for k in mem if k in rows[0]))
ct = os.path.join(run, 'card-times.csv')
if os.path.exists(ct):
    c = list(csv.DictReader(open(ct, newline='')))
    total = sum(float(r['ms_per_frame']) for r in c if not r['what'].startswith('between lists:') and not r['what'].startswith('layer: title'))
    progs = [r for r in c if r['what'].startswith(('compute ', 'draws:', 'mesh', 'rays', 'ray'))]
    print('  card-times.csv: %d entries, %.2f ms a frame in programs, %.2f ms "between lists" (top level)' % (
        len(c), sum(float(r['ms_per_frame']) for r in progs), sum(float(r['ms_per_frame']) for r in c if r['what'] == 'between lists')))
    for r in sorted(progs, key=lambda r: -float(r['ms_per_frame']))[:int(arg('--top', 25))]:
        print('    %7.3f ms  x%5.2f  %s' % (float(r['ms_per_frame']), float(r['stretches_per_frame']), r['what'][:110]))


# Card times over the window: the bench keeps each card-time report (every kind over the frames since the last
# one, ~5 s) as card-times/<metrics ms>.csv; the reports that end inside the window, weighted by the frames each
# covers, written to card-window.csv (same columns as card-times.csv).
snaps = os.path.join(run, 'card-times')
if '--world' in sys.argv and os.path.isdir(snaps):
    times = sorted(int(n[:-4]) for n in os.listdir(snaps) if n.endswith('.csv') and n[:-4].isdigit())
    stamps = [f(r, 'time_ms') for r in rows]
    import bisect
    acc, weight, used, prev = {}, 0.0, 0, None
    for t in times:
        if prev is not None and lo + 5000 <= t <= end + 5000:
            frames = bisect.bisect_right(stamps, t) - bisect.bisect_right(stamps, prev)
            if frames > 0:
                used += 1
                weight += frames
                for r in csv.reader(open(os.path.join(snaps, '%d.csv' % t), newline='')):
                    if len(r) >= 4 and r[0].replace('.', '', 1).isdigit():
                        a = acc.setdefault(r[3], [0.0, 0.0, 0.0])
                        a[0] += float(r[0]) * frames
                        a[1] += float(r[1]) * frames
                        a[2] = max(a[2], float(r[2]))
        prev = t
    if weight:
        out = sorted(((v[0] / weight, v[1] / weight, v[2], k) for k, v in acc.items()), reverse=True)
        with open(os.path.join(run, 'card-window.csv'), 'w', newline='') as o:
            wr = csv.writer(o)
            wr.writerow(['ms_per_frame', 'stretches_per_frame', 'longest_ms', 'what'])
            for m, st, lg, k in out:
                wr.writerow(['%.4f' % m, '%.2f' % st, '%.4f' % lg, k])
        print('card times over the window: %d reports, %.0f frames, %.3f ms a frame in all -> card-window.csv' % (
            used, weight, sum(x[0] for x in out)))
