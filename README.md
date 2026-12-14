# transcript-to-word

**Transcripción a Word**: paste a YouTube link, get a clean Word document: punctuated, capitalized
and split into readable paragraphs. The AI runs **on your own computer**: no cloud, no API keys, no
account. Built for turning long talks (sermons, classes, lectures) whose auto-captions are one giant
run-on line into something comfortable to read and print.

**[Download for Windows](https://github.com/AndresSM415/transcript-to-word/releases/latest)**: a
27 MB installer. The first time it opens it downloads the AI models once (3.9 GB), and it updates
itself from this repo's releases.

| | |
|---|---|
| Target PC | any 64-bit Windows 10/11 with 8 GB RAM; no GPU needed |
| 50-min video | ~9 min on a 4-core i7-7700, ~12–18 min on a 15 W laptop (Ryzen 5 7520U) |
| Language | Spanish first (falls back to English captions) |

## How it works

```
YouTube link
  → 1. captions            youtube.rs: watch page → innertube player API (ANDROID client) → caption XML
  → 2. punctuation         punct.rs: xlm-roberta punctuation/true-case model, ONNX Runtime (~12 s)
  → 3. paragraph breaks    paragraphs.rs + llama.rs: Qwen3.5-4B (Q4_K_M) in a bundled llama.cpp server
  → 4. Word file           docx.rs: title + link + paragraphs, Calibri 13 pt
```

- **The LLM never retypes the text.** It sees ~35 numbered sentences at a time and answers only
  *which numbers start a paragraph*, so it cannot drop, change or invent words.
- Sliding windows of 35 sentences with 5 sentences of context overlap; 4K context; paragraphs kept
  between 2 and 9 sentences.
- Whole CPU by default (`-t` physical cores, `-tb` logical cores); capped in **Ajustes**.
- The punctuation model is freed before the LLM starts, so the two never share the 8 GB.

## Repository

```
src/                 React + Tailwind v4 UI (Spanish), browser mock mode: ?screen=setup|idle|running|done|error|settings
src-tauri/           Tauri 2 shell + the Rust pipeline (src/pipeline/*), t2w CLI (src/bin/t2w.rs)
scripts/             fetch-llama.ts (pinned llama.cpp build), release.ts + build-windows.ps1
research/            the original Python prototype, benchmark and scoring scripts (see below)
```

## Development

Requires [bun](https://bun.sh), Rust, and on Linux the WebKitGTK dev packages.

```bash
bun install
bun run fetch-llama                 # llama.cpp server for this OS → src-tauri/binaries/llama
bun run tauri dev                   # the app; first run downloads the models
bun run dev                         # UI only in a browser, with mocked backend (?screen=…)

cd src-tauri
cargo test --lib                    # unit tests
cargo test --release --test golden  # Rust == Python on a real sermon (needs research fixtures + models)
cargo run --release --bin t2w -- run 'https://youtu.be/…'      # headless, same code as the button
cargo run --release --bin t2w -- download | status | punct <url> --json F | paragraphs <json> --out F
```

## Releasing

```bash
bun scripts/release.ts 0.1.2 "Qué cambió"
```

Bumps the version, tags, builds the NSIS installer on the Windows build host over SSH
(`scripts/build-windows.ps1`), copies it back, **signs it locally** with
`~/.tauri/transcript-to-word.key` (never leaves the release machine), writes `latest.json` and
creates the GitHub Release. Installed apps check
`releases/latest/download/latest.json` at startup and install signed updates by themselves.

## Model choice and results

Benchmarked on a 50-minute Spanish sermon (482 sentences) against a hand-made reference
paragraphing (78 starts). A predicted break counts if exact, or within ±1 sentence:

| | Paragraphs | F1 exact | F1 ±1 | Time |
|---|---|---|---|---|
| Break every 5 sentences (no AI) | 97 | 24% | 54% | — |
| Python prototype, sermon prompt (4 threads, i5-1335U) | 109 | 35% | 67% | 13.4 min |
| **Rust app, generic prompt (full CPU, i5-1335U)** | **99** | **42%** | **70%** | 11.6 min |
| Rust app on Windows, i7-7700 (whole job incl. captions) | 98 | — | — | **8.8 min** |

Candidates on the first window (reference starts: 9, 14, 17, 21, 27, 32): Qwen3.5-4B found all six;
Qwen3.8-4B-Distill over-split; Gemma 4 E2B, Qwen3.5-2B and Qwen2.5-3B degenerated into counting
"2, 3, 4, 5…" (topic-naming and random-code prompts didn't fix it). Newer Qwen generations (3.6, 3.8,
4) have no official model small enough for 8 GB yet.

The punctuation port is checked by `src-tauri/tests/golden.rs`: identical preprocessing, all 8,788
token ids and all 482 sentences match the Python `punctuators` output.

### research/

The Python prototype that came first (`uv run …` inside `research/`): `pipeline.py`, benchmark
(`scripts/bench.py`, `smoke*.py`, `speed.py`), scoring (`scripts/score.py`) and golden-fixture
generation for the Rust tests (`scripts/make_golden.py`).

## Credits

Punctuation model: [1-800-BAD-CODE/xlm-roberta_punctuation_fullstop_truecase](https://huggingface.co/1-800-BAD-CODE/xlm-roberta_punctuation_fullstop_truecase)
(Apache-2.0). Tokenizer: [FacebookAI/xlm-roberta-base](https://huggingface.co/FacebookAI/xlm-roberta-base) (MIT).
LLM: [Qwen3.5-4B](https://huggingface.co/unsloth/Qwen3.5-4B-GGUF) (Apache-2.0). Inference:
[llama.cpp](https://github.com/ggml-org/llama.cpp), [ONNX Runtime](https://onnxruntime.ai) via `ort`.
Caption fetching follows [youtube-transcript-api](https://github.com/jdepoix/youtube-transcript-api).

## License

MIT
