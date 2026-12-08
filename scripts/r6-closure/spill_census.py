"""Spill census: every metered compute pipeline's runtime translation compiled for gfx1100 with RGA.

usage: spill_census.py METER_STDERR SHADER_DIR OUT.csv [workers]
Per pipeline: GPU ms/frame (card meter), console VGPRs/instructions (isa_dump of the saved console code), translated
SGPR/VGPR/scratch bytes, instruction count, SGPR-spill traffic (v_writelane/v_readlane), VGPR-spill traffic
(scratch_load/store). Summary weights by GPU time.
"""
import os, re, sys, csv, subprocess, tempfile, shutil, concurrent.futures as cf

DXC = r'D:\Dev\tools\dxc\dxc_2026_11_26\bin\x64\dxc.exe'
RGA = r'D:\Dev\tools\rdts\RadeonDeveloperToolSuite-2026-10-02-1872\rga.exe'
DUMP = r'D:\Dev\leila-target-r6\release\examples\isa_dump.exe'


def meter_rows(path):
    text = open(path, encoding='utf-8', errors='replace').read().splitlines()
    last = max(i for i, l in enumerate(text) if 'card pipelines over' in l)
    rows = []
    for l in text[last + 1:]:
        m = re.search(r'card pipeline\s+([\d.]+) ms a frame,\s+([\d.]+) bindings\s+([\d.]+) draws/dispatches a frame: (.*?) \[compute ([0-9a-f]{16})\]', l)
        if m:
            rows.append(dict(ms=float(m.group(1)), calls=float(m.group(3)), name=m.group(4), hash=m.group(5)))
        elif rows and 'card pipeline' not in l:
            break
    return rows


def one(row, shaders, work, trans=None):
    h = row['hash']
    dxil = os.path.join(trans, h + '.dxil') if trans else os.path.join(shaders, h + '.compute.dxil')
    if not os.path.exists(dxil):
        return dict(row, status='no dump')
    d = tempfile.mkdtemp(dir=work)
    ll = subprocess.run([DXC, '-dumpbin', dxil], capture_output=True, text=True).stdout
    cb = re.search(r'\[(\d+) x i8\]', ll)
    dwords = max(1, int(cb.group(1)) // 4) if cb else 1
    samplers = len(set(re.findall(r'sampler\s+NA\s+NA\s+S\d+\s+s(\d+)', ll)))
    rs = 'RootFlags(CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED | SAMPLER_HEAP_DIRECTLY_INDEXED), RootConstants(num32BitConstants=%d, b0)' % dwords
    if samplers:
        rs += ', DescriptorTable(Sampler(s0, numDescriptors=%d))' % samplers
    src = os.path.join(d, 'rs.hlsl'); open(src, 'w').write('#define RS "%s"\n' % rs)
    rsb = os.path.join(d, 'rs.bin')
    subprocess.run([DXC, '-T', 'rootsig_1_1', '-E', 'RS', src, '-Fo', rsb], capture_output=True)
    isa = os.path.join(d, 'isa.txt'); st = os.path.join(d, 'st.txt')
    subprocess.run([RGA, '-s', 'dx12', '-c', 'gfx1100', '--cs-blob', dxil, '--rs-bin', rsb, '--isa', isa, '-a', st], capture_output=True, cwd=d)
    isaf = next((os.path.join(d, f) for f in os.listdir(d) if 'isa' in f and f.endswith('.txt')), None)
    stf = next((os.path.join(d, f) for f in os.listdir(d) if '_st_' in f or f.startswith('gfx1100_st')), None)
    out = dict(row, status='ok')
    if not isaf or not stf:
        out['status'] = 'rga failed'
        return out
    t = open(isaf, errors='replace').read()
    out['t_insts'] = len(re.findall(r'^\s+(?:[sv]_|buffer_|scratch_|global_|image_|ds_)', t, re.M))
    out['writelane'] = t.count('v_writelane_b32'); out['readlane'] = t.count('v_readlane_b32')
    out['scratch_load'] = len(re.findall(r'scratch_load', t)); out['scratch_store'] = len(re.findall(r'scratch_store', t))
    out['readfirstlane'] = t.count('v_readfirstlane')
    hdr, val = [l for l in open(stf).read().splitlines() if l.strip()][:2]
    s = dict(zip(hdr.split(','), val.split(',')))
    out['t_sgprs'] = int(s.get('USED_SGPRs', 0)); out['t_vgprs'] = int(s.get('USED_VGPRs', 0)); out['t_scratch'] = int(s.get('SCRATCH_MEM', 0))
    p = subprocess.run([DUMP, os.path.join(shaders, h + '.compute.cdxil')], capture_output=True, text=True)
    m = re.search(r'wave64=(\w+) vgprs=(\d+) instructions=(\d+)', p.stdout)
    if m:
        out['o_wave64'] = m.group(1); out['o_vgprs'] = int(m.group(2)); out['o_insts'] = int(m.group(3))
    shutil.rmtree(d, True)
    return out


def main():
    meter, shaders, outp = sys.argv[1:4]
    workers = int(sys.argv[4]) if len(sys.argv) > 4 else 12
    trans = sys.argv[5] if len(sys.argv) > 5 else None
    rows = meter_rows(meter)
    work = tempfile.mkdtemp(prefix='spill')
    with cf.ThreadPoolExecutor(workers) as ex:
        res = list(ex.map(lambda r: one(r, shaders, work, trans), rows))
    shutil.rmtree(work, True)
    keys = ['ms', 'calls', 'name', 'hash', 'status', 'o_wave64', 'o_vgprs', 'o_insts', 't_insts', 't_sgprs', 't_vgprs', 't_scratch',
            'writelane', 'readlane', 'scratch_load', 'scratch_store', 'readfirstlane']
    with open(outp, 'w', newline='') as f:
        w = csv.DictWriter(f, keys, extrasaction='ignore'); w.writeheader(); w.writerows(res)
    ok = [r for r in res if r['status'] == 'ok']
    T = sum(r['ms'] for r in rows); To = sum(r['ms'] for r in ok)
    spill = [r for r in ok if r.get('t_scratch', 0) > 0 or r.get('writelane', 0) > 0]
    print('compute pipelines metered %d (%.2f ms/frame); compiled %d (%.2f ms)' % (len(rows), T, len(ok), To))
    print('with any spill: %d pipelines, %.2f ms (%.0f%% of compiled time)' % (len(spill), sum(r['ms'] for r in spill), 100 * sum(r['ms'] for r in spill) / max(To, 1e-9)))
    vg = [r for r in ok if r.get('o_vgprs')]
    if vg:
        wsum = sum(r['ms'] for r in vg)
        print('time-weighted VGPRs: console %.0f, translated %.0f; SGPRs translated %.0f' % (
            sum(r['ms'] * r['o_vgprs'] for r in vg) / wsum, sum(r['ms'] * r['t_vgprs'] for r in vg) / wsum, sum(r['ms'] * r['t_sgprs'] for r in vg) / wsum))
        print('time-weighted instruction ratio translated/console %.2f; spill-traffic share of translated instructions %.1f%%' % (
            sum(r['ms'] * r['t_insts'] / max(1, r['o_insts']) for r in vg) / wsum,
            100 * sum(r['ms'] * (r['writelane'] + r['readlane'] + r['scratch_load'] + r['scratch_store']) / max(1, r['t_insts']) for r in vg) / wsum))
    for r in sorted(ok, key=lambda r: -r['ms'])[:20]:
        print('  %5.2f ms  v%-3s->v%-3s s%-3s scratch %-6s wl/rl %4d/%-5d sl %-5d %s' % (r['ms'], r.get('o_vgprs', '?'), r['t_vgprs'], r['t_sgprs'], r['t_scratch'], r['writelane'], r['readlane'], r['scratch_load'], r['name'][:50]))


if __name__ == '__main__':
    main()
