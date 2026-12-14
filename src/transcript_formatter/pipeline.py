"""YouTube link -> punctuated, paragraphed .docx. Everything runs locally."""
from __future__ import annotations

import json
import re
import subprocess
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LLAMA_SERVER = next((ROOT / "vendor" / "llama").rglob("llama-server*"), None)
import os
MODEL = ROOT / "vendor" / "models" / os.environ.get("TF_MODEL", "Qwen3.5-4B-Q4_K_M.gguf")
PORT = 8765


def _config_dir() -> Path:
    base = os.environ.get("APPDATA") or os.environ.get("XDG_CONFIG_HOME") or str(Path.home() / ".config")
    return Path(base) / "PredicacionAWord"


def load_settings() -> dict:
    """settings.json: {"threads": "auto" | int}. "auto" = use the whole CPU."""
    defaults = {"threads": "auto"}
    try:
        return defaults | json.loads((_config_dir() / "settings.json").read_text(encoding="utf-8"))
    except Exception:
        return defaults


def thread_args(setting="auto") -> list[str]:
    logical = os.cpu_count() or 4
    if setting == "auto":
        gen = max(1, logical // 2)   # writing: physical cores (memory-bound)
        batch = logical              # reading the window: every thread
    else:
        gen = batch = max(1, min(int(setting), logical))
    return ["-t", str(gen), "-tb", str(batch)]

WINDOW = 35        # sentences shown to the LLM at a time
OVERLAP = 5        # first sentences of a window are context already decided
KEEP_UNTIL = 30    # only trust breaks before this index (the end lacks context)
MIN_PAR, MAX_PAR = 2, 9


# ---------- 1. fetch ----------
def video_id(url: str) -> str:
    m = re.search(r"(?:v=|youtu\.be/|shorts/|live/|embed/)([\w-]{11})", url)
    if not m:
        raise ValueError("No reconozco ese enlace de YouTube.")
    return m.group(1)


def fetch(url: str) -> tuple[str, str]:
    from youtube_transcript_api import YouTubeTranscriptApi

    vid = video_id(url)
    api = YouTubeTranscriptApi()
    tl = api.list(vid)
    try:
        tr = tl.find_manually_created_transcript(["es", "es-419", "es-MX", "es-ES"])
    except Exception:
        tr = tl.find_transcript(["es", "es-419", "es-MX", "es-ES", "en"])
    text = " ".join(s.text for s in tr.fetch()).replace("\n", " ")
    title = video_title(vid) or vid
    return title, text


def video_title(vid: str) -> str | None:
    try:
        u = f"https://www.youtube.com/oembed?url=https://www.youtube.com/watch?v={vid}&format=json"
        with urllib.request.urlopen(u, timeout=10) as r:
            return json.load(r)["title"]
    except Exception:
        return None


# ---------- 2. punctuate ----------
def punctuate(text: str) -> list[str]:
    from punctuators.models import PunctCapSegModelONNX

    words = [w.lower() for w in re.sub(r"\[.*?\]", " ", text).split()]
    m = PunctCapSegModelONNX.from_pretrained("1-800-BAD-CODE/xlm-roberta_punctuation_fullstop_truecase")
    # one input: the library windows long text with overlap, so no fake
    # sentence ends appear at arbitrary chunk edges
    joined = m.infer([" ".join(words)], apply_sbd=False)[0]
    # re-split on real sentence ends only (fixes fragments at chunk edges)
    sents = re.split(r"(?<=[.?!])\s+(?=[¿¡A-ZÁÉÍÓÚÑ])", joined)
    return [s.strip() for s in sents if s.strip()]


# ---------- 3. paragraph with local LLM ----------
PROMPT = """Eres un editor. Abajo hay frases numeradas de la transcripción de un video \
(puede ser una predicación, una clase, una conferencia o una plática).
Divide el texto en párrafos para que sea fácil de leer: un párrafo nuevo empieza cuando cambia la idea, \
el tema, la cita o lectura, la historia o ejemplo, o cuando quien habla pasa a otro punto.
Los párrafos deben tener normalmente entre 3 y 7 frases.
Responde SOLO con la lista de números de las frases que EMPIEZAN un párrafo nuevo.

{body}"""

SCHEMA = {"type": "object", "properties": {"inicios": {"type": "array", "items": {"type": "integer"}, "maxItems": 12}},
          "required": ["inicios"]}


class Llm:
    def __enter__(self):
        self.p = subprocess.Popen(
            [str(LLAMA_SERVER), "-m", str(MODEL), "--port", str(PORT), *thread_args(load_settings()["threads"]),
             "-c", "4096", "--no-webui", "-np", "1", "--jinja", "--reasoning-budget", "0"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        for _ in range(240):
            try:
                urllib.request.urlopen(f"http://127.0.0.1:{PORT}/health", timeout=1)
                return self
            except Exception:
                time.sleep(0.5)
        raise RuntimeError("El modelo no arrancó.")

    def __exit__(self, *a):
        self.p.terminate()

    def breaks(self, sents: list[str]) -> list[int]:
        body = "\n".join(f"{i + 1}. {s}" for i, s in enumerate(sents))
        req = {"messages": [{"role": "user", "content": PROMPT.format(body=body)}],
               "temperature": 0, "max_tokens": 200,
               "chat_template_kwargs": {"enable_thinking": False},
               "response_format": {"type": "json_schema", "json_schema": {"schema": SCHEMA}}}
        r = urllib.request.Request(f"http://127.0.0.1:{PORT}/v1/chat/completions",
                                   json.dumps(req).encode(), {"Content-Type": "application/json"})
        with urllib.request.urlopen(r, timeout=1800) as resp:
            content = json.load(resp)["choices"][0]["message"]["content"]
        try:
            nums = json.loads(content).get("inicios", [])
        except Exception:  # truncated / looping output: salvage the numbers
            nums = [int(x) for x in re.findall(r"\d+", content)][:12]
        return sorted({n - 1 for n in nums if isinstance(n, int) and 1 < n <= len(sents)})


def paragraphs(sents: list[str], llm: Llm, progress=print) -> list[list[str]]:
    starts = {0}
    pos, lo = 0, 0  # lo: first index in this window whose decision we take
    while True:
        win = sents[pos:pos + WINDOW]
        last = pos + WINDOW >= len(sents)
        hi = len(win) if last else KEEP_UNTIL
        starts |= {pos + b for b in llm.breaks(win) if lo <= b < hi}
        progress(min(pos + hi, len(sents)), len(sents))
        if last:
            break
        pos += KEEP_UNTIL - OVERLAP
        lo = OVERLAP
    return enforce(sents, sorted(starts))


def enforce(sents, starts):
    """Merge tiny paragraphs, split runaway ones."""
    pars, cur = [], []
    sset = set(starts)
    for i, s in enumerate(sents):
        if i in sset and len(cur) >= MIN_PAR:
            pars.append(cur); cur = []
        if len(cur) >= MAX_PAR:
            pars.append(cur); cur = []
        cur.append(s)
    if cur:
        if len(cur) < MIN_PAR and pars:
            pars[-1] += cur
        else:
            pars.append(cur)
    return pars


# ---------- 4. docx ----------
def write_docx(title: str, url: str, pars: list[list[str]], out: Path) -> Path:
    from docx import Document
    from docx.shared import Pt

    doc = Document()
    st = doc.styles["Normal"]; st.font.name = "Calibri"; st.font.size = Pt(13)
    doc.add_heading(title, level=1)
    doc.add_paragraph(url).runs[0].font.size = Pt(9)
    for p in pars:
        para = doc.add_paragraph(" ".join(p))
        para.paragraph_format.space_after = Pt(10)
    out.parent.mkdir(parents=True, exist_ok=True)
    doc.save(out)
    return out


def safe_name(title: str) -> str:
    return re.sub(r'[\\/:*?"<>|]+', "", title).strip()[:120] or "transcripcion"


def run(url: str, out_dir: Path, progress=print) -> Path:
    t0 = time.time()
    title, text = fetch(url)
    progress(f"Transcripción descargada ({len(text.split())} palabras). Puntuando…")
    sents = punctuate(text)
    progress(f"{len(sents)} frases ({time.time() - t0:.0f}s). Separando en párrafos…")
    with Llm() as llm:
        pars = paragraphs(sents, llm, lambda a, b: progress(f"  párrafos: {a}/{b} frases ({time.time() - t0:.0f}s)"))
    out = write_docx(title, url, pars, out_dir / f"{safe_name(title)}.docx")
    progress(f"Listo: {len(pars)} párrafos en {time.time() - t0:.0f}s → {out}")
    return out


if __name__ == "__main__":
    import sys
    run(sys.argv[1], ROOT / "work")
