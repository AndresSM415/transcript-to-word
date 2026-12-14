# transcript-to-word

Paste a YouTube link, get a clean Word document: punctuated, capitalized and split into
readable paragraphs. The AI runs **on your own laptop**: no cloud, no API keys, no account.

Built for a very practical case: turning long YouTube talks (sermons, classes, lectures)
whose auto-generated captions are one giant run-on line, with no punctuation, into
something comfortable to read and print.

> Status: working prototype. The Spanish desktop window and the pipeline work; a Windows
> installer is next.

## How it works

```
YouTube link
  → 1. fetch captions          youtube-transcript-api (manual captions preferred, auto as fallback)
  → 2. punctuate + capitalize  xlm-roberta punctuation model (ONNX, ~1 GB), ~12 s for a 50-min talk
  → 3. paragraph breaks        small local LLM via llama.cpp (default: Qwen3.5-4B Q4_K_M, 2.7 GB)
  → 4. write .docx             python-docx, title + link on top
```

Design choices that matter:

- **The LLM never retypes the text.** It sees ~35 numbered sentences at a time and answers
  only *which sentence numbers start a new paragraph*, so it cannot drop, change or invent
  words. Paragraph sizes are then clamped to 2–9 sentences.
- **Sliding windows** of 35 sentences, 5 sentences of overlap as context, 4096-token context.
  Small models get sloppy on very long inputs; windows also give a progress bar.
- **Uses the whole CPU by default** (generation threads = physical cores, prompt threads =
  logical cores). Override in `settings.json` (see below).
- Built to run on a modest laptop (tested target: Ryzen 5 7520U, 8 GB RAM, no usable GPU).
  Expect roughly 15–25 minutes for a 50-minute video.

## Model comparison

The default model was chosen by benchmarking each candidate on a real 50-minute Spanish
sermon (482 sentences) against a hand-made reference paragraphing (`scripts/score.py`).
First-window results (reference starts: 9, 14, 17, 21, 27, 32):

| Model | Paragraph starts chosen | Verdict |
|---|---|---|
| **Qwen3.5-4B** | 9, 14, 17, 21, 27, 30, 32, 34 | all 6 + 2 extra: **default** |
| Qwen3.8-4B-Distill (community) | 4, 7, 9, 11, 13, 14, 15, 17, 18, 20, 21 | finds them but far too many |
| Gemma 4 E2B | 5, 9, 10, 12, 14…20 | partly degenerates into counting |
| Qwen3.5-2B | 2, 3, 4, 5…12 | just counts: unusable |
| Qwen2.5-3B | 2, 3, 4, 5…12 | just counts: unusable |

Full-run scores are in progress.

## Setup (development)

Requires [uv](https://docs.astral.sh/uv/).

```bash
git clone https://github.com/AndresSM415/transcript-to-word
cd transcript-to-word
uv sync

# llama.cpp server (pick the build for your OS from https://github.com/ggml-org/llama.cpp/releases)
mkdir -p vendor/llama vendor/models
gh release download b13263 -R ggml-org/llama.cpp -p 'llama-b13263-bin-ubuntu-x64.tar.gz' -D vendor/llama
tar xzf vendor/llama/*.tar.gz -C vendor/llama

# paragraphing model
curl -L -o vendor/models/Qwen3.5-4B-Q4_K_M.gguf \
  https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/main/Qwen3.5-4B-Q4_K_M.gguf

# run the window
uv run transcript-to-word
# or headless
uv run python -m transcript_formatter.pipeline 'https://www.youtube.com/watch?v=...'
```

The punctuation model downloads itself from Hugging Face on first run.

Output goes to `Documents/Predicaciones/<video title>.docx` and opens automatically.

## Settings

`settings.json` in `%APPDATA%\PredicacionAWord\` (Windows) or `~/.config/PredicacionAWord/`:

```json
{ "threads": "auto" }
```

`"auto"` uses the whole CPU; a number (e.g. `4`) caps it so the laptop stays responsive.

To try another model: `TF_MODEL=other-model.gguf uv run transcript-to-word` (file in `vendor/models/`).

## Benchmarking models

```bash
uv run python scripts/smoke.py Model-A.gguf Model-B.gguf          # one window each, quick sanity check
uv run python scripts/bench.py 'https://youtu.be/...' Model-A.gguf # full run, writes work/bench-*.txt
uv run python scripts/score.py work/sents-<id>.json work/reference-<id>.json work/bench-*.txt
```

`reference-<id>.json` is a list of the sentence numbers (1-based) where you would start a paragraph.

## Roadmap

- Windows installer (bundled Python, llama.cpp and models; desktop shortcut)
- Settings panel in the app (threads, model)
- Generic prompt (not sermon-specific)
- A tiny fine-tuned paragraph classifier, which could replace the LLM and take seconds instead of minutes

## License

MIT
