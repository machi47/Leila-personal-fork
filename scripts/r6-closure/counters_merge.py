"""Merge per-slice, per-counter replay CSVs (counters_g_<a>_<b>_<Counter>.csv) into one row per command.

usage: counters_merge.py DIR OUT.csv
Each input has sample,kind,what,GPUTime,<Counter>; rows of the same slice join on sample id. GPUTime is averaged
over the runs that measured it.
"""
import csv, glob, os, re, sys, collections


def main():
    d, out = sys.argv[1], sys.argv[2]
    rows = collections.OrderedDict()
    counters = []
    for path in sorted(glob.glob(os.path.join(d, 'counters_g_*.csv'))):
        m = re.match(r'counters_g_(\d+)_(\d+)_(\w+)\.csv', os.path.basename(path))
        if not m:
            continue
        sl, counter = '%s-%s' % (m.group(1), m.group(2)), m.group(3)
        if counter not in counters:
            counters.append(counter)
        lines = open(path, encoding='utf-8').read().splitlines()
        head = lines[0].split(',')
        for line in lines[1:]:
            # kind may hold commas and is unquoted: sample,<kind...>,"what",<numbers>
            q1, q2 = line.index(',"'), line.rindex('",')
            sample, kind = line[:q1].split(',', 1)
            what = line[q1 + 2:q2]
            nums = line[q2 + 2:].split(',')
            r = dict(zip(head[3:], nums), sample=sample, kind=kind, what=what)
            key = (sl, int(r['sample']))
            e = rows.setdefault(key, {'sample': '%s:%s' % key, 'kind': r['kind'], 'what': r['what'], 'times': []})
            e['times'].append(float(r['GPUTime']))
            e[counter] = r.get(counter, '')
    with open(out, 'w', newline='', encoding='utf-8') as f:
        w = csv.writer(f)
        w.writerow(['sample', 'kind', 'what', 'GPUTime'] + counters)
        for e in rows.values():
            w.writerow([e['sample'], e['kind'], e['what'], sum(e['times']) / len(e['times'])] + [e.get(c, '') for c in counters])
    print('%d commands, counters %s -> %s' % (len(rows), ','.join(counters), out))


if __name__ == '__main__':
    main()
