"""Weighted instruction-mix delta, translated (RGA gfx1100) minus console original, over the census's top compute shaders.

usage: mix_delta.py CENSUS.csv TRANS_DIR [top_n]
Compiles each TRANS_DIR/<hash>.dxil with the census root signature, dumps the console ISA, and prints per-mnemonic
(translated - original) counts weighted by the pipeline's measured ms (per-frame GPU time share).
"""
import csv, os, re, subprocess, sys, collections, tempfile
DXC = r'D:\Dev\tools\dxc\dxc_2026_11_26\bin\x64\dxc.exe'
RGA = r'D:\Dev\tools\rdts\RadeonDeveloperToolSuite-2026-10-02-1872\rga.exe'
DUMP = r'D:\Dev\leila-target-r6\release\examples\isa_dump.exe'
SH = r'D:\Dev\leila-bench\shaders-r6'
census, trans = sys.argv[1], sys.argv[2]
top = int(sys.argv[3]) if len(sys.argv) > 3 else 29
work = tempfile.mkdtemp(prefix='mix')
SKIP = {'s_delay_alu', 's_code_end', 's_nop', 's_waitcnt_depctr', 'v_nop', 's_clause', 's_set_inst_prefetch_distance'}
def norm(n):
    n = re.sub(r'_e(32|64)$', '', n)
    return n
def mix_trans(path):
    c = collections.Counter()
    for l in open(path, errors='replace'):
        l = l.strip()
        if l.startswith('v_dual_'):
            for p in re.findall(r'v_dual_(\w+)', l): c[norm('v_' + p)] += 1
            continue
        m = re.match(r'([sv]_\w+|buffer_\w+|tbuffer_\w+|image_\w+|global_\w+|ds_\w+|scratch_\w+|flat_\w+)\b', l)
        if m and m.group(1) not in SKIP: c[norm(m.group(1))] += 1
    return c
def mix_orig(text):
    c = collections.Counter()
    for l in text.splitlines():
        m = re.match(r'\s+[0-9a-f]+: ([a-z_0-9]+)', l)
        if m and m.group(1) not in SKIP: c[norm(m.group(1))] += 1
    return c
tot = collections.Counter(); wsum = 0
for r in list(csv.DictReader(open(census)))[:top]:
    h, ms = r['hash'], float(r['ms'])
    dxil = os.path.join(trans, h + '.dxil')
    if not os.path.exists(dxil): continue
    ll = subprocess.run([DXC, '-dumpbin', dxil], capture_output=True, text=True).stdout
    cb = re.search(r'\[(\d+) x i8\]', ll); dw = max(1, int(cb.group(1)) // 4) if cb else 1
    smp = len(set(re.findall(r'sampler\s+NA\s+NA\s+S\d+\s+s(\d+)', ll)))
    rs = 'RootFlags(CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED | SAMPLER_HEAP_DIRECTLY_INDEXED), RootConstants(num32BitConstants=%d, b0)' % dw
    if smp: rs += ', DescriptorTable(Sampler(s0, numDescriptors=%d))' % smp
    src = os.path.join(work, h + '.rs.hlsl'); open(src, 'w').write('#define RS "%s"\n' % rs)
    rsb = os.path.join(work, h + '.rs.bin'); subprocess.run([DXC, '-T', 'rootsig_1_1', '-E', 'RS', src, '-Fo', rsb], capture_output=True)
    isa = os.path.join(work, h + '_isa.txt')
    subprocess.run([RGA, '-s', 'dx12', '-c', 'gfx1100', '--cs-blob', dxil, '--rs-bin', rsb, '--isa', isa], capture_output=True)
    f = os.path.join(work, 'gfx1100_' + h + '_isa_comp.txt')
    if not os.path.exists(f): continue
    t = mix_trans(f)
    o = mix_orig(subprocess.run([DUMP, os.path.join(SH, h + '.compute.cdxil')], capture_output=True, text=True).stdout)
    n_o = sum(o.values())
    if n_o == 0: continue
    for k in set(t) | set(o):
        tot[k] += ms * (t[k] - o[k]) / n_o   # extra instructions per original instruction, time-weighted
    wsum += ms
print('time-weighted extra instructions per console instruction (sum over mnemonics = bloat - 1):')
print('total %.3f' % (sum(tot.values()) / wsum))
for k, v in sorted(tot.items(), key=lambda kv: -kv[1])[:30]: print('%+7.3f %s' % (v / wsum, k))
print('...most reduced:')
for k, v in sorted(tot.items(), key=lambda kv: kv[1])[:8]: print('%+7.3f %s' % (v / wsum, k))
