//! The bundled llama.cpp `llama-server`, started only while paragraphing and always killed after.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::process::{Child, Command};

use super::{paragraphs, Error, Result};

pub struct LlamaServer {
    child: Child,
    base: String,
    http: reqwest::Client,
}

/// `-t` (writing the answer: memory-bound, physical cores) and `-tb` (reading the prompt: every
/// thread). `None` = auto, whole CPU; `Some(n)` caps both.
pub fn thread_args(threads: Option<u32>) -> [String; 4] {
    let logical = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4) as u32;
    let (gen, batch) = match threads {
        None => ((logical / 2).max(1), logical),
        Some(n) => {
            let n = n.clamp(1, logical);
            (n, n)
        }
    };
    ["-t".into(), gen.to_string(), "-tb".into(), batch.to_string()]
}

fn free_port() -> Result<u16> {
    let l = std::net::TcpListener::bind("127.0.0.1:0").map_err(Error::other)?;
    Ok(l.local_addr().map_err(Error::other)?.port())
}

impl LlamaServer {
    pub async fn start(exe: &Path, model: &Path, threads: Option<u32>, log: Option<PathBuf>) -> Result<Self> {
        if !exe.exists() {
            return Err(Error::other(format!("falta llama-server en {}", exe.display())));
        }
        if !model.exists() {
            return Err(Error::ModelsMissing);
        }
        let port = free_port()?;
        let mut cmd = Command::new(exe);
        cmd.arg("-m")
            .arg(model)
            .args(["--host", "127.0.0.1", "--port", &port.to_string()])
            .args(thread_args(threads))
            .args(["-c", "4096", "--no-webui", "-np", "1", "--jinja", "--reasoning-budget", "0"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .kill_on_drop(true);
        match log.and_then(|p| std::fs::File::create(p).ok()) {
            Some(f) => cmd.stderr(f),
            None => cmd.stderr(std::process::Stdio::null()),
        };
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        if let Some(dir) = exe.parent() {
            cmd.current_dir(dir); // the DLLs / .so files sit next to the executable
        }
        let child = cmd.spawn().map_err(|e| Error::other(format!("no se pudo iniciar el modelo: {e}")))?;
        let mut server = Self { child, base: format!("http://127.0.0.1:{port}"), http: reqwest::Client::new() };
        server.wait_ready().await?;
        Ok(server)
    }

    async fn wait_ready(&mut self) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(180);
        while Instant::now() < deadline {
            if let Ok(Some(status)) = self.child.try_wait() {
                return Err(Error::other(format!("el modelo se cerró al iniciar ({status})")));
            }
            if let Ok(r) = self.http.get(format!("{}/health", self.base)).timeout(Duration::from_secs(2)).send().await {
                if r.status().is_success() {
                    return Ok(());
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        Err(Error::other("el modelo tardó demasiado en iniciar"))
    }

    /// One window → the model's raw JSON answer.
    pub async fn ask(&self, prompt: String) -> Result<String> {
        let body = json!({
            "messages": [{"role": "user", "content": prompt}],
            "temperature": 0,
            "max_tokens": 200,
            "chat_template_kwargs": {"enable_thinking": false},
            "response_format": {"type": "json_schema", "json_schema": {"schema": paragraphs::schema()}},
        });
        let v: Value = self
            .http
            .post(format!("{}/v1/chat/completions", self.base))
            .json(&body)
            .timeout(Duration::from_secs(1800))
            .send()
            .await
            .map_err(|e| Error::other(format!("el modelo no respondió: {e}")))?
            .error_for_status()
            .map_err(|e| Error::other(format!("el modelo respondió con error: {e}")))?
            .json()
            .await
            .map_err(Error::other)?;
        Ok(v.pointer("/choices/0/message/content").and_then(Value::as_str).unwrap_or("").to_string())
    }

    pub async fn stop(mut self) {
        let _ = self.child.kill().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thread_args_auto_and_capped() {
        let logical = std::thread::available_parallelism().unwrap().get() as u32;
        let auto = thread_args(None);
        assert_eq!(auto[1], (logical / 2).max(1).to_string());
        assert_eq!(auto[3], logical.to_string());
        let capped = thread_args(Some(2));
        assert_eq!((capped[1].as_str(), capped[3].as_str()), ("2", "2"));
        assert_eq!(thread_args(Some(10_000))[1], logical.to_string());
    }
}
