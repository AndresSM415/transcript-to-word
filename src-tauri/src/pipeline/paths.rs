//! Where things live. Same folder Tauri's `app_data_dir()` resolves to (data dir + identifier), so
//! the app and the `t2w` CLI share models and settings without needing an AppHandle.

use std::path::PathBuf;

pub const IDENTIFIER: &str = "io.github.andressm415.transcripttoword";

pub fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("T2W_DATA_DIR") {
        return PathBuf::from(dir);
    }
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join(IDENTIFIER)
}

pub fn models_dir() -> PathBuf {
    data_dir().join("models")
}

/// Default output folder: Documentos\Transcripciones.
pub fn default_output_dir() -> PathBuf {
    dirs::document_dir()
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")))
        .join("Transcripciones")
}
