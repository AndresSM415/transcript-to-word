"""Score a paragraphed text against a reference list of paragraph-start sentence numbers.

A predicted break counts as correct if it is within +-1 sentence of a reference break.
usage: uv run python scripts/score.py work/sents-ID.json work/reference-ID.json work/bench-*.txt
"""
import json, sys
from pathlib import Path

_, sents = json.loads(Path(sys.argv[1]).read_text())
ref = set(json.loads(Path(sys.argv[2]).read_text())) - {1}

def starts_of(txt):
    pars = [p for p in Path(txt).read_text().split("\n\n") if p.strip()]
    starts, i = [], 0
    for p in pars:
        starts.append(i + 1)
        # count how many reference sentences this paragraph consumed
        n, acc = 0, ""
        while i + n < len(sents) and len(acc) < len(p):
            acc = (acc + " " + sents[i + n]).strip(); n += 1
        i += n
    return set(starts) - {1}, len(pars)

def match(a, b, tol=1):
    used, hit = set(), 0
    for x in sorted(a):
        for y in ((x, x - 1, x + 1) if tol else (x,)):
            if y in b and y not in used:
                used.add(y); hit += 1; break
    return hit

for f in sys.argv[3:]:
    pred, npar = starts_of(f)
    out = []
    for tol in (0, 1):
        hit = match(pred, ref, tol)
        p, r = hit / max(len(pred), 1), hit / len(ref)
        out.append(2 * p * r / max(p + r, 1e-9))
    print(f"{Path(f).stem:40s} paragraphs {npar:3d}  F1 exact {out[0]:.0%}  F1 +-1 {out[1]:.0%}")
