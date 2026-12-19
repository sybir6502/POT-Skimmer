#!/usr/bin/env python3
"""Why did we miss stations that nearby RBN skimmers spotted?

usage: missed.py --rbn rbn.txt --spots spots.txt --channels chan.txt \\
                 --meta iq.cs16.meta --band 7001.1-7054.9

chan.txt is written by `skimmer decode` with SKIMMER_CHANNEL_LOG=chan.txt
(one closed channel per line: end time, kHz, WPM, SNR, text).

For every *near* RBN station (see rbn_eval.py) that we did not spot
correctly, the channels within 0.15 kHz are examined:
  no channel  nothing decoded there
  in text     the call is in the decoded text, but was not spotted
  close       a word in the text is 1-2 edits away from the call
  garbled     a channel exists, the call is not recognisable
For garbled channels our speed is compared with the speed RBN reports.
"""
import argparse
import re
import statistics as st
import sys
from collections import Counter, defaultdict

sys.path.insert(0, __file__.rsplit("/", 1)[0])
from rbn_eval import DEFAULT_NEAR, SPOT, read_meta  # noqa: E402


def edits(a, b):
    """Levenshtein distance."""
    prev = list(range(len(b) + 1))
    for i, ca in enumerate(a, 1):
        cur = [i]
        for j, cb in enumerate(b, 1):
            cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (ca != cb)))
        prev = cur
    return prev[-1]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for k in ("rbn", "spots", "channels", "meta", "band"):
        ap.add_argument("--" + k, required=True)
    ap.add_argument("--verbose", action="store_true")
    a = ap.parse_args()
    lo, hi = map(float, a.band.split("-"))
    t0, t1 = read_meta(a.meta)
    near_rx = re.compile(DEFAULT_NEAR)

    by_call = defaultdict(list)
    for line in open(a.rbn, encoding="latin1"):
        t, _, s = line.partition("\t")
        m = SPOT.search(s)
        if not m or (m.group(4) or "CW") != "CW":
            continue
        t, f = float(t), float(m.group(2))
        if t0 <= t <= t1 and lo <= f <= hi:
            by_call[m.group(3)].append((t, m.group(1).replace("-#", ""), f, int(m.group(5)), int(m.group(6))))
    near = {}
    for call, rs in by_call.items():
        f = st.median(r[2] for r in rs)
        rs = [r for r in rs if abs(r[2] - f) <= 0.5]
        sk = {r[1] for r in rs}
        if len(sk) >= 2 and len({s for s in sk if near_rx.match(s)}) >= 2:
            near[call] = dict(f=f, t=min(r[0] for r in rs), wpm=st.median(r[4] for r in rs),
                              snr=st.median(r[3] for r in rs if near_rx.match(r[1])))

    ours = {}
    for line in open(a.spots, encoding="latin1"):
        m = SPOT.search(line)
        if m:
            ours.setdefault(m.group(3), []).append(float(m.group(2)))

    chans = []
    for line in open(a.channels, encoding="latin1"):
        p = line.rstrip("\n").split("\t")
        if len(p) >= 4:
            chans.append((float(p[0]), float(p[1]), float(p[2]), float(p[3]), p[4] if len(p) > 4 else ""))

    cats = Counter()
    ratios = []
    rows = []
    for call, s in sorted(near.items(), key=lambda x: x[1]["f"]):
        if any(abs(f - s["f"]) <= 1.0 for f in ours.get(call, [])):
            cats["spotted"] += 1
            continue
        cs = [c for c in chans if abs(c[1] - s["f"]) <= 0.15 and c[0] >= s["t"] - 60]
        text = " ".join(c[4] for c in cs)
        words = set(re.findall(r"[A-Z0-9/]{3,}", text))
        if not cs:
            cat = "no channel"
        elif call in words or call in text.replace(" ", ""):
            cat = "in text"
        elif any(edits(call, w) <= 2 for w in words if abs(len(w) - len(call)) <= 2):
            cat = "close"
        else:
            cat = "garbled"
        cats[cat] += 1
        wpm = st.median(c[2] for c in cs) if cs else None
        if cat == "garbled" and wpm:
            ratios.append(wpm / s["wpm"])
        rows.append((s["f"], call, cat, s["wpm"], wpm, s["snr"], max((c[3] for c in cs), default=None), text[:70]))

    total = sum(cats.values())
    print(f"near stations: {total}")
    for k in ("spotted", "in text", "close", "garbled", "no channel"):
        print(f"  {k:<11}{cats[k]:4d}  ({100 * cats[k] / total:.0f}%)")
    if ratios:
        hi_ = sum(1 for r in ratios if r > 1.3)
        lo_ = sum(1 for r in ratios if r < 0.77)
        print(f"\ngarbled channels: our WPM / RBN WPM median {st.median(ratios):.2f}; "
              f"too fast (>1.3x) {hi_}, too slow (<0.77x) {lo_}, about right {len(ratios) - hi_ - lo_}")
    if a.verbose:
        print(f"\n{'kHz':>8}  {'call':<10}{'why':<11}{'RBN wpm':>8}{'our wpm':>8}{'RBN snr':>8}{'our snr':>8}  text")
        for f, call, cat, rw, ow, rs, os_, text in rows:
            print(f"{f:8.1f}  {call:<10}{cat:<11}{rw:8.0f}{(f'{ow:.0f}' if ow else '-'):>8}{rs:8.0f}"
                  f"{(f'{os_:.0f}' if os_ is not None else '-'):>8}  {text}")


if __name__ == "__main__":
    main()
