"""Measure prompt (reading) and generation (writing) tokens/s for one window.

usage: uv run python scripts/speed.py MODEL.gguf THREADS|auto [THREADS|auto ...]
"""
import json
import sys
import urllib.request
from pathlib import Path

from transcript_formatter import pipeline

ROOT = Path(__file__).resolve().parents[1]
_, sents = json.loads((ROOT / "work/sents-XRmUMJJrAik.json").read_text())
model = sys.argv[1]
pipeline.MODEL = ROOT / "vendor/models" / model

for setting in sys.argv[2:]:
    setting = setting if setting == "auto" else int(setting)
    pipeline.load_settings = lambda s=setting: {"threads": s}
    with pipeline.Llm():
        body = "\n".join(f"{i + 1}. {s}" for i, s in enumerate(sents[100:135]))
        req = {"messages": [{"role": "user", "content": pipeline.PROMPT.format(body=body)}],
               "temperature": 0, "max_tokens": 200,
               "chat_template_kwargs": {"enable_thinking": False},
               "response_format": {"type": "json_schema", "json_schema": {"schema": pipeline.SCHEMA}}}
        r = urllib.request.Request(f"http://127.0.0.1:{pipeline.PORT}/v1/chat/completions",
                                   json.dumps(req).encode(), {"Content-Type": "application/json"})
        t = json.load(urllib.request.urlopen(r, timeout=1800))["timings"]
    print(f"{model} threads={setting} {pipeline.thread_args(setting)}: "
          f"reading {t['prompt_per_second']:.1f} t/s ({t['prompt_n']} tok, {t['prompt_ms'] / 1000:.1f}s) | "
          f"writing {t['predicted_per_second']:.1f} t/s ({t['predicted_n']} tok, {t['predicted_ms'] / 1000:.1f}s)",
          flush=True)
