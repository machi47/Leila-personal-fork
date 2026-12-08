"""Classify the operands of emulated legacy multiplies (select(x==0, 0, a*b)) in DXIL text by their defining op."""
import re, sys, collections
defs = {}
for f in sys.argv[1:]:
    txt = open(f, errors='replace').read().splitlines()
    d = {}
    for l in txt:
        m = re.match(r'\s+(%\d+) = (.*)', l)
        if m: d[m.group(1)] = m.group(2)
    def kind(v):
        e = d.get(v)
        if e is None: return 'const/arg' if not v.startswith('%') else 'phi?'
        m = re.search(r'@dx\.op\.(\w+)\.[a-z0-9]+\(i32 (\d+)', e)
        if m: return 'op %s/%s' % (m.group(1), m.group(2))
        if e.startswith('extractvalue'):
            src = re.search(r'(%\d+), \d+$', e).group(1)
            return 'extract<-' + kind(src)
        if e.startswith('bitcast'):
            src = re.search(r'(%\d+) to', e)
            return 'bitcast<-' + (kind(src.group(1)) if src else '?')
        return e.split()[0]
    c = collections.Counter()
    for v, e in d.items():
        m = re.match(r'select i1 (%\d+), float 0\.000000e\+00, float (%\d+)', e)
        if not m: continue
        mul = d.get(m.group(2), '')
        mm = re.match(r'fmul (?:fast )?float (%\d+|[-\d.e+]+), (%\d+|[-\d.e+]+)', mul)
        if not mm: continue
        cmp = d.get(m.group(1), '')
        for x in (mm.group(1), mm.group(2)):
            c[kind(x) if x.startswith('%') else 'const'] += 1
    for k, n in c.most_common(20): print(n, k)
