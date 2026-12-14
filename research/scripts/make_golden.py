"""Write golden fixtures that the Rust port must reproduce exactly.

usage: uv run python scripts/make_golden.py URL
writes work/golden/<id>/{input.txt, ids.json, sentences.json}
(work/ is git-ignored: the transcript is third-party text.)
"""
import json
import re
import sys
from pathlib import Path

from transcript_formatter import pipeline

ROOT = Path(__file__).resolve().parents[1]

url = sys.argv[1]
vid = pipeline.video_id(url)
out = ROOT / "work" / "golden" / vid
out.mkdir(parents=True, exist_ok=True)

title, raw = pipeline.fetch(url)
(out / "raw.txt").write_text(raw, encoding="utf-8")
# exactly what punctuate() feeds the model
words = [w.lower() for w in re.sub(r"\[.*?\]", " ", raw).split()]
model_input = " ".join(words)
(out / "input.txt").write_text(model_input, encoding="utf-8")

from punctuators.models import PunctCapSegModelONNX  # noqa: E402

m = PunctCapSegModelONNX.from_pretrained("1-800-BAD-CODE/xlm-roberta_punctuation_fullstop_truecase")
ids = m._tokenizer.EncodeAsIds(model_input)
(out / "ids.json").write_text(json.dumps(ids))
punctuated = m.infer([model_input], apply_sbd=False)[0]
(out / "punctuated.txt").write_text(punctuated, encoding="utf-8")
sentences = pipeline.punctuate(raw)
(out / "sentences.json").write_text(json.dumps(sentences, ensure_ascii=False, indent=0), encoding="utf-8")
print(f"{vid}: {len(words)} words, {len(ids)} tokens, {len(sentences)} sentences -> {out}")
