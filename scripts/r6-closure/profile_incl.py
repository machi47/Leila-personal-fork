"""Inclusive sample share per function (each function once per sample) for chosen threads of a LEILA_PROFILE schedule profile.
usage: profile_incl.py profile.txt leila.exe tid[,tid] [top=40] [filter-substring]"""
import sys, re, subprocess, collections
SYM = r'C:\Users\machi\AppData\Local\Android\Sdk\ndk\27.0.11902837\toolchains\llvm\prebuilt\windows-x86_64\bin\llvm-symbolizer.exe'
prof, exe, tids = sys.argv[1], sys.argv[2], {int(t) for t in sys.argv[3].split(',')}
top = int(sys.argv[4]) if len(sys.argv) > 4 else 40
flt = sys.argv[5] if len(sys.argv) > 5 else None
stacks = []
for line in open(prof, encoding='utf-8', errors='replace'):
    if line.startswith('stack '):
        _, tid, ph, n, rest = line.rstrip('\n').split(' ', 4)
        if int(tid) in tids: stacks.append((int(n), [f for f in rest.split(';') if f]))
addrs = sorted({f for _, fr in stacks for f in fr if f.startswith('leila.exe+')})
out = subprocess.run([SYM, '--obj=' + exe, '--relative-address', '--functions=short'], input='\n'.join(a.split('+')[1] for a in addrs), capture_output=True, text=True).stdout
names = {}
for a, b in zip(addrs, out.strip('\n').split('\n\n')):
    ls = b.split('\n'); names[a] = [ls[i] for i in range(0, len(ls), 2)]  # inlined chain, innermost first
def short(s):
    for _ in range(3): s = re.sub(r'<[^<>]*>', '', s)
    s = re.sub(r'::closure\$\d+', '', s); s = re.sub(r'::impl\$\d+', '', s)
    return s[:100]
incl = collections.Counter(); tot = 0
for n, fr in stacks:
    tot += n; seen = set()
    for f in fr:
        for name in (names.get(f, [f]) if f.startswith('leila.exe+') else [re.sub(r'\+0x[0-9a-f]+$', '', f)]):
            s = short(name)
            if s not in seen: seen.add(s); incl[s] += n
print('samples', tot)
for k, v in incl.most_common(400):
    if flt and flt not in k: continue
    if top <= 0: break
    top -= 1
    print('%5.1f%% %s' % (100 * v / tot, k))
