"""The card's sensors (gpuclock.py, RUN_DIR/gpu.csv) over a Clancy bench run's measured window, the one
clancy_analyze.py --world S uses: S..S+100 s after the bench saw the world. Times: the run's env.txt is written
when the bench starts; bench.log says "world at X s"; gpu.csv's t_s counts from that file's creation.
usage: python -I sensors_window.py RUN_DIR [S=66]"""
import csv, os, re, statistics as st, sys

run = sys.argv[1]
s = float(sys.argv[2]) if len(sys.argv) > 2 else 66.0
started = os.stat(os.path.join(run, 'env.txt')).st_ctime
m = re.search(r'world at (\d+) s', open(os.path.join(run, 'bench.log'), encoding='utf-8').read())
world = started + float(m.group(1))
clk = os.path.join(run, 'gpu.csv')
t0 = os.stat(clk).st_ctime
lo, hi = world + s, world + s + 100
rows = [r for r in csv.DictReader(open(clk, encoding='utf-8')) if lo <= t0 + float(r['t_s']) < hi]
print(f'{len(rows)} samples in the window ({lo - t0:.0f}-{hi - t0:.0f} s of the sampler)')
for k, unit in (('gfx_mhz', 'MHz'), ('mem_mhz', 'MHz'), ('gfx_activity_pct', '%'), ('power_w', 'W'), ('pct52', '%')):
    v = sorted(float(r[k]) for r in rows)
    if not v:
        continue
    q = lambda p: v[min(len(v) - 1, int(p * len(v)))]
    print(f'  {k:17s} mean {st.mean(v):7.1f} {unit:3s}  p5 {q(.05):7.1f}  p50 {q(.5):7.1f}  p95 {q(.95):7.1f}  max {v[-1]:7.1f}')
