# Mesh-draw census: console instruction mix (clancy shader-info) of a mesh program and its pixel
# program vs RGA gfx1100 ISA of the translated pair, compiled as one DX12 mesh pipeline.
# usage: python -I ms_census.py <work_dir> <emit_dir_name> <ms_hash:ps_hash> ...
# work_dir/in holds <hash>.mesh.cdxil and <hash>.pixel.cdxil; emit_dir holds `clancy translate
# --list` output of them (names in_<hash>_..._Ms.dxil / _Ps.dxil). Writes ms-ops-<emit>.csv.
import os, re, sys, subprocess, collections, csv
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bloat_census as bc
from ps_census import sig

FILL = {'s_delay_alu', 's_nop', 'v_nop', 's_code_end', 's_waitcnt_depctr', 's_clause'}
OP = re.compile(r'^\s+([sv]_[a-z0-9_]+|buffer_[a-z0-9_]+|image_[a-z0-9_]+|ds_[a-z0-9_]+|global_[a-z0-9_]+|scratch_[a-z0-9_]+|exp[a-z0-9_]*)\b')


def isa_ops(path):
    # Up to the last s_endpgm: data after it would disassemble as code; early exits end in s_endpgm too.
    lines = open(path, errors='replace').read().splitlines()
    last = max((i for i, l in enumerate(lines) if 's_endpgm' in l), default=len(lines) - 1)
    ops = collections.Counter()
    for l in lines[:last + 1]:
        m = OP.match(l)
        if m:
            ops[m.group(1)] += 1
    return ops


def stats(path):
    rows = [l for l in open(path).read().splitlines() if l.strip()]
    return dict(zip(rows[0].split(','), rows[1].split(','))) if len(rows) >= 2 else {}


def main():
    work, emit = sys.argv[1], sys.argv[2]
    rga_dir = os.path.join(work, 'rga-mesh')
    os.makedirs(rga_dir, exist_ok=True)
    keep = os.environ.get('CENSUS_KEEP_ISA')
    files = os.listdir(os.path.join(work, emit))

    def dx(h, st):
        return next((os.path.join(work, emit, f) for f in files if f.startswith('in_' + h) and f.endswith('_%s.dxil' % st)), None)

    out = []
    for pair in sys.argv[3:]:
        ms, ps = pair.split(':')
        msf, psf = dx(ms, 'Ms'), dx(ps, 'Ps')
        if not msf or not psf:
            print(pair, 'missing translation', msf, psf)
            continue
        for f in os.listdir(rga_dir):
            os.remove(os.path.join(rga_dir, f))
        pll = subprocess.run([bc.DXC, '-dumpbin', psf], capture_output=True, text=True, errors='replace').stdout
        mll = subprocess.run([bc.DXC, '-dumpbin', msf], capture_output=True, text=True, errors='replace').stdout
        rsb = bc.root_signature(pll + mll, rga_dir)
        outs = [s for s in sig(pll, 'Output') if s[0] == 'SV_Target']
        fmts = ['DXGI_FORMAT_R32_UINT' if f in ('uint', 'int') else 'DXGI_FORMAT_R16G16B16A16_FLOAT' for _, _, f in outs]
        gpso = os.path.join(rga_dir, 'p.gpso')
        open(gpso, 'w', newline='\n').write(
            '# schemaVersion\n1.0\n\n# PrimitiveTopologyType\nD3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE\n\n'
            '# NumRenderTargets\n%d\n\n# RTVFormats\n{ %s }\n' % (len(fmts), ', '.join(fmts) or 'DXGI_FORMAT_UNKNOWN'))
        r = subprocess.run([bc.RGA, '-s', 'dx12', '-c', 'gfx1100', '--ms-blob', msf, '--ps-blob', psf, '--rs-bin', rsb,
                            '--gpso', gpso, '--isa', os.path.join(rga_dir, 'isa.txt'), '-a', os.path.join(rga_dir, 'st.txt')],
                           capture_output=True, text=True, cwd=rga_dir)
        got = os.listdir(rga_dir)
        for stage, h, short in (('mesh', ms, 'ms'), ('pixel', ps, 'ps')):
            isaf = next((os.path.join(rga_dir, f) for f in got if 'isa' in f and stage in f and f.endswith('.txt')), None)
            stf = next((os.path.join(rga_dir, f) for f in got if stage in f and ('_st' in f or f.endswith('.csv'))), None)
            if not isaf:
                print(h, stage, 'rga failed:', (r.stdout + r.stderr)[-400:].replace('\n', ' | '))
                continue
            ops = isa_ops(isaf)
            if keep:
                os.makedirs(keep, exist_ok=True)
                open(os.path.join(keep, '%s.%s.isa.txt' % (h, short)), 'w', newline='\n').write(open(isaf, errors='replace').read())
            src = os.path.join(work, 'in', '%s.%s.cdxil' % (h, stage))
            bc.console(src)
            cops = bc.CONSOLE_OPS[src]
            st = stats(stf) if stf else {}
            t = sum(v for k, v in ops.items() if k not in FILL)
            c = sum(v for k, v in cops.items() if k not in FILL)
            print('%s %-5s console %5d translated %5d ratio %.2f vgpr %s sgpr %s' % (
                h, stage, c, t, t / max(c, 1), st.get('USED_VGPRs', '?'), st.get('USED_SGPRs', '?')))
            for k, v in ops.items():
                out.append((h, stage, 't', k, v))
            for k, v in cops.items():
                out.append((h, stage, 'c', k, v))
    with open(os.path.join(work, 'ms-ops-%s.csv' % emit), 'w', newline='\n') as f:
        w = csv.writer(f)
        w.writerow(['hash', 'stage', 'side', 'op', 'count'])
        w.writerows(out)


if __name__ == '__main__':
    main()
