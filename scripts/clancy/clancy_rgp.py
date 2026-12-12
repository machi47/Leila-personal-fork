"""Capture one Radeon GPU Profiler frame of a Clancy bench run in the world.
usage: python -I clancy_rgp.py RUN_DIR OUT.rgp [extra_s=60] [--counters]
Start BEFORE clancy_bench.ps1 launches clancy.exe (the developer service must see the
process start). Waits for "world at" in RUN_DIR/bench.log, then extra_s more seconds,
then asks for one capture.
"""
import os, subprocess, sys, time, threading

RDP = r'D:\Dev\tools\rdts\RadeonDeveloperToolSuite-2026-10-02-1872\RadeonDeveloperPanelCLI.exe'
run, out = sys.argv[1], sys.argv[2]
extra = float(sys.argv[3]) if len(sys.argv) > 3 and not sys.argv[3].startswith('--') else 60.0
os.makedirs(os.path.dirname(out), exist_ok=True)
log = open(out + '.log', 'a', buffering=1, newline='\n')
args = [RDP, '-m', 'profiling', '-p', 'clancy', '-o', out,
        '--rgp-capture-mode', 'frame', '--rgp-sqtt-buffer-size', 'high']
if '--counters' in sys.argv:
    args.append('--rgp-counter-collection')
p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                     stderr=subprocess.STDOUT, text=True, bufsize=1)


def pump():
    for line in p.stdout:
        log.write('%.1f %s' % (time.time(), line))


threading.Thread(target=pump, daemon=True).start()


def in_world():
    b = os.path.join(run, 'bench.log')
    if not os.path.exists(b):
        return False
    with open(b, encoding='utf-8', errors='replace') as fh:
        return any(l.startswith('world at') for l in fh)


deadline = time.time() + 2400
while not in_world() and time.time() < deadline:
    time.sleep(2)
log.write('%.1f world\n' % time.time())
time.sleep(extra)
p.stdin.write('c\n')
p.stdin.flush()
log.write('%.1f capture asked\n' % time.time())
time.sleep(90)
p.stdin.write('q\n')
p.stdin.flush()
try:
    p.wait(60)
except subprocess.TimeoutExpired:
    p.kill()
log.write('%.1f done exists=%s\n' % (time.time(), os.path.exists(out)))
