"""Samples under a function in a folded profile: children one level down and innermost frames.
usage: folded_under.py file.folded substring [depth=1] [top=25]"""
import sys, collections, re
path, want = sys.argv[1], sys.argv[2]
depth = int(sys.argv[3]) if len(sys.argv) > 3 else 1
top = int(sys.argv[4]) if len(sys.argv) > 4 else 25
short = lambda f: re.sub(r'<.*', '', f)[:110]
total = under = 0
kids, inner = collections.Counter(), collections.Counter()
for line in open(path, encoding='utf-8', errors='replace'):
    stack, _, n = line.rstrip('\n').rpartition(' ')
    n = int(n); total += n
    fr = stack.split(';')
    idx = [i for i, f in enumerate(fr) if want in f]
    if not idx: continue
    i = idx[0]  # outermost occurrence
    under += n
    kid = ' > '.join(short(f) for f in fr[i + 1:i + 1 + depth]) or '(self)'
    kids[kid] += n
    inner[short(fr[-1])] += n
print(f'{under} of {total} samples ({100*under/total:.2f}%) under {want}')
print('-- children'); [print(f'  {100*c/under:6.2f}%  {k}') for k, c in kids.most_common(top)]
print('-- innermost'); [print(f'  {100*c/under:6.2f}%  {k}') for k, c in inner.most_common(top)]
