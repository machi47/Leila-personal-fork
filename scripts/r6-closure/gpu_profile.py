"""Named GPU profile from the card meter's last per-pipeline block: totals by kind and family (meter-serialized)."""
import re, sys, collections
text = open(sys.argv[1], encoding='utf-8', errors='replace').read().splitlines()
last = max(i for i, l in enumerate(text) if 'card pipelines over' in l)
head = text[last]
rows = []
for l in text[last + 1:]:
    m = re.search(r'card pipeline\s+([\d.]+) ms a frame,\s+([\d.]+) bindings\s+([\d.]+) draws/dispatches a frame: (.*?) \[(\w+) ([0-9a-f]{16})', l)
    if not m:
        if rows: break
        continue
    rows.append((float(m.group(1)), float(m.group(3)), m.group(4), m.group(5)))
print(re.sub(r'^.*Z\s+', '', head)[:200])
T = sum(r[0] for r in rows); print('pipelines listed %d, %.1f ms' % (len(rows), T))
kind = collections.Counter()
fam = collections.Counter(); famn = collections.Counter()
def family(name):
    n = name.split(' + ')[0]
    n = re.sub(r'^(CS|PS|VS|MS|MSNC|GS)_', '', n)
    return re.split(r'_|(?<=[a-z0-9])(?=[A-Z])', n)[0]
for ms, calls, name, k in rows:
    kind[k] += ms; fam[family(name)] += ms; famn[family(name)] += 1
print('by first stage:', {k: round(v, 1) for k, v in kind.most_common()})
print('top families (ms, pipelines):')
for f, v in fam.most_common(30): print('  %6.2f ms %4d  %s' % (v, famn[f], f))
print('top pipelines:')
for ms, calls, name, k in sorted(rows, reverse=True)[:25]: print('  %5.2f ms %6.1f calls  %-8s %s' % (ms, calls, k, name[:90]))
