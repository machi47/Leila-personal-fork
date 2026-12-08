"""At the register-pressure peak of an RGA live-register report, name the instructions that defined each live VGPR."""
import re, collections, sys
L = open(sys.argv[1], errors='replace').read().splitlines()
rows = []
for l in L:
    p = l.split('|')
    if len(p) >= 4 and p[1].strip().isdigit():
        rows.append((int(p[1]), p[2], p[3].strip()))
peak = max(range(len(rows)), key=lambda i: rows[i][0])
print('peak line', peak, 'of', len(rows), 'live', rows[peak][0], rows[peak][2][:80])
live = [i for i, ch in enumerate(rows[peak][1]) if ch in ':^vx']
def dsts(ins):
    m = re.match(r'(\S+)\s+(v\[(\d+):(\d+)\]|v(\d+))', ins)
    if not m: return []
    if m.group(3): return list(range(int(m.group(3)), int(m.group(4)) + 1))
    return [int(m.group(5))]
kinds = collections.Counter(); ex = {}; dist = []
for r in live:
    for j in range(peak, -1, -1):
        if r < len(rows[j][1]) and rows[j][1][r] in '^x' and r in dsts(rows[j][2]):
            k = rows[j][2].split()[0]; kinds[k] += 1; ex.setdefault(k, (j, rows[j][2][:70])); dist.append(peak - j); break
    else:
        kinds['(entry or untracked)'] += 1
for k, n in kinds.most_common(15): print(n, k, ex.get(k))
dist.sort(); print('defined this many lines before peak: median', dist[len(dist)//2] if dist else 0, 'p90', dist[len(dist)*9//10] if dist else 0)
