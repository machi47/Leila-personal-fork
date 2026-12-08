"""Split a LEILA_PROFILE schedule profile (profile.txt) by who runs: the title's own code, our runtime (by the
entry the title called and by the innermost function), or the system. Symbolizes leila.exe frames with
llvm-symbolizer and the build's PDB.  usage: profile_split.py profile.txt leila.exe [threads=12]"""
import sys, re, subprocess, collections
SYM = r'C:\Users\machi\AppData\Local\Android\Sdk\ndk\27.0.11902837\toolchains\llvm\prebuilt\windows-x86_64\bin\llvm-symbolizer.exe'
prof, exe = sys.argv[1], sys.argv[2]
nthreads = int(sys.argv[3]) if len(sys.argv) > 3 else 12
threads, stacks = {}, []
rounds = 0
for line in open(prof, encoding='utf-8', errors='replace'):
    if line.startswith('rounds'): rounds = int(line.split()[1])
    elif line.startswith('thread '):
        p = line.rstrip('\n').split(' ', 5)
        threads[int(p[1])] = dict(start=p[2], cpu=int(p[3]), samples=int(p[4]), name=p[5] if len(p) > 5 else '')
    elif line.startswith('stack '):
        _, tid, phase, n, rest = line.rstrip('\n').split(' ', 4)
        stacks.append((int(tid), int(phase), int(n), [f for f in rest.split(';') if f]))
addrs = sorted({f for _, _, _, fr in stacks for f in fr if f.startswith('leila.exe+')})
names = {}
if addrs:
    out = subprocess.run([SYM, '--obj=' + exe, '--relative-address', '--no-inlines', '--functions=linkage' if False else '--functions=short'],
                         input='\n'.join(a.split('+')[1] for a in addrs), capture_output=True, text=True).stdout
    blocks = out.strip('\n').split('\n\n')
    for a, b in zip(addrs, blocks):
        names[a] = b.split('\n')[0]
def nm(f):
    if f.startswith('leila.exe+'): return names.get(f, f)
    return f
def side(f):
    if f.startswith('leila-image-'): return 'title'
    if f.startswith('leila.exe+'): return 'ours'
    return 'system'
def short(s):
    s = re.sub(r'<[^<>]*>', '', s); s = re.sub(r'<[^<>]*>', '', s)
    s = re.sub(r'::closure\$\d+', '', s); s = re.sub(r'::impl\$\d+', '', s)
    return s[:90]
by = collections.defaultdict(lambda: collections.defaultdict(collections.Counter))
tot = collections.Counter()
for tid, phase, n, fr in stacks:
    tot[tid] += n
    sides = [side(f) for f in fr]
    inner = next((i for i, s in enumerate(sides) if s != 'system'), None)
    if inner is None:
        by[tid]['who']['system only'] += n; continue
    who = sides[inner]
    sysfirst = inner > 0
    if who == 'title':
        by[tid]['who']['title code' + (' (in system call)' if sysfirst else '')] += n
        by[tid]['title'][fr[inner]] += n
    else:
        # entry: outermost of the run of our frames that includes inner, i.e. the frame just inside a title frame
        j = inner
        while j + 1 < len(fr) and sides[j + 1] != 'title':
            j += 1
        called_by_title = j + 1 < len(fr)
        entry = short(nm(fr[j])) if called_by_title else '(our own thread)'
        # innermost of ours
        by[tid]['who']['ours' + (' waiting/syscall' if sysfirst else ' running')] += n
        by[tid]['entry'][entry] += n
        by[tid]['inner'][short(nm(fr[inner])) + (' -> sys' if sysfirst else '')] += n
window_s = rounds * 0.005
print('rounds %d (~%.0f s at 5 ms)' % (rounds, window_s))
order = sorted(threads, key=lambda t: -threads[t]['cpu'])[:nthreads]
for tid in order:
    t = threads[tid]; n = tot[tid] or 1
    print('\n== thread %d %s %s: cpu %.1f s (%.0f%% of a core), %d samples' % (tid, t['name'] or '(title)', t['start'], t['cpu'] / 1000, 100 * t['cpu'] / 1000 / max(window_s, 1e-9), n))
    for k, c in by[tid]['who'].most_common(): print('   %5.1f%% %s' % (100 * c / n, k))
    if by[tid]['entry']:
        print('   entries the title called (or our thread):')
        for k, c in by[tid]['entry'].most_common(12): print('     %5.1f%% %s' % (100 * c / n, k))
        print('   innermost of ours:')
        for k, c in by[tid]['inner'].most_common(14): print('     %5.1f%% %s' % (100 * c / n, k))
    if by[tid]['title']:
        print('   title code, top:')
        for k, c in by[tid]['title'].most_common(6): print('     %5.1f%% %s' % (100 * c / n, k))
