"""Experiment: label sentences with random codes instead of 1,2,3 so small models can't 'count'.

usage: uv run python scripts/smoke_codes.py MODEL.gguf [...]
"""
import json
import random
import string
import sys
import time
import urllib.request
from pathlib import Path

from transcript_formatter import pipeline

ROOT = Path(__file__).resolve().parents[1]
_, sents = json.loads((ROOT / "work/sents-XRmUMJJrAik.json").read_text())

PROMPT = """Eres un editor. Abajo hay frases de la transcripción de un video \
(puede ser una predicación, una clase, una conferencia o una plática). Cada frase tiene una etiqueta entre corchetes.
Divide el texto en párrafos para que sea fácil de leer: un párrafo nuevo empieza cuando cambia la idea, \
el tema, la cita o lectura, la historia o ejemplo, o cuando quien habla pasa a otro punto.
Los párrafos deben tener normalmente entre 3 y 7 frases, así que elige pocas etiquetas.
Responde SOLO con las etiquetas de las frases que EMPIEZAN un párrafo nuevo.

{body}"""

rng = random.Random(7)
codes = []
while len(codes) < 35:
    c = rng.choice(string.ascii_lowercase) + rng.choice(string.digits)
    if c not in codes:
        codes.append(c)
win = sents[:35]
body = "\n".join(f"[{c}] {s}" for c, s in zip(codes, win))
schema = {"type": "object", "properties": {"inicios": {"type": "array", "maxItems": 12,
          "items": {"type": "string", "enum": codes[1:]}}}, "required": ["inicios"]}

for m in sys.argv[1:]:
    pipeline.MODEL = ROOT / "vendor/models" / m
    with pipeline.Llm():
        t0 = time.time()
        req = {"messages": [{"role": "user", "content": PROMPT.format(body=body)}],
               "temperature": 0, "max_tokens": 200,
               "chat_template_kwargs": {"enable_thinking": False},
               "response_format": {"type": "json_schema", "json_schema": {"schema": schema}}}
        r = urllib.request.Request(f"http://127.0.0.1:{pipeline.PORT}/v1/chat/completions",
                                   json.dumps(req).encode(), {"Content-Type": "application/json"})
        content = json.load(urllib.request.urlopen(r, timeout=1800))["choices"][0]["message"]["content"]
    try:
        picked = json.loads(content)["inicios"]
        nums = sorted({codes.index(c) + 1 for c in picked})
    except Exception:
        nums = "BROKEN: " + content[:200]
    print(f"{m}: {time.time() - t0:.0f}s -> starts {nums}", flush=True)
