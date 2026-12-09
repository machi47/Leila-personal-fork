"""Frame atlas: derived, non-proprietary tables of one GTA VI frame on our runtime, for external review.

usage: python -I frame_atlas.py OUT_DIR EVIDENCE_DIR FLOW_TXT DETAILED_TXT NATIVE_STDERR P1440_STDERR

  EVIDENCE_DIR  leila replay CAPTURE --export-evidence DIR   (commands.jsonl)
  FLOW_TXT      leila replay CAPTURE --flow 0..9999          (bindings of every dispatch)
  DETAILED_TXT  leila replay CAPTURE --shaders S --timing detailed --top 4000 --loops 3
  *_STDERR      game runs with LEILA_CARD_METER_PIPELINES=1 (native and 1440p), last full report used

Writes commands.csv, lists.csv, dispatches.csv, resources.csv, pipelines_replay.csv, programs_metered.csv.
No shader code, texture or buffer contents are read or written.
"""
import collections, csv, json, os, re, sys

out, evidence, flow_txt, detailed_txt, native_log, low_log = sys.argv[1:7]
os.makedirs(out, exist_ok=True)


def write(name, header, rows):
    with open(os.path.join(out, name), 'w', newline='', encoding='utf-8') as f:
        w = csv.writer(f)
        w.writerow(header)
        w.writerows(rows)
    print(name, len(rows))


# commands.csv and lists.csv from the capture's commands
commands, lists = [], collections.OrderedDict()
for line in open(os.path.join(evidence, 'commands.jsonl'), encoding='utf-8'):
    d = json.loads(line)
    (op, args), = d['operation'].items()
    args = args if isinstance(args, dict) else {}
    commands.append((d['list'], d['command'], op, json.dumps(args, separators=(',', ':'))))
    s = lists.setdefault(d['list'], collections.Counter())
    s[op] += 1
write('commands.csv', ['list', 'command', 'op', 'args'], commands)
ops = sorted({op for c in lists.values() for op in c})
write('lists.csv', ['list', 'commands'] + ops, [[l, sum(c.values())] + [c.get(o, 0) for o in ops] for l, c in lists.items()])

# dispatches.csv and resources.csv from the flow listing (bound descriptors at each dispatch)
resources, dispatches = {}, []
cur = None
res_re = re.compile(r"#(\d+) '([^']*)' (?:buffer (0x[0-9a-f]+)|(\d+)x(\d+)x(\d+) m(\d+) f(\d+))")
slot_re = re.compile(r"^\s+\[(\d+)\]\+(\d+) slot (\d+): (\w+)(?: f(\d+))?(?: first (\d+) count (\d+))?")
for line in open(flow_txt, encoding='utf-8', errors='replace'):
    m = re.match(r'^(\d+):(\d+) (Dispatch\w*) \{ groups: \[(\d+), (\d+), (\d+)\] \} pso (\d+) (.*)$', line)
    if m:
        cur = {'list': int(m[1]), 'command': int(m[2]), 'op': m[3], 'groups': 'x'.join(m.group(4, 5, 6)),
               'pso': int(m[7]), 'pipeline': m[8].strip(), 'uav': set(), 'srv': set(), 'cbv': set()}
        dispatches.append(cur)
        continue
    if cur is None:
        continue
    s = slot_re.match(line)
    r = res_re.search(line)
    if r:
        rid = int(r[1])
        if r[3]:
            resources.setdefault(rid, (rid, r[2], 'buffer', int(r[3], 16), '', '', '', ''))
        else:
            resources.setdefault(rid, (rid, r[2], 'texture', '', r[4], r[5], r[6], r[8]))
        kind = s[4] if s else ('cbv' if ' cbv ' in line else 'uav' if ' uav ' in line else 'srv' if ' srv ' in line else '')
        if kind in ('uav', 'srv', 'cbv'):
            cur[kind].add(rid)
write('dispatches.csv', ['list', 'command', 'op', 'groups', 'pso', 'pipeline', 'uav_resources', 'srv_resources', 'cbv_resources'],
      [[d['list'], d['command'], d['op'], d['groups'], d['pso'], d['pipeline'],
        ' '.join(map(str, sorted(d['uav']))), ' '.join(map(str, sorted(d['srv']))), ' '.join(map(str, sorted(d['cbv'])))]
       for d in dispatches])
write('resources.csv', ['id', 'label', 'kind', 'buffer_bytes', 'width', 'height', 'depth_or_layers', 'format'],
      sorted(resources.values()))

# pipelines_replay.csv from the detailed replay
rows, section = [], None
for line in open(detailed_txt, encoding='utf-8', errors='replace'):
    if 'costliest pipelines' in line:
        section = 'p'
        continue
    if section == 'p':
        m = re.match(r'^\s+([\d.]+)\s+(\d+)\s+(.*)$', line)
        if not m:
            section = None
            continue
        rows.append((float(m[1]), int(m[2]), m[3].strip()))
write('pipelines_replay.csv', ['ms_per_frame_1440p_detailed', 'commands', 'pipeline'], rows)


# programs_metered.csv from the card meter's last full report of each run
def last_report(path):
    groups = collections.OrderedDict()
    pat = re.compile(r'^(\S+)Z\s+INFO leila_gpu::cardmeter:\s+card program\s+([\d.]+) ms a frame,\s+([\d.]+) bindings\s+([\d.]+) draws/dispatches a frame, (\d+) pipelines?: (.*)$')
    for line in open(path, encoding='utf-8', errors='replace'):
        m = pat.match(line)
        if m:
            groups.setdefault(m[1][:19], []).append((float(m[2]), float(m[3]), float(m[4]), int(m[5]), m[6].strip()))
    full = [g for g in groups.values() if len(g) >= 100]
    return {r[4]: r for r in (full[-1] if full else [])}


native, low = last_report(native_log), last_report(low_log)
rows = []
for name in set(native) | set(low):
    n, l = native.get(name), low.get(name)
    nm, lm = (n[0] if n else 0.0), (l[0] if l else 0.0)
    rows.append((round(nm, 3), round(lm, 3), round(nm / lm, 2) if lm > 0.02 else '', n[2] if n else (l[2] if l else ''),
                 n[1] if n else (l[1] if l else ''), name))
rows.sort(reverse=True)
write('programs_metered.csv', ['native_ms_metered', 'p1440_ms_metered', 'growth', 'draws_dispatches_per_frame', 'bindings_per_frame', 'program'], rows)
