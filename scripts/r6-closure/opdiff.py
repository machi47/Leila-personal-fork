import re, subprocess, collections, sys
DUMP = r'D:\Dev\leila-target-r6\release\examples\isa_dump.exe'
h, ours = sys.argv[1], sys.argv[2]
con = subprocess.run([DUMP, r'D:\Dev\leila-bench\rec\f111\containers' + chr(92) + h + '.cdxil'], capture_output=True, text=True).stdout
def ops(t):
    c = collections.Counter()
    for m in re.finditer(r'^\s*(?:[0-9a-f]+:\s+)?([vs]_[a-z0-9_]+|buffer_[a-z0-9_]+|ds_[a-z0-9_]+|global_[a-z0-9_]+|image_[a-z0-9_]+|tbuffer_[a-z0-9_]+|scratch_[a-z0-9_]+)', t, re.M):
        op = re.sub(r'_e(32|64)$', '', m.group(1)); c[op] += 1
    return c
a, b = ops(con), ops(open(ours, errors='replace').read())
print('console %d  ours %d' % (sum(a.values()), sum(b.values())))
d = sorted(set(a) | set(b), key=lambda k: -(b[k] - a[k]))
for k in d[:28]: print('  %+5d  %-28s con %4d  ours %4d' % (b[k] - a[k], k, a[k], b[k]))
