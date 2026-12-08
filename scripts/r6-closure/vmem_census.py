"""Vector/scalar memory instruction census: console ISA (isa_dump of the title's container) vs our translation
compiled for gfx1100 (RGA). Static counts per shader; loads counted as instructions and as dwords.
usage: vmem_census.py CONTAINERS_DIR DXIL_DIR WORK_DIR hash[,hash...]
"""
import os, re, sys, subprocess, collections
DXC = r'D:\Dev\tools\dxc\dxc_2026_11_26\bin\x64\dxc.exe'
RGA = r'D:\Dev\tools\rdts\RadeonDeveloperToolSuite-2026-10-02-1872\rga.exe'
DUMP = r'D:\Dev\leila-target-r6\release\examples\isa_dump.exe'
W = {'': 1, 'x2': 2, 'x3': 3, 'x4': 4, 'x8': 8, 'x16': 16}
def classify(text):
    c = collections.Counter()
    for m in re.finditer(r'^\s*(?:[0-9a-f]+:\s+)?([a-z_0-9]+)', text, re.M):
        op = m.group(1)
        if re.match(r'(buffer|tbuffer|global|flat)_load', op) or re.match(r'image_(load|sample|gather|msaa)', op):
            k = 'vmem_load'
            if op.startswith('image_sample') or op.startswith('image_gather'): k = 'image_sample'
            elif op.startswith('image_load'): k = 'image_load'
            elif op.startswith('tbuffer') or 'format' in op: k = 'typed_buffer_load'
            else: k = 'raw_buffer_load'
            c[k] += 1; c['vmem_all'] += 1
            w = re.search(r'dword(x\d+)?|b(32|64|96|128)$', op)
            if w and w.group(0).startswith('dword'): c['load_dwords'] += W.get(w.group(1) or '', 1)
            elif w and w.group(2): c['load_dwords'] += int(w.group(2)) // 32
            else: c['load_dwords'] += 1
        elif re.match(r'(buffer|tbuffer|global|flat|image)_(store|atomic)', op):
            c['vmem_store'] += 1; c['vmem_all'] += 1
        elif re.match(r's_(buffer_)?load', op):
            c['smem'] += 1
        elif op.startswith('ds_'):
            c['lds'] += 1
        elif op.startswith('v_readfirstlane'):
            c['readfirstlane'] += 1
        if re.match(r'[vs]_|buffer_|tbuffer_|image_|global_|ds_|scratch_|flat_', op):
            c['insts'] += 1
    return c
def main():
    cont, dxil, work, hashes = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4].split(',')
    os.makedirs(work, exist_ok=True)
    rs = os.path.join(work, 'rs.bin')
    if not os.path.exists(rs):
        open(os.path.join(work, 'rs.hlsl'), 'w').write('#define RS "RootFlags(CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED | SAMPLER_HEAP_DIRECTLY_INDEXED), RootConstants(num32BitConstants=8, b0)"\n')
        subprocess.run([DXC, '-T', 'rootsig_1_1', '-E', 'RS', os.path.join(work, 'rs.hlsl'), '-Fo', rs], capture_output=True)
    keys = ['insts', 'vmem_all', 'raw_buffer_load', 'typed_buffer_load', 'image_load', 'image_sample', 'load_dwords', 'vmem_store', 'smem', 'lds', 'readfirstlane']
    print('%-18s %-4s ' % ('shader', 'side') + ' '.join('%7s' % k[:7] for k in keys))
    for h in hashes:
        con = subprocess.run([DUMP, os.path.join(cont, h + '.cdxil')], capture_output=True, text=True).stdout
        d = os.path.join(work, h); os.makedirs(d, exist_ok=True)
        for x in os.listdir(d): os.remove(os.path.join(d, x))
        dx = os.path.join(dxil, h + '.dxil')
        ll = subprocess.run([DXC, '-dumpbin', dx], capture_output=True, text=True).stdout
        cb = re.search(r'\[(\d+) x i8\]', ll)
        dwords = max(1, int(cb.group(1)) // 4) if cb else 1
        samplers = len(set(re.findall(r'sampler\s+NA\s+NA\s+S\d+\s+s(\d+)', ll)))
        rsd = 'RootFlags(CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED | SAMPLER_HEAP_DIRECTLY_INDEXED), RootConstants(num32BitConstants=%d, b0)' % dwords
        if samplers: rsd += ', DescriptorTable(Sampler(s0, numDescriptors=%d))' % samplers
        open(os.path.join(d, 'rs.hlsl'), 'w').write('#define RS "%s"' % rsd + chr(10))
        rsb = os.path.join(d, 'rs.bin')
        subprocess.run([DXC, '-T', 'rootsig_1_1', '-E', 'RS', os.path.join(d, 'rs.hlsl'), '-Fo', rsb], capture_output=True)
        subprocess.run([RGA, '-s', 'dx12', '-c', 'gfx1100', '--cs-blob', dx, '--rs-bin', rsb, '--isa', os.path.join(d, 'isa.txt')], capture_output=True, cwd=d)
        f = next((os.path.join(d, x) for x in os.listdir(d) if 'isa' in x and x.endswith('.txt')), None)
        tr = open(f, errors='replace').read() if f else ''
        a, b = classify(con), classify(tr)
        w64 = re.search(r'wave64=(\w+)', con)
        print('%-18s %-4s ' % (h, 'con' + ('64' if w64 and w64.group(1) == 'true' else '32')) + ' '.join('%7d' % a[k] for k in keys))
        print('%-18s %-4s ' % ('', 'ours') + ' '.join('%7d' % b[k] for k in keys))
main()
