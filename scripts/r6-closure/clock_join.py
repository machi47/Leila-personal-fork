"""Clock samples (gpuclock.py) over a bench run's gameplay window.
usage: clock_join.py RUN_DIR CLOCK_CSV [skip_s=30] [window_s=60]
The sampler's t_s=0 is taken as the clock CSV's creation time; the run's frames.csv gives unix_us per frame."""
import csv, os, sys, statistics as st
run, clk = sys.argv[1], sys.argv[2]
skip = float(sys.argv[3]) if len(sys.argv) > 3 else 30.0
win = float(sys.argv[4]) if len(sys.argv) > 4 else 60.0
rows = list(csv.DictReader(open(os.path.join(run, 'frames.csv'), encoding='utf-8')))
def f(r, k):
    try: return float(r[k])
    except: return 0.0
world = next(f(r, 'unix_us') for r in rows if f(r, 'draws') >= 1500) / 1e6
t0 = os.stat(clk).st_ctime
lo, hi = world + skip, world + skip + win
cs = [r for r in csv.DictReader(open(clk)) if lo <= t0 + float(r['t_s']) < hi]
fr = [r for r in rows if lo <= f(r, 'unix_us') / 1e6 < hi]
print('window %.0f..%.0f s after world; %d clock samples, %d frames' % (skip, skip + win, len(cs), len(fr)))
for k in ('gfx_mhz', 'mem_mhz', 'gfx_activity_pct', 'power_w'):
    v = sorted(float(r[k]) for r in cs)
    if v: print('  %-17s p10 %6.0f  p50 %6.0f  p90 %6.0f  mean %6.0f' % (k, v[len(v)//10], v[len(v)//2], v[len(v)*9//10], st.mean(v)))
if fr:
    ms = sorted(f(r, 'frame_ms') for r in fr)
    print('  frames: fps %.2f p50 %.1f ms; card_lists %.1f ms, card_idle %.1f ms per frame' % (
        len(fr) / win, ms[len(ms)//2], st.mean(f(r, 'card_lists_ms') for r in fr), st.mean(f(r, 'card_idle_ms') for r in fr)))
