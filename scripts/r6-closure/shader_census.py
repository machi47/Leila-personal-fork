"""Translation-overhead census of the title's costliest shaders.

usage: shader_census.py METER_STDERR SHADER_DIR OUT.csv [top_n]
For each compute pipeline in the card meter's per-pipeline list (LEILA_CARD_METER_PIPELINES), compare the
console's original machine code (isa_dump example over the saved .cdxil) with what the AMD compiler makes of
Leila's translation (.dxil compiled by RGA for gfx1100): instruction counts, VGPRs, selects, and the original's
patterns that the translation expands (v_movrel*, v_mul_legacy_f32, exec-mask waterfalls).
"""
import csv, os, re, subprocess, sys, tempfile
DXC = r'D:\Dev\tools\dxc\dxc_2026_11_26\bin\x64\dxc.exe'
RGA = r'D:\Dev\tools\rdts\RadeonDeveloperToolSuite-2026-10-02-1872\rga.exe'
DUMP = r'D:\Dev\leila-target-r6\release\examples\isa_dump.exe'
meter, shaders, out = sys.argv[1], sys.argv[2], sys.argv[3]
top = int(sys.argv[4]) if len(sys.argv) > 4 else 40
# Optional: a folder of translations <hash16>.dxil (emit_one output) to score instead of the runtime's.
trans_dir = sys.argv[5] if len(sys.argv) > 5 else None
work = tempfile.mkdtemp(prefix='census')
import atexit, shutil
atexit.register(shutil.rmtree, work, True)

rows = []
text = open(meter, encoding='utf-8', errors='replace').read().splitlines()
last = max(i for i, l in enumerate(text) if 'card pipelines over' in l)
for l in text[last + 1:last + 1 + 400]:
    m = re.search(r'card pipeline\s+([\d.]+) ms a frame,\s+([\d.]+) bindings\s+([\d.]+) draws/dispatches a frame: (\S+).*\[compute ([0-9a-f]{16})\]', l)
    if m:
        rows.append((float(m.group(1)), float(m.group(3)), m.group(4), m.group(5)))
rows = rows[:top]

def original(h):
    p = subprocess.run([DUMP, os.path.join(shaders, h + '.compute.cdxil')], capture_output=True, text=True)
    t = p.stdout
    head = re.search(r'wave64=(\w+) vgprs=(\d+) instructions=(\d+)', t)
    return dict(o_wave64=head.group(1) if head else '', o_vgprs=int(head.group(2)) if head else 0,
                o_insts=int(head.group(3)) if head else 0,
                o_movrel=len(re.findall(r'[vs]_movrel', t)), o_mul_legacy=len(re.findall(r'_legacy_f32', t)),
                o_cndmask=len(re.findall(r'v_cndmask', t)), o_readfirstlane=len(re.findall(r'readfirstlane', t)))

def translated(h):
    dxil = os.path.join(trans_dir, h + '.dxil') if trans_dir else os.path.join(shaders, h + '.compute.dxil')
    ll = subprocess.run([DXC, '-dumpbin', dxil], capture_output=True, text=True).stdout
    cb = re.search(r'\[(\d+) x i8\]', ll)
    dwords = max(1, int(cb.group(1)) // 4) if cb else 1
    samplers = len(set(re.findall(r'sampler\s+NA\s+NA\s+S\d+\s+s(\d+)', ll)))
    rs = 'RootFlags(CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED | SAMPLER_HEAP_DIRECTLY_INDEXED), RootConstants(num32BitConstants=%d, b0)' % dwords
    if samplers:
        rs += ', DescriptorTable(Sampler(s0, numDescriptors=%d))' % samplers
    src = os.path.join(work, h + '.rs.hlsl'); open(src, 'w').write('#define RS "%s"\n' % rs)
    rsb = os.path.join(work, h + '.rs.bin')
    subprocess.run([DXC, '-T', 'rootsig_1_1', '-E', 'RS', src, '-Fo', rsb], capture_output=True)
    isa = os.path.join(work, h + '_isa.txt'); st = os.path.join(work, h + '_st.txt')
    subprocess.run([RGA, '-s', 'dx12', '-c', 'gfx1100', '--cs-blob', dxil, '--rs-bin', rsb, '--isa', isa, '-a', st], capture_output=True)
    isaf = os.path.join(work, 'gfx1100_' + h + '_isa_comp.txt'); stf = os.path.join(work, 'gfx1100_' + h + '_st_comp.txt')
    if not os.path.exists(isaf):
        return dict(t_insts=-1)
    lines = [l.strip() for l in open(isaf, errors='replace') if re.match(r'\s+[sv]_|\s+(buffer|image|global|ds|flat|scratch)_', l)]
    real = [l for l in lines if not l.startswith('s_delay_alu') and not l.startswith('s_nop')]
    stats = list(csv.reader(open(stf)))
    s = dict(zip(stats[0], stats[1])) if len(stats) > 1 else {}
    return dict(t_insts=len(real), t_vgprs=int(s.get('USED_VGPRs', 0)), t_sgprs=int(s.get('USED_SGPRs', 0)),
                t_scratch=int(s.get('SCRATCH_MEM', 0)), t_cndmask=sum(l.startswith('v_cndmask') for l in real),
                t_scalar_select=sum(l.startswith(('s_cselect', 's_cmp')) for l in real),
                t_dxil_select=ll.count(' select '), t_dxil_kb=os.path.getsize(dxil) // 1024)

with open(out, 'w', newline='') as f:
    w = None
    for ms, calls, name, h in rows:
        r = dict(ms=ms, calls=calls, name=name, hash=h)
        r.update(original(h)); r.update(translated(h))
        r['bloat'] = round(r['t_insts'] / r['o_insts'], 2) if r.get('o_insts') and r.get('t_insts', -1) > 0 else ''
        if w is None:
            w = csv.DictWriter(f, fieldnames=list(r.keys())); w.writeheader()
        w.writerow(r); f.flush()
        print('%5.2f ms %-48s orig %5d  trans %5d  x%s  movrel %d legacy %d  cnd %d->%d  vgpr %d->%d scratch %s' % (
            ms, name[:48], r['o_insts'], r['t_insts'], r['bloat'], r['o_movrel'], r['o_mul_legacy'], r['o_cndmask'],
            r.get('t_cndmask', 0), r['o_vgprs'], r.get('t_vgprs', 0), r.get('t_scratch', '')))

# Weighted summary: GPU ms of these pipelines scaled by translated instruction count; spills shown apart.
done = [r for r in csv.DictReader(open(out)) if int(r['t_insts']) > 0]
ms = sum(float(r['ms']) for r in done)
wi = sum(float(r['ms']) * int(r['t_insts']) / int(r['o_insts']) for r in done) / ms
print('SUMMARY pipelines=%d ms=%.2f weighted_bloat=%.3f translated_insts=%d spill_kb_total=%.1f vgpr256=%d' % (
    len(done), ms, wi, sum(int(r['t_insts']) for r in done), sum(int(r['t_scratch'] or 0) for r in done) / 1024,
    sum(int(r['t_vgprs']) >= 256 for r in done)))
