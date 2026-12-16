//! Embedding paragraphs: the pinned `llama-server` with a local GGUF model, or repeatable fake
//! vectors for tests.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use ep_inference_contract::EmbedKind;

/// Paragraphs sent in one request.
pub const BATCH: usize = 32;

pub trait Embedder {
    /// Model id written into the manifest.
    fn id(&self) -> String;
    /// One vector per text.
    fn embed(&mut self, texts: &[String]) -> anyhow::Result<Vec<Vec<f32>>>;
}

/// Vectors from the words of a text (hashed into 64 buckets): repeatable, and texts that share
/// words are near. For tests and dry runs only.
pub struct Fake;

pub const FAKE_DIMS: usize = 64;

impl Embedder for Fake {
    fn id(&self) -> String {
        "fake-words-64".into()
    }

    fn embed(&mut self, texts: &[String]) -> anyhow::Result<Vec<Vec<f32>>> {
        Ok(texts
            .iter()
            .map(|t| {
                let mut v = vec![0.0_f32; FAKE_DIMS];
                for w in t
                    .split(|c: char| !c.is_alphanumeric())
                    .filter(|w| w.len() > 2)
                {
                    let h = w
                        .to_lowercase()
                        .bytes()
                        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
                            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
                        });
                    v[usize::try_from(h % FAKE_DIMS as u64).unwrap_or(0)] += 1.0;
                }
                v
            })
            .collect())
    }
}

/// `llama-server --embedding` on 127.0.0.1, with a key, stopped when dropped.
pub struct LlamaServer {
    child: Child,
    port: u16,
    key: String,
    model: String,
    body: PathBuf,
}

impl LlamaServer {
    /// Start `exe` with `model` and wait until it answers.
    pub fn start(exe: &Path, model: &Path, work: &Path) -> anyhow::Result<Self> {
        anyhow::ensure!(
            exe.exists(),
            "{} not found (cargo xtask fetch-natives)",
            exe.display()
        );
        anyhow::ensure!(model.exists(), "{} not found", model.display());
        let port = std::net::TcpListener::bind("127.0.0.1:0")?
            .local_addr()?
            .port();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let key = format!("{:x}{nanos:x}", std::process::id());
        std::fs::create_dir_all(work)?;
        let child = Command::new(exe)
            .arg("--model")
            .arg(model)
            .args([
                "--embedding",
                "--host",
                "127.0.0.1",
                "--port",
                &port.to_string(),
            ])
            .args([
                "--api-key",
                &key,
                "--ctx-size",
                "8192",
                "--batch-size",
                "8192",
                "--ubatch-size",
                "8192",
            ])
            .args(["--parallel", "1"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("starting {}", exe.display()))?;
        let model_name = model
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let mut s = Self {
            child,
            port,
            key,
            model: model_name,
            body: work.join("embed-request.json"),
        };
        let started = Instant::now();
        loop {
            if s.health()? {
                return Ok(s);
            }
            if let Some(status) = s.child.try_wait()? {
                bail!("llama-server stopped while starting ({status})");
            }
            if started.elapsed() > Duration::from_secs(120) {
                bail!("llama-server did not answer within 120 s");
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    fn health(&self) -> anyhow::Result<bool> {
        let out = Command::new("curl")
            .args([
                "--silent",
                "--output",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            ])
            .args(["--write-out", "%{http_code}", "--max-time", "2"])
            .arg(format!("http://127.0.0.1:{}/health", self.port))
            .output()?;
        Ok(String::from_utf8_lossy(&out.stdout).trim() == "200")
    }
}

impl Drop for LlamaServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Embedder for LlamaServer {
    fn id(&self) -> String {
        self.model.clone()
    }

    fn embed(&mut self, texts: &[String]) -> anyhow::Result<Vec<Vec<f32>>> {
        let input: Vec<String> = texts
            .iter()
            .map(|t| ep_inference_core::embed::input(&self.model, EmbedKind::Passage, t))
            .collect();
        let body = serde_json::json!({ "input": input, "model": self.model });
        std::fs::write(&self.body, serde_json::to_vec(&body)?)?;
        let out = Command::new("curl")
            .args(["--silent", "--show-error", "--max-time", "600"])
            .args(["--header", "Content-Type: application/json", "--header"])
            .arg(format!("Authorization: Bearer {}", self.key))
            .arg("--data-binary")
            .arg(format!("@{}", self.body.display()))
            .arg(format!("http://127.0.0.1:{}/v1/embeddings", self.port))
            .output()
            .context("running curl")?;
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).with_context(|| {
            format!(
                "llama-server: {}",
                String::from_utf8_lossy(&out.stdout)
                    .chars()
                    .take(300)
                    .collect::<String>()
            )
        })?;
        let mut rows: Vec<(u64, Vec<f32>)> = v["data"]
            .as_array()
            .context("no data in the embedding answer")?
            .iter()
            .map(|d| {
                let e = d["embedding"].as_array().map(|a| {
                    #[allow(clippy::cast_possible_truncation)] // f64 from JSON to the f32 we store
                    a.iter()
                        .filter_map(serde_json::Value::as_f64)
                        .map(|x| x as f32)
                        .collect()
                });
                (d["index"].as_u64().unwrap_or(0), e.unwrap_or_default())
            })
            .collect();
        rows.sort_by_key(|r| r.0);
        anyhow::ensure!(
            rows.len() == texts.len(),
            "{} vectors for {} texts",
            rows.len(),
            texts.len()
        );
        Ok(rows.into_iter().map(|r| r.1).collect())
    }
}
