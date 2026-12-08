"""What the driver's global value numbering does to live ranges in translated DXIL.

Merges an instruction into an earlier identical one (same operation, same canonical operands) when the earlier one's
block dominates it, as GVN/CSE does, then reruns dxil_liveness's hardware-residence model on the merged program.
Levels: pure  = arithmetic/compare/select/casts/extract + handle creation + cbuffer loads (always mergeable)
        loads = also typed/raw buffer and texture loads (upper bound: mergeable when nothing writes in between)
usage: dxil_gvn.py FILE.ll [...]
"""
import re, sys, collections
import dxil_liveness as L

PURE_DX = ('dx.op.createHandleFromHeap', 'dx.op.annotateHandle', 'dx.op.cbufferLoadLegacy', 'dx.op.unary', 'dx.op.binary',
           'dx.op.tertiary', 'dx.op.dot', 'dx.op.legacyF', 'dx.op.threadId', 'dx.op.groupId', 'dx.op.flattenedThreadIdInGroup',
           'dx.op.threadIdInGroup', 'dx.op.isSpecialFloat', 'dx.op.makeDouble', 'dx.op.splitDouble', 'dx.op.bitcastI', 'dx.op.waveReadLaneFirst')
LOADS = ('dx.op.bufferLoad', 'dx.op.rawBufferLoad', 'dx.op.textureLoad', 'dx.op.sample', 'dx.op.textureGather')


def dominators(blocks, succ):
    names = list(blocks); idx = {b: i for i, b in enumerate(names)}
    preds = collections.defaultdict(list)
    for b in names:
        for s in succ[b]:
            if s in idx: preds[s].append(b)
    # RPO
    seen, post = set(), []
    stack = [(names[0], iter(succ[names[0]]))]; seen.add(names[0])
    while stack:
        b, it = stack[-1]
        for s in it:
            if s in idx and s not in seen:
                seen.add(s); stack.append((s, iter(succ[s]))); break
        else:
            post.append(b); stack.pop()
    rpo = post[::-1]; num = {b: i for i, b in enumerate(rpo)}
    idom = {rpo[0]: rpo[0]}
    def inter(a, b):
        while a != b:
            while num[a] > num[b]: a = idom[a]
            while num[b] > num[a]: b = idom[b]
        return a
    changed = True
    while changed:
        changed = False
        for b in rpo[1:]:
            ps = [p for p in preds[b] if p in idom]
            if not ps: continue
            n = ps[0]
            for p in ps[1:]: n = inter(p, n)
            if idom.get(b) != n: idom[b] = n; changed = True
    return idom, num


def dominates(idom, a, b):
    while True:
        if a == b: return True
        if idom.get(b, b) == b: return False
        b = idom[b]


def gvn(blocks, level):
    succ = L.successors(blocks)
    idom, num = dominators(blocks, succ)
    canon = {}; table = collections.defaultdict(list); merged = 0
    order = sorted(blocks, key=lambda b: num.get(b, 1 << 30))
    for b in order:
        for i in blocks[b]:
            d = i['dst']
            if not d or i['phi']: continue
            k = i['kind']; op0 = i['text'].split()[0]
            mergeable = (k.startswith('dx.op.') and k.startswith(PURE_DX)) or (level == 'loads' and k.startswith(LOADS)) or \
                (not k.startswith('dx.op') and op0 not in ('call', 'load', 'store', 'alloca', 'atomicrmw', 'cmpxchg', 'br', 'ret', 'switch'))
            if not mergeable: continue
            key = re.sub(r'%[\w.]+', lambda m: canon.get(m.group(0), m.group(0)), i['text'])
            hit = next((x for x, xb in table[key] if dominates(idom, xb, b)), None)
            if hit:
                canon[d] = hit; merged += 1
            else:
                table[key].append((d, b))
    out = collections.OrderedDict()
    for b, insts in blocks.items():
        out[b] = []
        for i in insts:
            if i['dst'] in canon: continue
            j = dict(i); j['uses'] = [canon.get(u, u) for u in i['uses']]
            if i['phi']: j['phi'] = [(canon.get(v, v), p) for v, p in i['phi']]
            out[b].append(j)
    return out, merged


if __name__ == '__main__':
    for f in sys.argv[1:]:
        text = open(f, encoding='utf-8', errors='replace').read()
        blocks = L.parse(text)
        base = L.analyze_blocks(blocks, f)
        print('%s: as emitted peak VGPR-resident %.0f' % (f.split('/')[-1], base['peak_vgpr_values']))
        for level in ('pure', 'loads'):
            mb, n = gvn(L.parse(text), level)
            r = L.analyze_blocks(mb, f)
            print('  GVN %-5s merged %5d values -> peak %.0f (uniform live %.0f)' % (level, n, r['peak_vgpr_values'], r['peak_uniform_values']))
            for k, w, c in r['composition'][:8]:
                print('      %6.1f regs %4d values  %s' % (w, c, k))
