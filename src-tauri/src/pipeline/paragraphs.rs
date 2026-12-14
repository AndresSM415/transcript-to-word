//! Paragraph starts from a local LLM. The model never rewrites text: it sees ~35 numbered sentences
//! and answers which numbers start a paragraph. Same constants and prompt as the Python prototype
//! (benchmarked in research/: Qwen3.5-4B, 35% exact / 67% ±1 against a hand-made reference).

use std::collections::BTreeSet;
use std::future::Future;

use serde_json::{json, Value};

use super::{cancelled, Cancel, Error, Result};

pub const WINDOW: usize = 35;
pub const OVERLAP: usize = 5;
pub const KEEP_UNTIL: usize = 30;
pub const MIN_PAR: usize = 2;
pub const MAX_PAR: usize = 9;
pub const MAX_ITEMS: usize = 12;

pub const PROMPT: &str = "Eres un editor. Abajo hay frases numeradas de la transcripción de un video \
(puede ser una predicación, una clase, una conferencia o una plática).
Divide el texto en párrafos para que sea fácil de leer: un párrafo nuevo empieza cuando cambia la idea, \
el tema, la cita o lectura, la historia o ejemplo, o cuando quien habla pasa a otro punto.
Los párrafos deben tener normalmente entre 3 y 7 frases.
Responde SOLO con la lista de números de las frases que EMPIEZAN un párrafo nuevo.

";

pub fn prompt_for(window: &[String]) -> String {
    let body: Vec<String> = window.iter().enumerate().map(|(i, s)| format!("{}. {s}", i + 1)).collect();
    format!("{PROMPT}{}", body.join("\n"))
}

pub fn schema() -> Value {
    json!({"type": "object",
           "properties": {"inicios": {"type": "array", "items": {"type": "integer"}, "maxItems": MAX_ITEMS}},
           "required": ["inicios"]})
}

/// The model's answer → 0-based window indices that start a paragraph (never the first sentence).
/// Falls back to any digits if the JSON came back cut off or looping.
pub fn parse_breaks(content: &str, window_len: usize) -> Vec<usize> {
    let nums: Vec<i64> = match serde_json::from_str::<Value>(content) {
        Ok(v) => v
            .get("inicios")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_i64).collect())
            .unwrap_or_default(),
        Err(_) => regex::Regex::new(r"\d+")
            .unwrap()
            .find_iter(content)
            .filter_map(|m| m.as_str().parse().ok())
            .take(MAX_ITEMS)
            .collect(),
    };
    let set: BTreeSet<usize> =
        nums.into_iter().filter(|&n| n > 1 && n as usize <= window_len).map(|n| n as usize - 1).collect();
    set.into_iter().collect()
}

/// Sliding windows over all sentences. `ask(prompt)` returns the model's raw answer.
pub async fn paragraphs<F, Fut>(
    sents: &[String],
    mut ask: F,
    cancel: &Cancel,
    progress: &mut (dyn FnMut(usize, usize) + Send),
) -> Result<Vec<Vec<String>>>
where
    F: FnMut(String) -> Fut,
    Fut: Future<Output = Result<String>>,
{
    let mut starts: BTreeSet<usize> = BTreeSet::from([0]);
    let (mut pos, mut lo) = (0usize, 0usize);
    while pos < sents.len() {
        if cancelled(cancel) {
            return Err(Error::Cancelled);
        }
        let win = &sents[pos..(pos + WINDOW).min(sents.len())];
        let last = pos + WINDOW >= sents.len();
        let hi = if last { win.len() } else { KEEP_UNTIL };
        let answer = ask(prompt_for(win)).await?;
        starts.extend(parse_breaks(&answer, win.len()).into_iter().filter(|&b| lo <= b && b < hi).map(|b| pos + b));
        progress((pos + hi).min(sents.len()), sents.len());
        if last {
            break;
        }
        pos += KEEP_UNTIL - OVERLAP;
        lo = OVERLAP;
    }
    Ok(enforce(sents, &starts))
}

/// Merge tiny paragraphs, split runaway ones.
pub fn enforce(sents: &[String], starts: &BTreeSet<usize>) -> Vec<Vec<String>> {
    let mut pars: Vec<Vec<String>> = vec![];
    let mut cur: Vec<String> = vec![];
    for (i, s) in sents.iter().enumerate() {
        if starts.contains(&i) && cur.len() >= MIN_PAR {
            pars.push(std::mem::take(&mut cur));
        }
        if cur.len() >= MAX_PAR {
            pars.push(std::mem::take(&mut cur));
        }
        cur.push(s.clone());
    }
    if !cur.is_empty() {
        if cur.len() < MIN_PAR && !pars.is_empty() {
            pars.last_mut().unwrap().extend(cur);
        } else {
            pars.push(cur);
        }
    }
    pars
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn sents(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("s{i}.")).collect()
    }

    #[test]
    fn parses_answers() {
        assert_eq!(parse_breaks(r#"{"inicios":[9,14,1,40,14,3]}"#, 35), vec![2, 8, 13]);
        assert_eq!(parse_breaks(r#"{"inicios":[2,3,4,5,"#, 35), vec![1, 2, 3, 4]); // cut off
        assert_eq!(parse_breaks("nada", 35), Vec::<usize>::new());
    }

    #[test]
    fn enforce_merges_and_splits() {
        let s = sents(25);
        let pars = enforce(&s, &BTreeSet::from([0, 1, 5, 24]));
        let sizes: Vec<usize> = pars.iter().map(Vec::len).collect();
        // 1 is too early (MIN 2), 5..24 is split at MAX 9, the lone last sentence is merged back
        assert_eq!(sizes, vec![5, 9, 9, 2]);
        assert_eq!(pars.concat(), s);
    }

    #[tokio::test]
    async fn windows_stride_and_ownership() {
        let s = sents(80);
        let seen = RefCell::new(vec![]);
        let cancel = Cancel::default();
        let pars = paragraphs(
            &s,
            |p: String| {
                let first = p.lines().find(|l| l.starts_with("1. ")).unwrap().to_string();
                seen.borrow_mut().push(first);
                // every window proposes window sentences 3, 8 and 33 (indices 2, 7, 32)
                async { Ok(r#"{"inicios":[3,8,33]}"#.to_string()) }
            },
            &cancel,
            &mut |_, _| {},
        )
        .await
        .unwrap();
        // windows start at 0, 25, 50 (stride KEEP_UNTIL - OVERLAP)
        assert_eq!(*seen.borrow(), vec!["1. s0.", "1. s25.", "1. s50."]);
        // kept: window 1 → 2, 7; window 2 → 25+7 = 32; window 3 → 50+7 = 57.
        // dropped: index 2 in windows 2 and 3 (inside the OVERLAP context, already decided), index 32
        // (past KEEP_UNTIL, and past the end in the last window). The rest are MAX_PAR splits.
        let starts: Vec<usize> =
            pars.iter().scan(0, |acc, p| { let s = *acc; *acc += p.len(); Some(s) }).collect();
        assert_eq!(starts, vec![0, 2, 7, 16, 25, 32, 41, 50, 57, 66, 75]);
        assert!(!starts.contains(&27) && !starts.contains(&52));
        // a lone last sentence is merged back, so the final paragraph may be MAX_PAR + 1 (as in Python)
        assert!(pars.iter().all(|p| p.len() >= MIN_PAR && p.len() <= MAX_PAR + 1));
        assert_eq!(pars.concat(), s);
    }
}
