import csv, sys, collections
dec = collections.Counter(); req = collections.Counter()
for line in open(sys.argv[1], encoding='utf-8', errors='replace'):
    p = line.split('\t')
    if p[0] == 'R' and len(p) >= 13: s = int(p[11]) // 1000; dec[s] += int(p[6]); req[s] += 1
fr = collections.defaultdict(list)
for x in csv.DictReader(open(sys.argv[2])):
    try: fr[int(x['unix_us']) // 1_000_000].append(float(x['frame_ms']))
    except (ValueError, KeyError): pass
secs = sorted(s for s in fr if s in dec or s in fr)
w0 = min(fr) + 40  # skip load
pts = [(dec[s] / 2**20, max(fr[s]), sum(fr[s]) / len(fr[s])) for s in secs if s >= w0 and fr[s]]
pts.sort()
q = len(pts) // 4
for name, part in [('lowest-streaming quarter', pts[:q]), ('highest-streaming quarter', pts[-q:])]:
    print('%-26s decoded MB/s %6.0f  mean frame ms %5.1f  worst frame per second %6.1f' % (name, sum(p[0] for p in part) / len(part), sum(p[2] for p in part) / len(part), sum(p[1] for p in part) / len(part)))
