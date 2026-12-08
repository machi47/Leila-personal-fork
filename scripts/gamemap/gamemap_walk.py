"""Metadata-only map of the game install: every file's path and size (no contents read)."""
import os, collections, json, sys
root = sys.argv[1]; out = sys.argv[2]
by_ext = collections.Counter(); n_ext = collections.Counter(); by_dir = collections.Counter(); files = []
for dp, dn, fn in os.walk(root):
    for f in fn:
        p = os.path.join(dp, f)
        try: sz = os.path.getsize(p)
        except OSError: continue
        rel = os.path.relpath(p, root).replace(os.sep, '/')
        ext = os.path.splitext(f)[1].lower() or '(none)'
        by_ext[ext] += sz; n_ext[ext] += 1
        parts = rel.split('/')
        by_dir['/'.join(parts[:2]) if len(parts) > 2 else parts[0]] += sz
        files.append((rel, sz))
json.dump(files, open(out, 'w'))
G = 1 << 30
print('files', len(files), 'total %.1f GB' % (sum(s for _, s in files) / G))
print('-- by extension')
for e, s in by_ext.most_common(20): print('%8.2f GB %7d %s' % (s / G, n_ext[e], e))
print('-- by folder (2 levels)')
for t, s in by_dir.most_common(30): print('%8.2f GB %s' % (s / G, t))
