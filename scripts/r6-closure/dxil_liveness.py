"""Register-pressure origin analysis on translated DXIL (dxc -dumpbin text).

For the entry function: SSA liveness (backward dataflow over basic blocks, phi-aware), approximate uniformity
(lane-varying values need VGPRs; uniform ones can live in SGPRs), and the composition of the live set at the
point of peak lane-varying pressure, classified by what defined each value. Widths in 32-bit registers.

usage: dxil_liveness.py FILE.ll [FILE.ll ...] [--json out.json]
"""
import re, sys, json, collections

TYPE_W = {'i1': 0, 'i8': 1, 'i16': 0.5, 'half': 0.5, 'i32': 1, 'float': 1, 'i64': 2, 'double': 2}
DIVERGENT_SEEDS = ('dx.op.threadId', 'dx.op.threadIdInGroup', 'dx.op.flattenedThreadIdInGroup', 'dx.op.waveGetLaneIndex',
                   'dx.op.loadInput', 'dx.op.sampleIndex', 'dx.op.primitiveID')
UNIFORM_OPS = ('dx.op.groupId', 'dx.op.waveReadLaneFirst', 'dx.op.waveReadLaneAt', 'dx.op.cbufferLoadLegacy',
               'dx.op.createHandleFromHeap', 'dx.op.annotateHandle', 'dx.op.createHandleFromBinding',
               'dx.op.waveActiveAllTrue', 'dx.op.waveActiveAnyTrue', 'dx.op.waveActiveBallot', 'dx.op.waveActiveOp')


def width(ty):
    ty = ty.strip()
    m = re.match(r'<(\d+) x (\w+)>', ty)
    if m:
        return int(m.group(1)) * TYPE_W.get(m.group(2), 1)
    if ty.startswith('%dx.types.ResRet'):
        return 4
    if ty.startswith('%dx.types.CBufRet'):
        return 4
    if ty.startswith('%dx.types.Handle') or ty.startswith('%dx.types.ResBind'):
        return 8  # descriptor: 8 dwords (SGPRs when uniform)
    if ty.startswith('%dx.types'):
        return 2
    if ty.startswith('['):
        m = re.match(r'\[(\d+) x (\w+)\]', ty)
        return int(m.group(1)) * TYPE_W.get(m.group(2), 1) if m else 4
    return TYPE_W.get(ty, 1)


def kind(inst):
    m = re.search(r'call [^@]*@(dx\.op\.\w+)', inst)
    if m:
        op = m.group(1)
        return op
    t = inst.split()
    return t[0] if t else '?'


def parse(text):
    """Entry function blocks: name -> list of (def, type, kind, uses, phi_incoming)."""
    fn = re.search(r'define void @main\(\)[^{]*\{(.*?)\n\}', text, re.S) or re.search(r'define void @\w+\(\)[^{]*\{(.*?)\n\}', text, re.S)
    body = fn.group(1)
    blocks = collections.OrderedDict(); cur = '0'; blocks[cur] = []
    for line in body.split('\n'):
        lab = re.match(r'^; <label>:(\d+)', line) or re.match(r'^([\w.]+):', line)
        if lab:
            cur = lab.group(1); blocks[cur] = []; continue
        line = line.split(';')[0].rstrip() if not line.lstrip().startswith(';') else ''
        if not line.strip():
            continue
        d = re.match(r'\s*(%[\w.]+) = (.*)', line)
        rhs = d.group(2) if d else line
        dst = d.group(1) if d else None
        ty = None
        if d:
            mt = re.match(r'(?:call |phi |select |load |extractvalue |insertvalue |fadd |fmul |fsub |fdiv |add |sub |mul |and |or |xor |shl |lshr |ashr |icmp \w+ |fcmp \w+ |zext |sext |trunc |bitcast |fptoui |fptosi |uitofp |sitofp |fpext |fptrunc |getelementptr |alloca |udiv |sdiv |urem |srem |frem )?(?:fast |nnan |ninf |nsz |arcp |contract |afn |reassoc |nuw |nsw |exact |inbounds )*([%\w.<> \[\]]+?)(?: |,|\()', rhs)
            op0 = rhs.split()[0]
            if op0 in ('icmp', 'fcmp'):
                ty = 'i1'
            elif op0 in ('zext', 'sext', 'trunc', 'bitcast', 'fptoui', 'fptosi', 'uitofp', 'sitofp', 'fpext', 'fptrunc'):
                mt2 = re.search(r' to ([\w<> %.]+)', rhs); ty = mt2.group(1) if mt2 else 'i32'
            elif op0 == 'extractvalue':
                ty = 'i32' if 'ResRet.i32' in rhs or 'CBufRet.i32' in rhs else ('float' if ('f32' in rhs) else 'i32')
                if 'ResRet.f16' in rhs or 'CBufRet.f16' in rhs: ty = 'half'
            elif op0 == 'call':
                mt2 = re.match(r'call ([%\w.<> ]+?) @', rhs); ty = mt2.group(1) if mt2 else 'i32'
            elif op0 == 'alloca':
                mt2 = re.match(r'alloca (\[[^\]]+\])', rhs); ty = mt2.group(1) if mt2 else 'i32'
            else:
                toks = rhs.split()
                ty = next((t for t in toks[1:4] if t in TYPE_W or t.startswith('<') or t.startswith('%dx')), 'i32')
        uses = re.findall(r'%[\w.]+', rhs)
        phi = None
        if rhs.startswith('phi'):
            phi = re.findall(r'\[\s*([^,\]]+),\s*%([\w.]+)\s*\]', rhs)
        blocks[cur].append(dict(dst=dst, ty=ty, kind=kind(rhs), uses=[u for u in uses if u != dst], phi=phi, text=rhs))
    return blocks


def successors(blocks):
    succ = {}
    for b, insts in blocks.items():
        last = insts[-1]['text'] if insts else ''
        succ[b] = re.findall(r'label %([\w.]+)', last)
    return succ


def analyze(path):
    text = open(path, encoding='utf-8', errors='replace').read()
    return analyze_blocks(parse(text), path)


def analyze_blocks(blocks, path='?'):
    succ = successors(blocks)
    defs = {}
    for b, insts in blocks.items():
        for i in insts:
            if i['dst']:
                defs[i['dst']] = i
    # uniformity: fixed point, divergent if seed or any operand divergent (phis: divergent if any incoming divergent)
    div = set()
    changed = True
    while changed:
        changed = False
        for b, insts in blocks.items():
            for i in insts:
                d = i['dst']
                if not d or d in div:
                    continue
                k = i['kind']
                if k in UNIFORM_OPS and k != 'dx.op.waveActiveOp':
                    continue
                if any(s in k for s in DIVERGENT_SEEDS):
                    div.add(d); changed = True; continue
                srcs = [v for v, _ in i['phi']] if i['phi'] else i['uses']
                if any(u in div for u in srcs):
                    div.add(d); changed = True
    # liveness (values), phi uses live-out of predecessor
    live_in = {b: set() for b in blocks}; live_out = {b: set() for b in blocks}
    phi_uses = collections.defaultdict(set)
    for b, insts in blocks.items():
        for i in insts:
            if i['phi']:
                for v, pred in i['phi']:
                    if v.startswith('%'):
                        phi_uses['%' + pred if not pred.startswith('%') else pred].add(v)
                        phi_uses[pred].add(v)
    order = list(blocks)[::-1]
    changed = True
    while changed:
        changed = False
        for b in order:
            out = set(phi_uses.get(b, set()))
            for s in succ[b]:
                out |= live_in.get(s, set()) - {i['dst'] for i in blocks.get(s, []) if i['phi']}
            live = set(out)
            for i in reversed(blocks[b]):
                if i['dst']:
                    live.discard(i['dst'])
                if not i['phi']:
                    live |= {u for u in i['uses'] if u in defs}
            live |= {i['dst'] for i in blocks[b] if i['phi']}
            if out != live_out[b] or live != live_in[b]:
                live_out[b], live_in[b] = out, live; changed = True
    # hardware residence on gfx1100: a uniform value can stay in SGPRs only if produced by scalar-capable work.
    # Vector memory results (typed buffer/texture loads) and float ALU results are VGPR-resident even when uniform.
    VMEM = ('dx.op.bufferLoad', 'dx.op.textureLoad', 'dx.op.sample', 'dx.op.textureGather', 'dx.op.rawBufferLoad')
    FLOAT_OPS = ('fadd', 'fsub', 'fmul', 'fdiv', 'frem', 'fcmp', 'fptoui', 'fptosi', 'uitofp', 'sitofp', 'fpext', 'fptrunc',
                 'dx.op.unary', 'dx.op.tertiary', 'dx.op.binary', 'dx.op.dot', 'dx.op.legacyF')
    vres = set(div)
    changed = True
    while changed:
        changed = False
        for b, insts in blocks.items():
            for i in insts:
                d = i['dst']
                if not d or d in vres:
                    continue
                k = i['kind']
                ty = i['ty'] or ''
                isfloat = 'float' in ty or 'half' in ty or 'double' in ty
                srcs = [v for v, _ in i['phi']] if i['phi'] else i['uses']
                if (k.startswith(VMEM) and 'rawBufferLoad' not in k) or (k.startswith(FLOAT_OPS) and (isfloat or k in ('fcmp',))) \
                        or (k in ('extractvalue', 'bitcast', 'phi', 'select', 'insertelement', 'extractelement') and any(u in vres for u in srcs)) \
                        or (isfloat and k in ('phi', 'select', 'bitcast')):
                    vres.add(d); changed = True
    # pressure scan
    W = lambda v: width(defs[v]['ty'] or 'i32') if v in defs else 1
    peak = (0, None, None, set())
    total_points = 0; hist = collections.Counter()
    for b in blocks:
        live = set(live_out[b])
        for idx in range(len(blocks[b]) - 1, -1, -1):
            i = blocks[b][idx]
            vg = sum(W(v) for v in live if v in vres)
            total_points += 1; hist[int(vg // 16) * 16] += 1
            if vg > peak[0]:
                peak = (vg, b, idx, set(live))
            if i['dst']:
                live.discard(i['dst'])
            if not i['phi']:
                live |= {u for u in i['uses'] if u in defs}
    vg, pb, pidx, pset = peak
    comp = collections.Counter(); compn = collections.Counter()
    for v in pset:
        if v in vres:
            k = defs[v]['kind'] + ('' if v in div else ' [uniform]')
            if k == 'extractvalue':
                src = defs[v]['uses'][0] if defs[v]['uses'] else ''
                k = 'extract<' + (defs[src]['kind'] if src in defs else '?') + '>' + ('' if v in div else ' [uniform]')
            comp[k] += W(v); compn[k] += 1
    uni_peak = sum(W(v) for v in pset if v not in vres)
    lane_peak = sum(W(v) for v in pset if v in div)
    return dict(file=path, blocks=len(blocks), values=len(defs), divergent=len(div), peak_vgpr_values=vg,
                peak_block=pb, peak_uniform_values=uni_peak, peak_lane_varying=lane_peak,
                composition=[(k, round(w, 1), compn[k]) for k, w in comp.most_common(14)])


if __name__ == '__main__':
    args = [a for a in sys.argv[1:] if not a.startswith('--')]
    out = sys.argv[sys.argv.index('--json') + 1] if '--json' in sys.argv else None
    res = []
    for f in args:
        if out and f == out:
            continue
        r = analyze(f); res.append(r)
        print('%s: blocks %d values %d (lane-varying %d); peak lane-varying live %.0f regs in block %s, uniform live there %.0f' % (
            f.split('/')[-1].split('\\')[-1], r['blocks'], r['values'], r['divergent'], r['peak_vgpr_values'], r['peak_block'], r['peak_uniform_values']))
        for k, w, n in r['composition']:
            print('    %6.1f regs %4d values  %s' % (w, n, k))
    if out:
        json.dump(res, open(out, 'w'), indent=1)
