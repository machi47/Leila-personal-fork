"""Aggregate leila_gpu::chain 'frame chain' lines (one per presented frame) from a run's stderr.log.
usage: chain_stats.py stderr.log [first_frame] [last_frame]"""
import re, sys, statistics as st
path = sys.argv[1]; lo = int(sys.argv[2]) if len(sys.argv) > 2 else 0; hi = int(sys.argv[3]) if len(sys.argv) > 3 else 10**9
num = r'([+-]?[0-9.]+)'
pat = re.compile(r'frame chain: frame (\d+) \(' + num + r' ms from the present before to its own\): the title submitted (\d+) times \+' + num + r'\.\.\+' + num +
                 r', called present \+' + num + r' and stood ' + num + r" ms at the line's gate, began the next frame \+" + num +
                 r'; our submitting thread \+' + num + r'\.\.\+' + num + r', busy ' + num + r' ms in (\d+) jobs, stood ' + num + r' ms with the line empty and ' + num +
                 r' ms at a head not free to go, sent the present \+' + num + r'; the card ran (\d+) flights, seen done \+' + num + r'\.\.\+' + num +
                 r'; the title told (\d+) times \+' + num + r'\.\.\+' + num + r', at most ' + num + ' ms after the relay took the flight')
keys = ['frame', 'interval', 'submits', 's0', 's1', 'present', 'gate', 'next', 'a', 'b', 'busy', 'jobs', 'empty', 'head', 'sent', 'flights', 'c0', 'c1', 'told', 't0', 't1', 'lag']
rows = []
for line in open(path, encoding='utf-8', errors='replace'):
    m = pat.search(line)
    if m:
        r = dict(zip(keys, (float(x) for x in m.groups())))
        if lo <= r['frame'] <= hi: rows.append(r)
print('%d frames' % len(rows))
def med(k): return st.median(r[k] for r in rows)
def mean(k): return st.mean(r[k] for r in rows)
for k in keys[1:]:
    print('  %-9s median %8.1f  mean %8.1f' % (k, med(k), mean(k)))
print('derived (medians):')
for name, f in (('title submit burst s1-s0', lambda r: r['s1'] - r['s0']), ('present - last submit', lambda r: r['present'] - r['s1']),
                ('our thread start after first submit a-s0', lambda r: r['a'] - r['s0']), ('our thread span b-a', lambda r: r['b'] - r['a']),
                ('card done span c1-c0', lambda r: r['c1'] - r['c0']), ('card first done after our first job c0-a', lambda r: r['c0'] - r['a']),
                ('card last done after present sent c1-sent', lambda r: r['c1'] - r['sent']), ('told last - card last t1-c1', lambda r: r['t1'] - r['c1']),
                ('next frame begin - card first done', lambda r: r['next'] - r['c0'])):
    print('  %-44s %7.1f' % (name, st.median(f(r) for r in rows)))
