"""Compare paragraphing models on the same punctuated sermon.

usage: uv run python scripts/bench.py URL model1.gguf [model2.gguf ...]
"""
import json
import os
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WORK = ROOT / "work"
WORK.mkdir(exist_ok=True)

url, models = sys.argv[1], sys.argv[2:]

from transcript_formatter import pipeline  # noqa: E402

cache = WORK / f"sents-{pipeline.video_id(url)}.json"
if cache.exists():
    title, sents = json.loads(cache.read_text())
else:
    title, text = pipeline.fetch(url)
    sents = pipeline.punctuate(text)
    cache.write_text(json.dumps([title, sents], ensure_ascii=False))
print(f"{len(sents)} sentences", flush=True)

for m in models:
    pipeline.MODEL = ROOT / "vendor" / "models" / m
    t0 = time.time()
    with pipeline.Llm() as llm:
        t_load = time.time() - t0
        pars = pipeline.paragraphs(sents, llm, lambda a, b: None)
    dt = time.time() - t0
    sizes = [len(p) for p in pars]
    out = WORK / f"bench-{Path(m).stem}.txt"
    out.write_text("\n\n".join(" ".join(p) for p in pars))
    print(f"{m}: {dt:.0f}s (load {t_load:.0f}s), {len(pars)} paragraphs, "
          f"sentences/par min {min(sizes)} max {max(sizes)} avg {sum(sizes)/len(sizes):.1f} -> {out.name}",
          flush=True)
