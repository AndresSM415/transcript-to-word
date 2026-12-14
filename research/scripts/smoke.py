import json, sys, time
from pathlib import Path
from transcript_formatter import pipeline
ROOT = Path(__file__).resolve().parents[1]
_, sents = json.loads((ROOT / "work/sents-XRmUMJJrAik.json").read_text())
for m in sys.argv[1:]:
    pipeline.MODEL = ROOT / "vendor/models" / m
    t0 = time.time()
    with pipeline.Llm() as llm:
        t1 = time.time()
        b = llm.breaks(sents[:35])
    print(f"{m}: load {t1-t0:.0f}s, window {time.time()-t1:.0f}s -> starts {[x+1 for x in b]}", flush=True)
