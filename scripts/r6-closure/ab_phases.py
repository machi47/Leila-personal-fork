"""In-game A/B (LEILA_AB=seconds,SWITCH...): per-phase results of one bench session, joined with the bench's
per-frame CSV by present number. Phases before the world (menus, loading) are dropped.
usage: python -I ab_phases.py RUN_DIR [columns=frame_ms,card_idle_behind_ms,copyback_ms,prep_ms]"""
import collections, csv, re, statistics, sys

run = sys.argv[1]
cols = (sys.argv[2] if len(sys.argv) > 2 else 'frame_ms,card_idle_behind_ms,copyback_ms,prep_ms').split(',')
rows = list(csv.DictReader(open(run + '/frames.csv', encoding='utf-8', errors='replace')))
phases, start = [], 0
for line in open(run + '/stderr.log', encoding='utf-8', errors='replace'):
    line = re.sub(r'\x1b\[[0-9;]*m', '', line)
    m = re.search(r'A/B phase (\d+) bits (\d+) on \[([^\]]*)\]: (\d+) frames.*?(\d+) draws a frame; the next begins after frame (\d+)', line)
    if m:
        end = int(m[6])
        phases.append((int(m[1]), int(m[2]), m[3], start, end, int(m[5])))
        start = end
world = [p for p in phases if p[5] > 1000]  # draws a frame: the world, not menus
by = collections.defaultdict(lambda: collections.defaultdict(list))
for n, bits, on, a, b, draws in world[1:]:  # the first world phase holds the load's tail
    for r in rows:
        if a < int(r['present']) <= b:
            for c in cols:
                try: by[on or 'off'][c].append(float(r[c]))
                except (ValueError, KeyError): pass
print('%s: %d world phases of %d' % (run, len(world), len(phases)))
for on, d in by.items():
    print('[%s] %d frames: ' % (on, len(d[cols[0]])) + ', '.join('%s mean %.2f median %.2f' % (c, statistics.mean(v), statistics.median(v)) for c, v in d.items() if v))
