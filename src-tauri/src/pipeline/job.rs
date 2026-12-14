//! One document from start to finish: captions → punctuation → paragraphs → .docx.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use serde::Serialize;

use super::{cancelled, docx, llama::LlamaServer, models, paragraphs, punct::Punctuator, youtube, Cancel, Error, Result};

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "stage", rename_all = "snake_case")]
pub enum Progress {
    /// Downloading the captions.
    Texto,
    /// Punctuation, in model batches.
    Puntuacion { done: usize, total: usize },
    /// Starting the language model.
    Preparando,
    /// Paragraphing, in sentences.
    Parrafos { done: usize, total: usize },
    Guardando,
}

pub struct Paths {
    pub models: PathBuf,
    pub llama_exe: PathBuf,
    pub log_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Done {
    pub title: String,
    pub path: String,
    pub paragraphs: usize,
    pub seconds: u64,
}

pub type OnProgress = Arc<dyn Fn(Progress) + Send + Sync>;

pub async fn run(
    url: &str,
    threads: Option<u32>,
    out_dir: PathBuf,
    paths: &Paths,
    cancel: Cancel,
    on: OnProgress,
) -> Result<Done> {
    let t0 = Instant::now();
    if !models::status(&paths.models).ready {
        return Err(Error::ModelsMissing);
    }

    on(Progress::Texto);
    let transcript = youtube::fetch(url).await?;
    if cancelled(&cancel) {
        return Err(Error::Cancelled);
    }

    // Punctuation is CPU-bound: off the async runtime, and the 1.1 GB model is dropped before the LLM loads.
    let sentences = {
        let dir = paths.models.join(models::PUNCT_DIR);
        let text = transcript.text.clone();
        let (on, cancel) = (on.clone(), cancel.clone());
        tokio::task::spawn_blocking(move || -> Result<Vec<String>> {
            on(Progress::Puntuacion { done: 0, total: 1 });
            let mut p = Punctuator::load(&dir)?;
            p.punctuate(&text, &cancel, &mut |done, total| on(Progress::Puntuacion { done, total }))
        })
        .await
        .map_err(Error::other)??
    };

    on(Progress::Preparando);
    let log = paths.log_dir.as_ref().map(|d| {
        let _ = std::fs::create_dir_all(d);
        d.join("llama-server.log")
    });
    let server = LlamaServer::start(&paths.llama_exe, &paths.models.join(models::LLM_FILE), threads, log).await?;
    on(Progress::Parrafos { done: 0, total: sentences.len() });
    let result = paragraphs::paragraphs(
        &sentences,
        |prompt| server.ask(prompt),
        &cancel,
        &mut |done, total| on(Progress::Parrafos { done, total }),
    )
    .await;
    server.stop().await;
    let pars = result?;

    on(Progress::Guardando);
    let path = docx::write(&transcript.title, url.trim(), &pars, &out_dir)?;
    Ok(Done {
        title: transcript.title,
        path: path.to_string_lossy().into_owned(),
        paragraphs: pars.len(),
        seconds: t0.elapsed().as_secs(),
    })
}
