"""Callees (one level in) of a function across sampled stacks. usage: profile_callees.py profile.txt leila.exe tid substring [depth=1]"""
import sys, re, subprocess, collections
SYM = r'C:\Users\machi\AppData\Local\Android\Sdk\ndk\27.0.11902837\toolchains\llvm\prebuilt\windows-x86_64\bin\llvm-symbolizer.exe'
prof, exe, tid, want = sys.argv[1], sys.argv[2], int(sys.argv[3]), sys.argv[4]
depth = int(sys.argv[5]) if len(sys.argv) > 5 else 1
stacks = []
for line in open(prof, encoding='utf-8', errors='replace'):
    if line.startswith('stack %d ' % tid):
        _, t, ph, n, rest = line.rstrip('\n').split(' ', 4); stacks.append((int(n), [f for f in rest.split(';') if f]))
addrs = sorted({f for _, fr in stacks for f in fr if f.startswith('leila.exe+')})
out = subprocess.run([SYM, '--obj=' + exe, '--relative-address', '--functions=short'], input='\n'.join(a.split('+')[1] for a in addrs), capture_output=True, text=True).stdout
names = {}
for a, b in zip(addrs, out.strip('\n').split('\n\n')):
    ls = b.split('\n'); names[a] = [ls[i] for i in range(0, len(ls), 2)]
def short(s):
    for _ in range(3): s = re.sub(r'<[^<>]*>', '', s)
    return re.sub(r'::impl\$\d+', '', s)[:110]
tot = sum(n for n, _ in stacks); c = collections.Counter(); inside = 0
for n, fr in stacks:
    flat = []
    for f in fr:
        flat += [short(x) for x in names.get(f, [f])] if f.startswith('leila.exe+') else [re.sub(r'\+0x[0-9a-f]+$', '', f)]
    idx = [i for i, s in enumerate(flat) if want in s]
    if not idx: continue
    i = max(idx); inside += n
    path = ' <- '.join(reversed(flat[max(0, i - depth):i])) if i > 0 else '(self)'
    c[path] += n
print('%s: %.1f%% of %d samples' % (want, 100 * inside / tot, tot))
for k, v in c.most_common(30): print('  %5.1f%% %s' % (100 * v / tot, k))
