//! The transcript pipeline, ported from `research/src/transcript_formatter/pipeline.py`:
//! YouTube captions → punctuation (ONNX) → paragraph starts (local LLM) → .docx.

pub mod docx;
pub mod job;
pub mod llama;
pub mod models;
pub mod paragraphs;
pub mod paths;
pub mod punct;
pub mod settings;
pub mod youtube;

/// Errors shown to the user. Messages are Spanish, plain, and say what to do.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Ese enlace no parece ser de un video de YouTube.")]
    InvalidLink,
    #[error("Este video no tiene subtítulos, así que no se puede sacar el texto.")]
    NoCaptions,
    #[error("YouTube no deja ver este video ({0}).")]
    Unavailable(String),
    #[error("YouTube está bloqueando las descargas desde esta conexión. Intente más tarde.")]
    Blocked,
    #[error("No hay conexión a internet o YouTube no responde.")]
    Network(#[from] reqwest::Error),
    #[error("Faltan los archivos del programa. Vuelva a abrirlo para descargarlos.")]
    ModelsMissing,
    #[error("Se canceló.")]
    Cancelled,
    #[error("{0}")]
    Other(String),
}

impl Error {
    pub fn other(e: impl std::fmt::Display) -> Self {
        Error::Other(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Shared cancel flag for a running job or download.
pub type Cancel = std::sync::Arc<std::sync::atomic::AtomicBool>;

pub fn cancelled(c: &Cancel) -> bool {
    c.load(std::sync::atomic::Ordering::Relaxed)
}
