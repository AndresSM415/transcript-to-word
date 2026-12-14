//! Headless pipeline, for testing and for comparing against research/ (Python).
//!
//!   t2w download                         fetch the models into the app data folder
//!   t2w status                           are the models there?
//!   t2w run <url> [--out DIR]            the whole job, like the app's button
//!   t2w punct <url> --json FILE          only captions + punctuation, sentences to FILE
//!   t2w paragraphs <sentences.json> --out FILE   only paragraphing, bench-style text to FILE
//!
//! Options: --llama PATH (llama-server), --threads N.  Env: T2W_DATA_DIR overrides the data folder.

use std::path::PathBuf;
use std::sync::Arc;

use transcript_to_word_lib::pipeline::{
    job, llama::LlamaServer, models, paragraphs, paths, punct::Punctuator, settings::Settings, youtube, Cancel,
};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn default_llama() -> PathBuf {
    let exe = if cfg!(windows) { "llama-server.exe" } else { "llama-server" };
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("llama").join(exe))).unwrap_or_else(|| exe.into())
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("");
    let llama: PathBuf = arg(&args, "--llama").map(Into::into).unwrap_or_else(default_llama);
    let threads: Option<u32> = arg(&args, "--threads").and_then(|t| t.parse().ok()).or(Settings::load().threads);
    let cancel = Cancel::default();
    let t0 = std::time::Instant::now();

    let result: Result<(), String> = async {
        match cmd {
            "status" => {
                println!("{:?} in {}", models::status(&paths::models_dir()), paths::models_dir().display());
            }
            "download" => {
                let mut last = 0u64;
                models::download(&paths::models_dir(), &cancel, &mut |done, total| {
                    if done - last > 200_000_000 || done == total {
                        eprintln!("  {:.1} / {:.1} GB", done as f64 / 1e9, total as f64 / 1e9);
                        last = done;
                    }
                })
                .await
                .map_err(|e| e.to_string())?;
                println!("ready: {}", models::status(&paths::models_dir()).ready);
            }
            "punct" => {
                let url = args.get(1).ok_or("url?")?;
                let out = arg(&args, "--json").ok_or("--json FILE")?;
                let t = youtube::fetch(url).await.map_err(|e| e.to_string())?;
                eprintln!("{} ({}, generated={}): {} chars", t.title, t.language, t.generated, t.text.len());
                let dir = paths::models_dir().join(models::PUNCT_DIR);
                let sents = tokio::task::spawn_blocking(move || {
                    let mut p = Punctuator::load(&dir)?;
                    p.punctuate(&t.text, &Cancel::default(), &mut |d, n| eprint!("\r  batch {d}/{n}"))
                })
                .await
                .unwrap()
                .map_err(|e| e.to_string())?;
                eprintln!();
                std::fs::write(&out, serde_json::to_string_pretty(&sents).unwrap()).map_err(|e| e.to_string())?;
                println!("{} sentences -> {out}", sents.len());
            }
            "paragraphs" => {
                let input = args.get(1).ok_or("sentences.json?")?;
                let out = arg(&args, "--out").ok_or("--out FILE")?;
                let raw = std::fs::read_to_string(input).map_err(|e| e.to_string())?;
                // accepts a plain list or research's [title, sentences] cache
                let v: serde_json::Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
                let list = if v[0].is_string() && v[1].is_array() { v[1].clone() } else { v };
                let sents: Vec<String> = serde_json::from_value(list).map_err(|e| e.to_string())?;
                let server = LlamaServer::start(&llama, &paths::models_dir().join(models::LLM_FILE), threads, None)
                    .await
                    .map_err(|e| e.to_string())?;
                let pars = paragraphs::paragraphs(&sents, |p| server.ask(p), &cancel, &mut |d, n| eprint!("\r  {d}/{n}"))
                    .await;
                server.stop().await;
                let pars = pars.map_err(|e| e.to_string())?;
                eprintln!();
                let text: Vec<String> = pars.iter().map(|p| p.join(" ")).collect();
                std::fs::write(&out, text.join("\n\n")).map_err(|e| e.to_string())?;
                println!("{} paragraphs -> {out}", pars.len());
            }
            "run" => {
                let url = args.get(1).ok_or("url?")?;
                let out = arg(&args, "--out").map(PathBuf::from).unwrap_or_else(|| Settings::load().output_dir());
                let p = job::Paths { models: paths::models_dir(), llama_exe: llama, log_dir: Some(paths::data_dir().join("logs")) };
                let on: job::OnProgress = Arc::new(|p| eprintln!("  {p:?}"));
                let done = job::run(url, threads, out, &p, cancel, on).await.map_err(|e| e.to_string())?;
                println!("{} paragraphs in {}s -> {}", done.paragraphs, done.seconds, done.path);
            }
            _ => return Err("usage: t2w status | download | run <url> | punct <url> --json F | paragraphs <json> --out F".into()),
        }
        Ok(())
    }
    .await;
    eprintln!("({:.0}s)", t0.elapsed().as_secs_f64());
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
