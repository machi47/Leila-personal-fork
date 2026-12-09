"""Card idle, attributed: where the card has nothing to run, what our submitting thread is doing at that moment.

Reads the Chrome trace our runtime writes with LEILA_TIMELINE (diagnostics build). The card's work is thread 0;
every gap between its busy intervals is charged to the innermost span or wait of the submitting thread
(leila-submit) that covers the middle of the gap. Waits carry their call site.

Usage: python -I card_gaps.py <timeline.json> [--min-us 20] [--thread leila-submit]
"""
import json
import sys
from collections import Counter, defaultdict


def main(argv):
    path = argv[1]
    opt = {argv[i]: argv[i + 1] for i in range(2, len(argv) - 1) if argv[i].startswith("--")}
    least = float(opt.get("--min-us", "20"))
    who = opt.get("--thread", "leila-submit")
    events = json.load(open(path, encoding="utf-8"))["traceEvents"]
    names = {e["tid"]: e["args"]["name"] for e in events if e.get("ph") == "M" and e.get("name") == "thread_name"}
    submit = [tid for tid, n in names.items() if n.startswith(who)]
    card = sorted((e["ts"], e["ts"] + e.get("dur", 0)) for e in events if e.get("tid") == 0 and e.get("ph") == "X")
    frames = sorted(e["ts"] for e in events if e.get("name") == "a frame ends")
    if not card:
        print("no card events")
        return
    busy, gaps = [], []
    s, t = card[0]
    for a, b in card[1:]:
        if a > t:
            busy.append((s, t))
            if a - t >= least:
                gaps.append((t, a))
            s, t = a, b
        else:
            t = max(t, b)
    busy.append((s, t))
    span = card[-1][1] - card[0][0]
    idle = sum(b - a for a, b in gaps)
    nframes = max(len([f for f in frames if card[0][0] <= f <= card[-1][1]]) - 1, 1)
    print(f"{path}: {span / 1e3:.1f} ms of card timeline, {nframes} frames; busy {sum(b - a for a, b in busy) / 1e3:.1f} ms; "
          f"{len(gaps)} gaps of {least:.0f} us or more, {idle / 1e3:.1f} ms ({idle / 1e3 / nframes:.2f} ms a frame)")
    mine = sorted((e["ts"], e["ts"] + e.get("dur", 0), e.get("name", ""), e.get("cat", ""), e.get("args", {}))
                  for e in events if e.get("tid") in submit and e.get("ph") == "X")
    charged = Counter()
    sites = defaultdict(Counter)
    for a, b in gaps:
        mid = (a + b) / 2
        cover = [m for m in mine if m[0] <= mid <= m[1]]
        if not cover:
            charged["(no span of the submitting thread)"] += b - a
            continue
        inner = min(cover, key=lambda m: m[1] - m[0])
        outer = [m[2] for m in sorted(cover, key=lambda m: -(m[1] - m[0]))][:3]
        key = " > ".join(outer) if inner[3] != "wait" else " > ".join(outer[:-1] + [f"wait {inner[4].get('what', '')}"])
        charged[key] += b - a
        if inner[3] == "wait":
            sites[key][inner[4].get("at", "")] += b - a
    print("card idle charged to the submitting thread's state, ms a frame:")
    for k, v in charged.most_common(25):
        print(f"  {v / 1e3 / nframes:6.3f}  {k}")
        for site, w in sites[k].most_common(2):
            print(f"           at {site[:150]}  ({w / 1e3 / nframes:.3f})")
    waits = Counter()
    for a, b, name, cat, args in mine:
        if cat == "wait":
            waits[f"{args.get('what', '')} at {args.get('at', '')[:120]}"] += b - a
    print("the submitting thread's waits, ms a frame:")
    for k, v in waits.most_common(12):
        print(f"  {v / 1e3 / nframes:6.3f}  {k}")


if __name__ == "__main__":
    main(sys.argv)
