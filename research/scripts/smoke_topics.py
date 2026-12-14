"""Experiment: ask for paragraph starts WITH a short topic, to stop small models from counting.

usage: uv run python scripts/smoke_topics.py MODEL.gguf [...]
"""
import json
import sys
import time
import urllib.request
from pathlib import Path

from transcript_formatter import pipeline

ROOT = Path(__file__).resolve().parents[1]
_, sents = json.loads((ROOT / "work/sents-XRmUMJJrAik.json").read_text())

PROMPT = """Eres un editor. Abajo hay frases numeradas de la transcripción de un video \
(puede ser una predicación, una clase, una conferencia o una plática).
Divide el texto en párrafos para que sea fácil de leer: un párrafo nuevo empieza cuando cambia la idea, \
el tema, la cita o lectura, la historia o ejemplo, o cuando quien habla pasa a otro punto.
Los párrafos deben tener normalmente entre 3 y 7 frases, así que habrá pocos párrafos.
Para cada párrafo da el número de la frase con la que EMPIEZA y su tema en 2 a 5 palabras.

{body}"""

SCHEMA = {"type": "object", "properties": {"parrafos": {"type": "array", "maxItems": 12, "items": {
    "type": "object", "properties": {"inicio": {"type": "integer"}, "tema": {"type": "string", "maxLength": 40}},
    "required": ["inicio", "tema"]}}}, "required": ["parrafos"]}

body = "\n".join(f"{i + 1}. {s}" for i, s in enumerate(sents[:35]))
for m in sys.argv[1:]:
    pipeline.MODEL = ROOT / "vendor/models" / m
    with pipeline.Llm():
        t0 = time.time()
        req = {"messages": [{"role": "user", "content": PROMPT.format(body=body)}],
               "temperature": 0, "max_tokens": 400,
               "chat_template_kwargs": {"enable_thinking": False},
               "response_format": {"type": "json_schema", "json_schema": {"schema": SCHEMA}}}
        r = urllib.request.Request(f"http://127.0.0.1:{pipeline.PORT}/v1/chat/completions",
                                   json.dumps(req).encode(), {"Content-Type": "application/json"})
        content = json.load(urllib.request.urlopen(r, timeout=1800))["choices"][0]["message"]["content"]
    try:
        pars = json.loads(content)["parrafos"]
        out = ", ".join(f"{p['inicio']} ({p['tema']})" for p in pars)
    except Exception:
        out = "BROKEN: " + content[:200]
    print(f"{m}: {time.time() - t0:.0f}s -> {out}", flush=True)
