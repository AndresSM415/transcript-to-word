//! The models, downloaded once from Hugging Face into the app's data folder. Every file is pinned to
//! a commit and checked by size and SHA-256; interrupted downloads resume from the `.part` file.

use std::path::{Path, PathBuf};

use futures_util::StreamExt;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use super::{cancelled, Cancel, Error, Result};

pub struct ModelFile {
    /// Path inside the models folder.
    pub file: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

pub const LLM_FILE: &str = "Qwen3.5-4B-Q4_K_M.gguf";
pub const PUNCT_DIR: &str = "punct";

pub const MANIFEST: &[ModelFile] = &[
    ModelFile {
        file: "punct/config.yaml",
        url: "https://huggingface.co/1-800-BAD-CODE/xlm-roberta_punctuation_fullstop_truecase/resolve/d1769a597ce8dfaa070d436bc67d4ee761f58884/config.yaml",
        bytes: 531,
        sha256: "fb27ec0ddc253655cd89aee3de9976a4c6b5d1b3a6a6e8fdcb511f7a522dde00",
    },
    ModelFile {
        file: "punct/tokenizer.json",
        url: "https://huggingface.co/FacebookAI/xlm-roberta-base/resolve/e73636d4f797dec63c3081bb6ed5c7b0bb3f2089/tokenizer.json",
        bytes: 9_096_718,
        sha256: "a898ea75433890f6610f4e470b8ebeb0c21dce5c8dd61f892eb09eb5919d2e2c",
    },
    ModelFile {
        file: "punct/model.onnx",
        url: "https://huggingface.co/1-800-BAD-CODE/xlm-roberta_punctuation_fullstop_truecase/resolve/d1769a597ce8dfaa070d436bc67d4ee761f58884/model.onnx",
        bytes: 1_112_481_438,
        sha256: "c43ca686dabc237c3b06be834b9423c07580fef7e2b1a6c09976f7d60caa5d89",
    },
    ModelFile {
        file: LLM_FILE,
        url: "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/e87f176479d0855a907a41277aca2f8ee7a09523/Qwen3.5-4B-Q4_K_M.gguf",
        bytes: 2_740_937_888,
        sha256: "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
    },
];

pub fn total_bytes() -> u64 {
    MANIFEST.iter().map(|m| m.bytes).sum()
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub ready: bool,
    pub have_bytes: u64,
    pub total_bytes: u64,
}

fn ok_marker(path: &Path) -> PathBuf {
    path.with_extension(format!("{}.ok", path.extension().and_then(|e| e.to_str()).unwrap_or("")))
}

fn part_path(path: &Path) -> PathBuf {
    path.with_extension(format!("{}.part", path.extension().and_then(|e| e.to_str()).unwrap_or("")))
}

fn is_done(dir: &Path, m: &ModelFile) -> bool {
    let path = dir.join(m.file);
    std::fs::metadata(&path).map(|md| md.len() == m.bytes).unwrap_or(false) && ok_marker(&path).exists()
}

pub fn status(dir: &Path) -> Status {
    let have = MANIFEST
        .iter()
        .map(|m| {
            let path = dir.join(m.file);
            if is_done(dir, m) {
                m.bytes
            } else {
                std::fs::metadata(part_path(&path)).map(|md| md.len().min(m.bytes)).unwrap_or(0)
            }
        })
        .sum();
    Status { ready: MANIFEST.iter().all(|m| is_done(dir, m)), have_bytes: have, total_bytes: total_bytes() }
}

/// Download whatever is missing. `progress(done_bytes, total_bytes)` across all files.
pub async fn download(dir: &Path, cancel: &Cancel, progress: &mut (dyn FnMut(u64, u64) + Send)) -> Result<()> {
    let http = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(20))
        .read_timeout(std::time::Duration::from_secs(60))
        .build()?;
    let total = total_bytes();
    let mut base = 0u64;
    for m in MANIFEST {
        if is_done(dir, m) {
            base += m.bytes;
            progress(base, total);
            continue;
        }
        let path = dir.join(m.file);
        download_one(&http, m, &path, cancel, &mut |got| progress(base + got, total)).await?;
        base += m.bytes;
    }
    Ok(())
}

async fn download_one(
    http: &reqwest::Client,
    m: &ModelFile,
    path: &Path,
    cancel: &Cancel,
    progress: &mut (dyn FnMut(u64) + Send),
) -> Result<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(Error::other)?;
    }
    let part = part_path(path);
    let mut have = tokio::fs::metadata(&part).await.map(|md| md.len()).unwrap_or(0);
    if have > m.bytes {
        tokio::fs::remove_file(&part).await.ok();
        have = 0;
    }
    if have < m.bytes {
        let mut req = http.get(m.url);
        if have > 0 {
            req = req.header(reqwest::header::RANGE, format!("bytes={have}-"));
        }
        let resp = req.send().await?.error_for_status()?;
        let resumed = resp.status() == reqwest::StatusCode::PARTIAL_CONTENT;
        let mut f = if resumed {
            tokio::fs::OpenOptions::new().append(true).open(&part).await.map_err(Error::other)?
        } else {
            have = 0; // server ignored the range: start over
            tokio::fs::File::create(&part).await.map_err(Error::other)?
        };
        progress(have);
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            if cancelled(cancel) {
                f.flush().await.ok();
                return Err(Error::Cancelled);
            }
            let chunk = chunk?;
            f.write_all(&chunk).await.map_err(|e| Error::other(format!("no hay espacio o no se pudo escribir: {e}")))?;
            have += chunk.len() as u64;
            progress(have);
        }
        f.flush().await.map_err(Error::other)?;
    }
    if have != m.bytes {
        return Err(Error::other("la descarga se interrumpió; vuelva a intentar"));
    }
    let digest = sha256_file(&part).await?;
    if digest != m.sha256 {
        tokio::fs::remove_file(&part).await.ok();
        return Err(Error::other(format!("{} llegó dañado; vuelva a intentar", m.file)));
    }
    tokio::fs::rename(&part, path).await.map_err(Error::other)?;
    tokio::fs::write(ok_marker(path), digest).await.map_err(Error::other)?;
    Ok(())
}

async fn sha256_file(path: &Path) -> Result<String> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || -> Result<String> {
        use std::io::Read;
        let mut f = std::fs::File::open(&path).map_err(Error::other)?;
        let mut h = Sha256::new();
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let n = f.read(&mut buf).map_err(Error::other)?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
        Ok(format!("{:x}", h.finalize()))
    })
    .await
    .map_err(Error::other)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_is_sane() {
        assert_eq!(total_bytes(), 531 + 9_096_718 + 1_112_481_438 + 2_740_937_888);
        for m in MANIFEST {
            assert!(m.url.ends_with(m.file.rsplit('/').next().unwrap()), "{}", m.file);
            assert_eq!(m.sha256.len(), 64);
        }
    }

    #[test]
    fn marker_and_part_names() {
        let p = Path::new("/x/punct/model.onnx");
        assert_eq!(ok_marker(p), Path::new("/x/punct/model.onnx.ok"));
        assert_eq!(part_path(p), Path::new("/x/punct/model.onnx.part"));
    }

    #[test]
    fn empty_dir_not_ready() {
        let s = status(Path::new("/nonexistent-t2w"));
        assert!(!s.ready);
        assert_eq!(s.have_bytes, 0);
    }
}
