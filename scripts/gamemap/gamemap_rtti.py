"""MSVC RTTI type names (.?AV/.?AU) and categorized strings from an executable's plaintext sections."""
import re, sys, collections, json
data = open(sys.argv[1], 'rb').read()
rtti = sorted(set(m.decode() for m in re.findall(rb'\.\?A[VU]([A-Za-z0-9_@?$<>,]{3,200}?)@@', data)))
def demangle(s):  # Name@ns1@ns2 -> ns2::ns1::Name (templates left mangled)
    parts = [p for p in s.split('@') if p]
    return '::'.join(reversed(parts))
types = [demangle(t) for t in rtti]
ns = collections.Counter(t.split('::')[0] if '::' in t else '(global)' for t in types)
print('RTTI types', len(types)); print('top namespaces:', ns.most_common(25))
strs = [m.decode() for m in re.findall(rb'[ -~]{6,200}', data)]
paths = sorted(set(s for s in strs if re.search(r'\.(rpf|ttpf|ytd|ydr|yft|ymap|ytyp|ybn|ycd|meta|xml|dat|ttdb)\b', s, re.I)))
print('path-like strings', len(paths)); print('\n'.join(paths[:60]))
json.dump({'types': types, 'paths': paths}, open(sys.argv[2], 'w'), indent=0)
