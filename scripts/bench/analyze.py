"""Summarize a Leila bench run: steady-window title FPS, frame percentiles and engine wait breakdown.

usage: python analyze.py RUN_DIR [--skip-s 60] [--window-s 60]
The window starts SKIP seconds after the first heavy world frame (draws >= 1500) and spans WINDOW seconds.
"""
import csv, os, re, sys, statistics as st

def arg(name, default):
    if name in sys.argv:
        return float(sys.argv[sys.argv.index(name) + 1])
    return default

run = sys.argv[1]
skip, window = arg('--skip-s', 60), arg('--window-s', 60)
rows = []
with open(os.path.join(run, 'frames.csv'), newline='') as fh:
    for r in csv.DictReader(fh):
        rows.append(r)
def n(r, k):
    try:
        return float(r[k])
    except Exception:
        return 0.0
world = next((n(r, 'elapsed_ms') for r in rows if n(r, 'draws') >= 1500), None)
if world is None:
    print('no world frames'); sys.exit(1)
lo, hi = world + skip * 1000, world + (skip + window) * 1000
# Gameplay anchor: the driver's cutscene skip (drive.log, wall clock) relative to the engine start (pid.txt).
dl, pid = os.path.join(run, 'drive.log'), os.path.join(run, 'pid.txt')
if '--gameplay' in sys.argv and os.path.exists(dl):
    t = [float(l.split()[0]) for l in open(dl) if 'press Space' in l]
    if t:
        lo = (t[-1] - os.path.getmtime(pid)) * 1000 + 30000
        hi = n(rows[-1], 'elapsed_ms') - 5000
w = [r for r in rows if lo <= n(r, 'elapsed_ms') < hi]
if not w:
    print('window empty; world at %.1f s, last row %.1f s' % (world / 1000, n(rows[-1], 'elapsed_ms') / 1000)); sys.exit(1)
span = (n(w[-1], 'elapsed_ms') - n(w[0], 'elapsed_ms') + n(w[0], 'frame_ms')) / 1000
tp = sum(n(r, 'title_presents') for r in w) or 1
ti = sorted(n(r, 'title_interval_ms') / max(n(r, 'title_presents'), 1) for r in w if n(r, 'title_presents') > 0)
pct = lambda p: ti[min(len(ti) - 1, int(p * len(ti)))]
print('run %s  world@%.0fs  window %.0f-%.0fs  rows %d' % (os.path.basename(run), world / 1000, lo / 1000, hi / 1000, len(w)))
print('title FPS %.2f  host FPS %.2f  frame ms mean %.1f p50 %.1f p95 %.1f p99 %.1f' % (
    tp / span, len(w) / span, 1000 * span / tp, pct(.5), pct(.95), pct(.99)))
cols = ['card_lists_ms', 'card_idle_ms', 'waited_card_ms', 'copyback_ms', 'copyback_mb', 'prep_ms',
        'submit_before_prep_ms', 'title_in_present_ms', 'copies_ms', 'draws', 'dispatches', 'card_lists', 'dropped',
        'pipe_made', 'pipe_wait_ms']
print('  per title frame: ' + '  '.join('%s=%.2f' % (c, sum(n(r, c) for r in w) / tp) for c in cols))
# engine per-second report lines inside the window (by wall clock order, approximate: last third of log lines)
log = os.path.join(run, 'stderr.log')
if os.path.exists(log):
    pats = {
        'relay': re.compile(r'the relay per frame .*?: ([\d.]+) flights landed in ([\d.]+) landings.*?waited ([\d.]+) ms for the card with nothing to land and ([\d.]+) ms for fetches.*?was ([\d.]+) ms landing'),
        'settles': re.compile(r'submissions sent ahead per frame: ([\d.]+) in ([\d.]+) settles .*?([\d.]+) ms waiting for the card'),
        'most': re.compile(r'lists in the air ([\d.]+), bottom-of-pipe writes [\d.]+, a blocking fence wait [\d.]+, a reason'),
        'async': re.compile(r'that thread worked ([\d.]+) ms.*?threads of the title waited [\d.]+ ms for room in the line, ([\d.]+) ms at presents'),
        'clock': re.compile(r"the card's clock per frame: nothing of ours queued ([\d.]+) ms \(the card about (\d+)% busy.*?stood waiting for the card ([\d.]+) ms"),
        'meter': re.compile(r"card meter.*?: ([\d.]+) ms in the title's (\d+) lists"),
        'prep': re.compile(r'preparing per frame, the submitting thread: ([\d.]+) ms in its submissions.*?ahead of these ([\d.]+) waiting for the submission lock.*?after the sending ([\d.]+)'),
        'capture': re.compile(r'pieces captured by the compares per frame .*?: ([\d.]+) merged without a fetch, ([\d.]+) MB'),
        'thin': re.compile(r'LEILA_THIN\): (\d+) in ([\d.]+) ms'),
    }
    found = {k: [] for k in pats}
    for line in open(log, encoding='utf-8', errors='replace'):
        for k, p in pats.items():
            m = p.search(line)
            if m:
                found[k].append(tuple(float(x) for x in m.groups()))
    for k, vals in found.items():
        if not vals:
            continue
        tail = vals[-max(1, len(vals) // 3):]  # steady part of the run
        avg = [st.mean(v[i] for v in tail) for i in range(len(tail[0]))]
        print('  %-8s %s' % (k, ' '.join('%.2f' % a for a in avg)))
