"""Translation bloat census: console instructions against the translated program's gfx1100 ISA, by class.

usage: python -I bloat_census.py WORK_DIR MS_TABLE [EMIT_DIR_NAME]
WORK_DIR holds in/<hash>.<stage>.cdxil (console code), emit/*__<hash>__*.dxil (`clancy translate --list` with
CLANCY_EMIT_DUMP), tr.txt (that command's stdout: console VGPRs and wave). MS_TABLE: lines "<ms> <hash>" (native card
ms a frame). Compute programs only (a compute root signature is made from each program's bindings).
Writes WORK_DIR/census.csv and prints per program and time-weighted class deltas (translated minus console).
"""
import os, re, sys, csv, subprocess, collections

DXC = r'D:\Dev\tools\dxc\dxc_2026_11_26\bin\x64\dxc.exe'
RGA = r'D:\Dev\tools\rdts\RadeonDeveloperToolSuite-2026-10-02-1872\rga.exe'
CLANCY = r'D:\Dev\clancy\r6\bin\clancy.exe'
INST = re.compile(r'^\s+(?:[0-9a-f]{6}: (?:[0-9A-F]{8} ?)+\s+)?([sv]_[a-z0-9_]+|buffer_[a-z0-9_]+|image_[a-z0-9_]+|ds_[a-z0-9_]+|global_[a-z0-9_]+|scratch_[a-z0-9_]+|flat_[a-z0-9_]+|exp\b|tbuffer_[a-z0-9_]+)')


def klass(m):
    if m in ('s_nop', 'v_nop', 's_inst_prefetch', 's_code_end', 's_delay_alu', 's_clause', 's_set_inst_prefetch_distance'):
        return 'filler'
    if m.startswith('s_waitcnt') or m.startswith('s_wait'):
        return 'wait'
    if 'readfirstlane' in m or 'readlane' in m or 'writelane' in m:
        return 'lane_xfer'
    if m.startswith('scratch_'):
        return 'scratch'
    if 'legacy' in m or 'dx9' in m:
        return 'dx9_mul'
    if m.startswith(('s_load', 's_buffer_load')):
        return 'scalar_load'
    if m.startswith(('buffer_', 'tbuffer_', 'global_', 'flat_')):
        return 'buffer_mem'
    if m.startswith('image_'):
        return 'image'
    if m.startswith('ds_'):
        return 'lds'
    if m.startswith(('s_cbranch', 's_branch', 's_setpc', 's_getpc', 's_swappc', 's_endpgm')):
        return 'branch'
    if 'exec' in m:
        return 'exec_mask'
    if m.startswith('s_'):
        return 'salu'
    if m.startswith(('v_cmp', 'v_cndmask')):
        return 'v_cmp_select'
    if m.startswith(('v_cvt', 'v_pack', 'v_perm', 'v_bfe', 'v_bfi', 'v_lshl', 'v_lshr', 'v_ashr', 'v_and', 'v_or', 'v_xor', 'v_not', 'v_alignbit', 'v_mov')):
        return 'v_bits_move'
    if m.startswith('v_'):
        return 'v_math'
    return 'other'


def console(path):
    out = subprocess.run([CLANCY, 'shader-info', '--disasm', path], capture_output=True, text=True, errors='replace').stdout
    c = collections.Counter()
    for l in out.splitlines():
        if 'RootParam' in l or 'UsedResource' in l:
            continue
        m = re.match(r'^\s+[0-9a-f]{6}: (?:[0-9A-F]{8} )+\s*([a-z0-9_]+)', l)
        if m:
            c[klass(m.group(1))] += 1
            CONSOLE_OPS[path][m.group(1)] += 1
    return c


CONSOLE_OPS = collections.defaultdict(collections.Counter)


def root_signature(ll, work):
    raw = set(re.findall(r'%dx\.types\.ResBind \{ i32 (-?\d+), i32 (-?\d+), i32 (\d+), i8 (\d) \}', ll))
    # Ranges of two programs (a pipeline's stages) may overlap: merge them per class and space.
    UNB = 1 << 40
    groups = collections.defaultdict(list)
    for lo, hi, space, cls in raw:
        lo, hi = int(lo), int(hi)
        groups[(cls, space)].append((lo, UNB if hi < 0 or hi == 4294967295 else hi))
    # The disassembly's resource table lists every binding (some reach no ResBind constant).
    for reg, lo, space, count in re.findall(r'^;.*\s(cb|t|u|s)(\d+)(?:,space(\d+))?\s+(\d+|unbounded)\s*$', ll, re.M):
        cls = {'t': '0', 'u': '1', 'cb': '2', 's': '3'}[reg]
        lo = int(lo)
        hi = UNB if count == 'unbounded' else lo + int(count) - 1
        groups[(cls, space or '0')].append((lo, hi))
    binds = []
    for (cls, space), rs_ in groups.items():
        rs_.sort()
        cur = None
        for lo, hi in rs_:
            if cur and lo <= cur[1] + 1:
                cur[1] = max(cur[1], hi)
            else:
                if cur:
                    binds.append((cur[0], cur[1], space, cls))
                cur = [lo, hi]
        binds.append((cur[0], cur[1], space, cls))
    binds.sort(key=lambda b: (b[3], int(b[2]), b[0]))
    views, samplers = [], []
    for lo, hi, space, cls in binds:
        n = 'unbounded' if hi >= UNB else str(hi - lo + 1)
        reg = {'0': 't', '1': 'u', '2': 'b', '3': 's'}[cls]
        kind = {'0': 'SRV', '1': 'UAV', '2': 'CBV', '3': 'Sampler'}[cls]
        e = '%s(%s%d, numDescriptors=%s, space=%s)' % (kind, reg, lo, n, space)
        (samplers if cls == '3' else views).append(e)
    rs = 'RootFlags(CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED | SAMPLER_HEAP_DIRECTLY_INDEXED)'
    if views:
        rs += ', DescriptorTable(' + ', '.join(views) + ')'
    if samplers:
        rs += ', DescriptorTable(' + ', '.join(samplers) + ')'
    src = os.path.join(work, 'rs.hlsl')
    open(src, 'w', newline='\n').write('#define RS "%s"\n' % rs)
    rsb = os.path.join(work, 'rs.bin')
    r = subprocess.run([DXC, '-T', 'rootsig_1_1', '-E', 'RS', src, '-Fo', rsb], capture_output=True, text=True)
    return rsb if r.returncode == 0 else None


def translated(dxil, work):
    for f in os.listdir(work):
        os.remove(os.path.join(work, f))
    ll = subprocess.run([DXC, '-dumpbin', dxil], capture_output=True, text=True, errors='replace').stdout
    rsb = root_signature(ll, work)
    if not rsb:
        return None, 'root signature'
    subprocess.run([RGA, '-s', 'dx12', '-c', 'gfx1100', '--cs-blob', dxil, '--rs-bin', rsb,
                    '--isa', os.path.join(work, 'isa.txt'), '-a', os.path.join(work, 'st.txt')],
                   capture_output=True, cwd=work)
    isaf = next((os.path.join(work, f) for f in os.listdir(work) if 'isa' in f and f.endswith('.txt')), None)
    stf = next((os.path.join(work, f) for f in os.listdir(work) if f.startswith('gfx1100') and '_st' in f or f.startswith('st') and f.endswith('.csv')), None)
    if not stf:
        stf = next((os.path.join(work, f) for f in os.listdir(work) if f.endswith('.csv')), None)
    if not isaf:
        return None, 'rga'
    c = collections.Counter()
    ops = collections.Counter()
    for l in open(isaf, errors='replace'):
        m = re.match(r'^\s+([sv]_[a-z0-9_]+|buffer_[a-z0-9_]+|image_[a-z0-9_]+|ds_[a-z0-9_]+|global_[a-z0-9_]+|scratch_[a-z0-9_]+|flat_[a-z0-9_]+)\b', l)
        if m:
            c[klass(m.group(1))] += 1
            ops[m.group(1)] += 1
    keep = os.environ.get('CENSUS_KEEP_ISA')
    if keep:
        os.makedirs(keep, exist_ok=True)
        with open(os.path.join(keep, os.path.basename(dxil) + '.isa.txt'), 'w', newline='\n') as f:
            f.write(open(isaf, errors='replace').read())
    c['__ops__'] = ops
    st = {}
    if stf:
        rows = [l for l in open(stf).read().splitlines() if l.strip()]
        if len(rows) >= 2:
            st = dict(zip(rows[0].split(','), rows[1].split(',')))
    return (c, st), 'ok'


def main():
    work_dir, table = sys.argv[1:3]
    emit_name = sys.argv[3] if len(sys.argv) > 3 else 'emit'
    ms = {}
    for l in open(table):
        p = l.split()
        if len(p) >= 2:
            ms[p[1][:16]] = float(p[0])
    tr = open(os.path.join(work_dir, 'tr.txt'), errors='replace').read()
    cons_regs = dict(re.findall(r'#([0-9a-f]{16}) ~[0-9a-f]+ +console: (\d+) VGPRs', tr))
    waves = dict(re.findall(r'#([0-9a-f]{16}) ~[0-9a-f]+ +console: \d+ VGPRs, waves of (\d+)', tr))
    emits = {f.split('__')[1]: os.path.join(work_dir, emit_name, f) for f in os.listdir(os.path.join(work_dir, emit_name)) if f.endswith('_Cs.dxil')}
    work = os.path.join(work_dir, 'rga')
    os.makedirs(work, exist_ok=True)
    rows = []
    rows_ops = []
    classes = set()
    for h, dxil in sorted(emits.items(), key=lambda kv: -ms.get(kv[0], 0)):
        cdx = os.path.join(work_dir, 'in', h + '.compute.cdxil')
        con = console(cdx)
        res, status = translated(dxil, work)
        if not res:
            print(h, status)
            continue
        tc, st = res
        ops = tc.pop('__ops__')
        rows_ops.append((h, ms.get(h, 0.0), ops))
        classes |= set(con) | set(tc)
        rows.append(dict(hash=h, ms=ms.get(h, 0.0), con=con, tc=tc, wave=waves.get(h, '?'), c_vgpr=cons_regs.get(h, '?'),
                         t_vgpr=st.get('USED_VGPRs', '?'), t_sgpr=st.get('USED_SGPRs', '?'), scratch=st.get('SCRATCH_MEM', '?')))
    classes = sorted(classes)
    with open(os.path.join(work_dir, 'census-%s.csv' % emit_name), 'w', newline='\n') as f:
        w = csv.writer(f)
        w.writerow(['hash', 'ms', 'wave', 'c_vgpr', 't_vgpr', 't_sgpr', 'scratch', 'c_total', 't_total'] + ['c_' + k for k in classes] + ['t_' + k for k in classes])
        for r in rows:
            w.writerow([r['hash'], r['ms'], r['wave'], r['c_vgpr'], r['t_vgpr'], r['t_sgpr'], r['scratch'], sum(r['con'].values()), sum(r['tc'].values())]
                       + [r['con'][k] for k in classes] + [r['tc'][k] for k in classes])
    with open(os.path.join(work_dir, 'ops-console.csv'), 'w', newline='\n') as f:
        w = csv.writer(f)
        w.writerow(['hash', 'ms', 'op', 'count'])
        for h, m, _ in rows_ops:
            for op, n in sorted(CONSOLE_OPS[os.path.join(work_dir, 'in', h + '.compute.cdxil')].items()):
                w.writerow([h, m, op, n])
    with open(os.path.join(work_dir, 'ops-%s.csv' % emit_name), 'w', newline='\n') as f:
        w = csv.writer(f)
        w.writerow(['hash', 'ms', 'op', 'count'])
        for h, m, ops in rows_ops:
            for op, n in sorted(ops.items()):
                w.writerow([h, m, op, n])
    W = sum(r['ms'] for r in rows)
    print('%-16s %6s %4s %5s %5s %5s %7s %7s %7s %5s' % ('program', 'ms', 'wave', 'c_vgp', 't_vgp', 't_sgp', 'scratch', 'console', 'transl', 'ratio'))
    for r in rows:
        c, t = sum(r['con'].values()), sum(r['tc'].values())
        print('%-16s %6.3f %4s %5s %5s %5s %7s %7d %7d %5.2f' % (r['hash'], r['ms'], r['wave'], r['c_vgpr'], r['t_vgpr'], r['t_sgpr'], r['scratch'], c, t, t / max(c, 1)))
    print('\ntime-weighted by class, per program normalised to its console total (delta = translated - console, in console-instruction units):')
    for k in classes:
        cw = sum(r['ms'] * r['con'][k] / max(1, sum(r['con'].values())) for r in rows) / W
        tw = sum(r['ms'] * r['tc'][k] / max(1, sum(r['con'].values())) for r in rows) / W
        print('  %-14s console %.3f  translated %.3f  delta %+.3f' % (k, cw, tw, tw - cw))
    tot_c = sum(r['ms'] for r in rows) / W
    tot_t = sum(r['ms'] * sum(r['tc'].values()) / max(1, sum(r['con'].values())) for r in rows) / W
    print('  %-14s console %.3f  translated %.3f' % ('ALL', tot_c, tot_t))


if __name__ == '__main__':
    main()
