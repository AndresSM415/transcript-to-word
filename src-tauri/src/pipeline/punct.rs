//! Punctuation + true-casing with 1-800-BAD-CODE/xlm-roberta_punctuation_fullstop_truecase (ONNX).
//! A port of punctuators 0.0.7 (`PunctCapSegModelONNX.infer`, `TextInferenceDataset`,
//! `TokenBatchSampler`, `PunctCapSegResultCollector`) without torch. Windowing, batching and padding
//! match it exactly so the outputs are identical (checked by the golden test).

use std::path::Path;

use ort::session::Session;
use ort::value::Tensor;
use serde::Deserialize;
use tokenizers::Tokenizer;

use super::{cancelled, Cancel, Error, Result};

const BOS: i64 = 0;
const PAD: i64 = 1;
const EOS: i64 = 2;
/// punctuators' defaults for `infer()`.
const OVERLAP: usize = 16;
const BATCH_SIZE_TOKENS: usize = 4096;
const ACRONYM: &str = "<ACRONYM>";

#[derive(Deserialize)]
struct Config {
    max_length: usize,
    pre_labels: Vec<String>,
    post_labels: Vec<String>,
    #[serde(default = "null_token")]
    null_token: String,
}

fn null_token() -> String {
    "<NULL>".into()
}

pub struct Punctuator {
    session: Session,
    tokenizer: Tokenizer,
    cfg: Config,
    _env: ort::environment::Environment,
}

/// Model outputs for one window, BOS/EOS removed.
struct WindowResult {
    ids: Vec<i64>,
    pre: Vec<i64>,
    post: Vec<i64>,
    cap: Vec<Vec<bool>>,
}

impl Punctuator {
    /// `dir` holds model.onnx, config.yaml and tokenizer.json.
    pub fn load(dir: &Path) -> Result<Self> {
        let cfg: Config = serde_yaml::from_str(
            &std::fs::read_to_string(dir.join("config.yaml")).map_err(|_| Error::ModelsMissing)?,
        )
        .map_err(Error::other)?;
        let tokenizer = Tokenizer::from_file(dir.join("tokenizer.json")).map_err(|_| Error::ModelsMissing)?;
        let env = ort::init().with_name("t2w").with_telemetry(false).build().map_err(Error::other)?;
        let session = Session::builder(&env)
            .map_err(Error::other)?
            .commit_from_file(dir.join("model.onnx"))
            .map_err(|e| Error::other(format!("no se pudo cargar el modelo de puntuación: {e}")))?;
        Ok(Self { session, tokenizer, cfg, _env: env })
    }

    /// Token ids exactly as SentencePiece's `EncodeAsIds` gives them (no BOS/EOS).
    pub fn encode(&self, text: &str) -> Result<Vec<i64>> {
        let enc = self.tokenizer.encode(text, false).map_err(Error::other)?;
        Ok(enc.get_ids().iter().map(|&i| i as i64).collect())
    }

    /// Raw transcript → punctuated sentences (Python `punctuate()`).
    pub fn punctuate(&mut self, raw: &str, cancel: &Cancel, progress: &mut dyn FnMut(usize, usize)) -> Result<Vec<String>> {
        let text = model_input(raw);
        let punctuated = self.infer(&text, cancel, progress)?;
        Ok(split_sentences(&punctuated))
    }

    /// One text in, one punctuated text out (punctuators `infer([text], apply_sbd=False)[0]`).
    pub fn infer(&mut self, text: &str, cancel: &Cancel, progress: &mut dyn FnMut(usize, usize)) -> Result<String> {
        let ids = self.encode(text)?;
        let segments = segments(&ids, self.cfg.max_length - 2, OVERLAP);
        let mut results: Vec<Option<WindowResult>> = (0..segments.len()).map(|_| None).collect();
        let batches = batches(&segments, BATCH_SIZE_TOKENS);
        let total = batches.len();
        for (done, batch) in batches.iter().enumerate() {
            if cancelled(cancel) {
                return Err(Error::Cancelled);
            }
            for (idx, r) in self.run_batch(&segments, batch)? {
                results[idx] = Some(r);
            }
            progress(done + 1, total);
        }
        let results: Vec<WindowResult> = results.into_iter().map(|r| r.expect("every window ran")).collect();
        Ok(self.produce(results))
    }

    fn run_batch(&mut self, segments: &[Vec<i64>], batch: &[usize]) -> Result<Vec<(usize, WindowResult)>> {
        let lengths: Vec<usize> = batch.iter().map(|&i| segments[i].len() + 2).collect();
        let max_len = *lengths.iter().max().unwrap();
        let mut data = vec![PAD; batch.len() * max_len];
        for (row, &i) in batch.iter().enumerate() {
            let r = &mut data[row * max_len..row * max_len + lengths[row]];
            r[0] = BOS;
            r[1..lengths[row] - 1].copy_from_slice(&segments[i]);
            r[lengths[row] - 1] = EOS;
        }
        let input = Tensor::from_array(([batch.len(), max_len], data.into_boxed_slice())).map_err(Error::other)?;
        let outputs = self.session.run(ort::inputs!["input_ids" => input]).map_err(Error::other)?;
        let (_, pre) = outputs["pre_preds"].try_extract_tensor::<i64>().map_err(Error::other)?;
        let (_, post) = outputs["post_preds"].try_extract_tensor::<i64>().map_err(Error::other)?;
        let (cap_shape, cap) = outputs["cap_preds"].try_extract_tensor::<bool>().map_err(Error::other)?;
        let cap_w = cap_shape[2] as usize;

        let mut out = Vec::with_capacity(batch.len());
        for (row, &i) in batch.iter().enumerate() {
            let len = lengths[row];
            let base = row * max_len;
            let span = base + 1..base + len - 1;
            out.push((
                i,
                WindowResult {
                    ids: segments[i].clone(),
                    pre: pre[span.clone()].to_vec(),
                    post: post[span.clone()].to_vec(),
                    cap: span.map(|t| cap[t * cap_w..(t + 1) * cap_w].to_vec()).collect(),
                },
            ));
        }
        Ok(out)
    }

    /// `PunctCapSegResultCollector.produce()` with apply_sbd=False.
    fn produce(&self, windows: Vec<WindowResult>) -> String {
        let n = windows.len();
        let (mut ids, mut pre, mut post, mut cap) = (vec![], vec![], vec![], vec![]);
        for (i, w) in windows.into_iter().enumerate() {
            let start = if i > 0 { OVERLAP / 2 } else { 0 };
            let stop = if i < n - 1 { w.ids.len() - OVERLAP / 2 } else { w.ids.len() };
            ids.extend_from_slice(&w.ids[start..stop]);
            pre.extend_from_slice(&w.pre[start..stop]);
            post.extend_from_slice(&w.post[start..stop]);
            cap.extend(w.cap.into_iter().skip(start).take(stop - start));
        }
        let label = |labels: &[String], i: i64| -> Option<String> {
            let l = labels.get(i as usize)?;
            (l != &self.cfg.null_token).then(|| l.clone())
        };
        let mut out = String::new();
        for (t, &id) in ids.iter().enumerate() {
            let piece: Vec<char> = self.tokenizer.id_to_token(id as u32).unwrap_or_default().chars().collect();
            let starts_word = piece.first() == Some(&'▁');
            if starts_word && !out.is_empty() {
                out.push(' ');
            }
            let char_start = usize::from(starts_word);
            let pre_l = label(&self.cfg.pre_labels, pre[t]);
            let post_l = label(&self.cfg.post_labels, post[t]);
            for ci in char_start..piece.len() {
                if ci == char_start {
                    if let Some(p) = &pre_l {
                        out.push_str(p);
                    }
                }
                if cap[t].get(ci).copied().unwrap_or(false) {
                    out.extend(piece[ci].to_uppercase());
                } else {
                    out.push(piece[ci]);
                }
                if post_l.as_deref() == Some(ACRONYM) {
                    out.push('.');
                } else if ci == piece.len() - 1 {
                    if let Some(p) = &post_l {
                        out.push_str(p);
                    }
                }
            }
        }
        out
    }
}

/// What the Python prototype feeds the model: no `[Música]`-style tags, lower-case, single spaces.
pub fn model_input(raw: &str) -> String {
    let no_tags = regex::Regex::new(r"\[.*?\]").unwrap().replace_all(raw, " ");
    no_tags.split_whitespace().map(|w| w.to_lowercase()).collect::<Vec<_>>().join(" ")
}

/// `TextInferenceDataset._tokenize_inputs`: windows of `max_len` ids, each after the first starting
/// `overlap` ids early.
fn segments(ids: &[i64], max_len: usize, overlap: usize) -> Vec<Vec<i64>> {
    let mut out = vec![];
    let (mut start, mut idx) = (0usize, 0usize);
    while start < ids.len() {
        let adjusted = if idx == 0 { start } else { start - overlap };
        let stop = adjusted + max_len;
        out.push(ids[adjusted..stop.min(ids.len())].to_vec());
        start = stop;
        idx += 1;
    }
    out
}

/// `TokenBatchSampler._make_batches`: longest first (stable), as many per batch as fit in
/// `batch_size_tokens` including padding.
fn batches(segments: &[Vec<i64>], batch_size_tokens: usize) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..segments.len()).collect();
    order.sort_by(|&a, &b| segments[b].len().cmp(&segments[a].len()));
    let (mut out, mut cur, mut cur_max) = (vec![], vec![], 0usize);
    for i in order {
        let len = segments[i].len();
        if cur_max.max(len) * (cur.len() + 1) > batch_size_tokens {
            out.push(std::mem::take(&mut cur));
            cur_max = 0;
        }
        cur.push(i);
        cur_max = cur_max.max(len);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Python: `re.split(r"(?<=[.?!])\s+(?=[¿¡A-ZÁÉÍÓÚÑ])", text)`, stripped, empties dropped.
pub fn split_sentences(text: &str) -> Vec<String> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let opens = |c: char| c.is_ascii_uppercase() || "¿¡ÁÉÍÓÚÑ".contains(c);
    let mut out = vec![];
    let mut sent_start = 0usize;
    let mut i = 0;
    while i < chars.len() {
        if chars[i].1.is_whitespace() {
            let ws_start = i;
            while i < chars.len() && chars[i].1.is_whitespace() {
                i += 1;
            }
            let before = ws_start.checked_sub(1).map(|j| chars[j].1);
            let after = chars.get(i).map(|c| c.1);
            if matches!(before, Some('.' | '?' | '!')) && after.is_some_and(opens) {
                out.push(text[sent_start..chars[ws_start].0].to_string());
                sent_start = chars[i].0;
            }
        } else {
            i += 1;
        }
    }
    out.push(text[sent_start..].to_string());
    out.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_match_punctuators() {
        let ids: Vec<i64> = (0..600).collect();
        let s = segments(&ids, 254, 16);
        assert_eq!(s.len(), 3);
        assert_eq!((s[0][0], s[0].len()), (0, 254));
        assert_eq!((s[1][0], s[1].len()), (238, 254)); // starts 16 early
        assert_eq!((s[2][0], *s[2].last().unwrap()), (476, 599));
        assert_eq!(segments(&[], 254, 16).len(), 0);
    }

    #[test]
    fn batches_longest_first_within_budget() {
        let segs: Vec<Vec<i64>> = [254, 254, 10, 254].iter().map(|&n| vec![0; n]).collect();
        // 254 * 16 = 4064 fits; here everything fits in one batch, longest first, stable
        assert_eq!(batches(&segs, 4096), vec![vec![0, 1, 3, 2]]);
        assert_eq!(batches(&segs, 600), vec![vec![0, 1], vec![3, 2]]);
    }

    #[test]
    fn splits_like_python() {
        let s = split_sentences("Hola. ¿Cómo estás? bien. Muy bien!  Ánimo. 4:31 dice. Él vino");
        assert_eq!(s, vec!["Hola.", "¿Cómo estás? bien.", "Muy bien!", "Ánimo. 4:31 dice.", "Él vino"]);
    }

    #[test]
    fn model_input_like_python() {
        assert_eq!(model_input("[Música] Hace  poco\nHermanos [Aplausos]"), "hace poco hermanos");
    }
}
