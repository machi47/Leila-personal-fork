"""Unattended menu driver for a bench run.

Phase 1: press Enter every 4 s (account picker, title menus) until heavy rendering shows up:
         at least 10 of the last 30 frame rows with >= 200 draws (rows alternate with 0-draw rows,
         so consecutive streaks are never seen).
Phase 2: wait 20 s into the cutscene, hold Space 3 s once (skip), then write nothing ever again.
Every action is logged with the frame clock so runs can be compared.
"""
import os, sys, time

run = sys.argv[1]
keys, frames = os.path.join(run, 'keys.txt'), os.path.join(run, 'frames.csv')
log = open(os.path.join(run, 'drive.log'), 'a', buffering=1)


def say(msg):
    log.write('%.1f %s\n' % (time.time(), msg))


def heavy():
    if not os.path.exists(frames):
        return False
    with open(frames, 'rb') as fh:
        fh.seek(0, 2)
        fh.seek(max(0, fh.tell() - 200_000))
        tail = fh.read().decode('utf-8', 'replace').splitlines()[1:]
        fh.seek(0)
        head = fh.readline().decode().strip().split(',')
    if 'draws' not in head:
        return False
    i = head.index('draws')
    n = 0
    for line in tail[-30:]:
        parts = line.split(',')
        try:
            n += float(parts[i]) >= 200
        except (IndexError, ValueError):
            pass
    return n >= 10


def press(spec):
    with open(keys, 'a') as k:
        k.write(spec + '\n')
    say('press ' + spec)


deadline = time.time() + 900
while time.time() < deadline and not heavy():
    if os.path.exists(keys):
        press('Enter 0.25')
    time.sleep(4)
say('heavy rendering seen' if heavy() else 'gave up waiting for heavy rendering')
# Three skippable cutscenes in this save's opening: hold Space at fixed offsets so every run skips
# them identically; analysis windows start 30 s after the last press.
time.sleep(float(os.environ.get('DRIVE_FIRST_SKIP_S', '20')))
for _ in range(8):
    press('Space 3.0')
    time.sleep(12)
say('input finished')
