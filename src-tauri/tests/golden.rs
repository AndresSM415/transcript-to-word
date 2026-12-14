//! The Rust punctuation port must reproduce the Python pipeline exactly.
//! Fixtures come from `research/scripts/make_golden.py <url>` (git-ignored: third-party text) and the
//! models from `t2w download`. Missing either → the test is skipped, not failed.
//!
//!   T2W_GOLDEN=<dir with raw.txt, input.txt, ids.json, sentences.json>   (default: the sample sermon)

use std::path::PathBuf;

use transcript_to_word_lib::pipeline::{models, paths, punct, Cancel};

fn golden_dir() -> PathBuf {
    std::env::var("T2W_GOLDEN").map(PathBuf::from).unwrap_or_else(|_| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../research/work/golden/XRmUMJJrAik")
    })
}

fn setup() -> Option<(punct::Punctuator, PathBuf)> {
    let g = golden_dir();
    let m = paths::models_dir().join(models::PUNCT_DIR);
    if !g.join("sentences.json").exists() || !m.join("model.onnx").exists() {
        eprintln!("skipping: golden fixtures or models missing ({} / {})", g.display(), m.display());
        return None;
    }
    Some((punct::Punctuator::load(&m).expect("load punctuator"), g))
}

#[test]
fn golden_punctuation_matches_python() {
    let Some((mut p, g)) = setup() else { return };
    let raw = std::fs::read_to_string(g.join("raw.txt")).unwrap();
    let input = std::fs::read_to_string(g.join("input.txt")).unwrap();

    // 1. preprocessing identical
    assert_eq!(punct::model_input(&raw), input, "model input differs");

    // 2. tokenizer identical to SentencePiece EncodeAsIds
    let want_ids: Vec<i64> = serde_json::from_str(&std::fs::read_to_string(g.join("ids.json")).unwrap()).unwrap();
    let got_ids = p.encode(&input).unwrap();
    assert_eq!(got_ids.len(), want_ids.len(), "token count differs");
    let first_diff = got_ids.iter().zip(&want_ids).position(|(a, b)| a != b);
    assert_eq!(first_diff, None, "token ids differ");

    // 3. sentences identical
    let want: Vec<String> = serde_json::from_str(&std::fs::read_to_string(g.join("sentences.json")).unwrap()).unwrap();
    let got = p.punctuate(&raw, &Cancel::default(), &mut |_, _| {}).unwrap();
    let diffs: Vec<(usize, &String, &String)> =
        got.iter().zip(&want).enumerate().filter(|(_, (a, b))| a != b).map(|(i, (a, b))| (i, a, b)).take(5).collect();
    for (i, a, b) in &diffs {
        eprintln!("sentence {i}:\n  rust:   {a}\n  python: {b}");
    }
    assert_eq!(got.len(), want.len(), "sentence count differs");
    assert!(diffs.is_empty(), "{} sentences differ", diffs.len());
}
