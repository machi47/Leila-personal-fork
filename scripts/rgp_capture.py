"""Capture one Radeon GPU Profiler frame of a bench run in gameplay.

usage: rgp_capture.py RUN_DIR OUT.rgp [extra_s=60] [--counters]
Start BEFORE the bench launches leila.exe (the developer service must see the process start).
Waits for heavy rendering in RUN_DIR/frames.csv, then `extra_s` more seconds, then triggers one capture.
"""
import os, subprocess, sys, time, threading

RDP = r'D:\Dev\tools\rdts\RadeonDeveloperToolSuite-2026-10-02-1872\RadeonDeveloperPanelCLI.exe'
run, out = sys.argv[1], sys.argv[2]
extra = float(sys.argv[3]) if len(sys.argv) > 3 and not sys.argv[3].startswith('--') else 60.0
counters = '--counters' in sys.argv
os.makedirs(os.path.dirname(out), exist_ok=True)
log = open(out + '.log', 'a', buffering=1)
args = [RDP, '-m', 'profiling', '-p', 'leila', '-o', out, '--rgp-capture-mode', 'frame', '--rgp-sqtt-buffer-size', 'high']
if counters:
    args.append('--rgp-counter-collection')
p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, bufsize=1)


def pump():
    for line in p.stdout:
        log.write('%.1f %s' % (time.time(), line))


threading.Thread(target=pump, daemon=True).start()


def heavy():
    frames = os.path.join(run, 'frames.csv')
    if not os.path.exists(frames):
        return False
    with open(frames, 'rb') as fh:
        head = fh.readline().decode().strip().split(',')
        fh.seek(0, 2)
        fh.seek(max(0, fh.tell() - 200_000))
        tail = fh.read().decode('utf-8', 'replace').splitlines()[1:]
    if 'draws' not in head:
        return False
    i = head.index('draws')
    n = 0
    for line in tail[-30:]:
        try:
            n += float(line.split(',')[i]) >= 2000
        except (IndexError, ValueError):
            pass
    return n >= 20


deadline = time.time() + 1800
while not heavy() and time.time() < deadline:
    time.sleep(2)
log.write('%.1f heavy\n' % time.time())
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
