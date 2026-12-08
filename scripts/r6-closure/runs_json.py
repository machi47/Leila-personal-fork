"""Series logs -> machine-readable run summaries (fps, frame percentiles, per-title-frame host counters)."""
import sys, re, json, io
out = []
for log in sys.argv[2:]:
    raw = open(log, 'rb').read()
    text = raw.decode('utf-16') if raw[:2] in (b'\xff\xfe', b'\xfe\xff') else raw.decode('utf-8', 'replace')
    cur = None
    for l in text.splitlines():
        m = re.match(r'=== (\S+)', l)
        if m: cur = {'run': m.group(1), 'series': log.replace(chr(92), '/').split('/')[-1]}; out.append(cur); continue
        m = re.search(r'title FPS ([\d.]+).*mean ([\d.]+) p50 ([\d.]+) p95 ([\d.]+) p99 ([\d.]+)', l)
        if m and cur: cur.update(fps=float(m.group(1)), mean_ms=float(m.group(2)), p50_ms=float(m.group(3)), p95_ms=float(m.group(4)), p99_ms=float(m.group(5)))
        if 'per title frame:' in l and cur:
            cur['per_title_frame'] = {k: float(v) for k, v in re.findall(r'(\w+)=([\d.]+)', l)}
json.dump(out, open(sys.argv[1], 'w'), indent=1)
print(len(out), 'runs')
