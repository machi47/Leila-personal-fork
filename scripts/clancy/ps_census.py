# Pixel-program census: console instruction mix (clancy shader-info) vs RGA gfx1100 ISA of the
# translated pixel program, compiled in a graphics pipeline with its vertex program.
# usage: python -I ps_census.py <work_dir> <emit_dir_name> <ps_hash:vs_hash> ...
import os, re, sys, subprocess, collections
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bloat_census as bc

def sig(ll, which):
    m = re.search(r'; %s signature:\n;\n; Name.*\n; -+.*\n((?:; \S.*\n)*)' % which, ll)
    out = []
    for l in (m.group(1).splitlines() if m else []):
        p = l[1:].split()
        if len(p) >= 6:
            out.append((p[0], int(p[1]), p[5] if len(p) > 5 else ''))
    return out

def main():
    work, emit = sys.argv[1], sys.argv[2]
    rga_dir = os.path.join(work, 'rga-gfx')
    os.makedirs(rga_dir, exist_ok=True)
    keep = os.environ.get('CENSUS_KEEP_ISA')
    files = os.listdir(os.path.join(work, emit))
    def dx(h, st):
        return next(os.path.join(work, emit, f) for f in files if f.startswith('in_' + h) and f.endswith('_%s.dxil' % st))
    for pair in sys.argv[3:]:
        ps, vs = pair.split(':')
        psf, vsf = dx(ps, 'Ps'), dx(vs, 'Vs')
        for f in os.listdir(rga_dir):
            os.remove(os.path.join(rga_dir, f))
        pll = subprocess.run([bc.DXC, '-dumpbin', psf], capture_output=True, text=True, errors='replace').stdout
        vll = subprocess.run([bc.DXC, '-dumpbin', vsf], capture_output=True, text=True, errors='replace').stdout
        rsb = bc.root_signature(pll + vll, rga_dir)
        outs = [s for s in sig(pll, 'Output') if s[0] == 'SV_Target']
        fmts = ['DXGI_FORMAT_R32_UINT' if f in ('uint', 'int') else 'DXGI_FORMAT_R16G16B16A16_FLOAT' for _, _, f in outs]
        ins = [s for s in sig(vll, 'Input') if not s[0].startswith('SV_')]
        lay = ', '.join('{ "%s", %d, DXGI_FORMAT_R32G32B32A32_FLOAT, 0, %d, D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA, 0 }' % (n, i, 16 * k) for k, (n, i, _) in enumerate(ins))
        gpso = os.path.join(rga_dir, 'p.gpso')
        open(gpso, 'w', newline='\n').write('# schemaVersion\n1.0\n\n# InputLayoutNumElements\n%d\n\n# InputLayout\n%s\n\n# PrimitiveTopologyType\nD3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE\n\n# NumRenderTargets\n%d\n\n# RTVFormats\n{ %s }\n' % (len(ins), lay, len(fmts), ', '.join(fmts)))
        r = subprocess.run([bc.RGA, '-s', 'dx12', '-c', 'gfx1100', '--vs-blob', vsf, '--ps-blob', psf, '--rs-bin', rsb, '--gpso', gpso,
                            '--isa', os.path.join(rga_dir, 'isa.txt'), '-a', os.path.join(rga_dir, 'st.txt')], capture_output=True, text=True, cwd=rga_dir)
        isaf = next((os.path.join(rga_dir, f) for f in os.listdir(rga_dir) if 'isa' in f and 'pixel' in f and f.endswith('.txt')), None)
        stf = next((os.path.join(rga_dir, f) for f in os.listdir(rga_dir) if 'pixel' in f and ('_st' in f or f.endswith('.csv'))), None)
        if not isaf:
            print(ps, 'rga failed:', (r.stdout + r.stderr)[-400:].replace('\n', ' | '))
            continue
        ops = collections.Counter()
        for l in open(isaf, errors='replace'):
            m = re.match(r'^\s+([sv]_[a-z0-9_]+|buffer_[a-z0-9_]+|image_[a-z0-9_]+|ds_[a-z0-9_]+|global_[a-z0-9_]+|scratch_[a-z0-9_]+|exp[a-z0-9_]*)\b', l)
            if m:
                ops[m.group(1)] += 1
        if keep:
            os.makedirs(keep, exist_ok=True)
            open(os.path.join(keep, ps + '.ps.isa.txt'), 'w', newline='\n').write(open(isaf, errors='replace').read())
        con = bc.console(os.path.join(work, 'in', ps + '.pixel.cdxil'))
        cops = bc.CONSOLE_OPS[os.path.join(work, 'in', ps + '.pixel.cdxil')]
        st = {}
        if stf:
            rows = [l for l in open(stf).read().splitlines() if l.strip()]
            if len(rows) >= 2:
                st = dict(zip(rows[0].split(','), rows[1].split(',')))
        fill = {'s_delay_alu', 's_nop', 'v_nop', 's_code_end', 's_waitcnt_depctr', 's_clause'}
        t = sum(v for k, v in ops.items() if k not in fill); c = sum(v for k, v in cops.items() if k not in fill)
        print('%s console %5d translated %5d ratio %.2f vgpr %s sgpr %s' % (ps, c, t, t / max(c, 1), st.get('USED_VGPRs', '?'), st.get('USED_SGPRs', '?')))
        w = csv_w.setdefault(emit, [])
        for k, v in ops.items(): w.append((ps, 't', k, v))
        for k, v in cops.items(): w.append((ps, 'c', k, v))
    import csv
    for emit_name, rows in csv_w.items():
        with open(os.path.join(work, 'ps-ops-%s.csv' % emit_name), 'w', newline='\n') as f:
            wr = csv.writer(f); wr.writerow(['hash', 'side', 'op', 'count']); wr.writerows(rows)

csv_w = {}
if __name__ == '__main__':
    main()
