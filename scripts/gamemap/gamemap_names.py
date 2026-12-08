"""Shader entry-point names found in plaintext regions of an archive; grouped by stage prefix and family."""
import re, sys, collections, json
data = open(sys.argv[1], 'rb').read()
names = re.findall(rb'\b((?:VS|PS|CS|GS|HS|DS|MS|AS|LIB|RG|CHS|MISS|AHS)_[A-Za-z0-9_]{3,120})', data)
uniq = collections.Counter(n.decode() for n in names)
print('occurrences', len(names), 'unique', len(uniq))
stage = collections.Counter(n.split('_', 1)[0] for n in uniq)
print('by stage:', dict(stage.most_common()))
def family(n):
    body = n.split('_', 1)[1]
    body = re.sub(r'_[0-9a-f]{8}(_.*)?$', '', body)       # drop hash suffix and wrapper tags
    return re.split(r'(?<=[a-z0-9])(?=[A-Z])', body)[0]    # first CamelCase word
fam = collections.Counter(family(n) for n in uniq)
print('families (first word), top 60:')
for f, c in fam.most_common(60): print('  %5d %s' % (c, f))
json.dump(sorted(uniq), open(sys.argv[2], 'w'), indent=0)
