import re, subprocess, collections, sys
SYM = r'C:\Users\machi\AppData\Local\Android\Sdk\ndk\27.0.11902837\toolchains\llvm\prebuilt\windows-x86_64\bin\llvm-symbolizer.exe'
prof, exe, tid, wants = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4].split(',')
BS = chr(92)
st = []
for line in open(prof, encoding='utf-8', errors='replace'):
    if line.startswith('stack ' + tid + ' '):
        _, t, ph, n, rest = line.rstrip('\n').split(' ', 4); st.append((int(n), [f for f in rest.split(';') if f]))
addrs = sorted({f for _, fr in st for f in fr if f.startswith('leila.exe+')})
out = subprocess.run([SYM, '--obj=' + exe, '--relative-address', '--functions=short'], input='\n'.join(a.split('+')[1] for a in addrs), capture_output=True, text=True).stdout
names = {}
for a, b in zip(addrs, out.strip('\n').split('\n\n')):
    ls = b.split('\n'); names[a] = [ls[i] + ' @' + ls[i + 1].split(BS)[-1] for i in range(0, len(ls) - 1, 2)]
def sh(s):
    for _ in range(3): s = re.sub(r'<[^<>]*>', '', s)
    return re.sub(r'::impl\$\d+', '', s)[:120]
tot = sum(n for n, _ in st)
for want in wants:
    c = collections.Counter()
    for n, fr in st:
        flat = []
        for f in fr: flat += [sh(x) for x in names.get(f, [f])] if f.startswith('leila.exe+') else [f.split('+')[0]]
        idx = [i for i, s in enumerate(flat) if want in s]
        if not idx: continue
        i = max(idx)
        callers = [s for s in flat[i + 1:] if not s.startswith(('std::', 'core::', 'alloc::'))][:3]
        c[' <- '.join(callers)] += n
    print(want)
    for k, v in c.most_common(12): print('  %5.1f%% %s' % (100 * v / tot, k))
