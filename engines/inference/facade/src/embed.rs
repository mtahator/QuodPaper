//! Vectors for search by meaning (contract: *Embeddings*; plan 2026-12-12 B1): an embedding model
//! found in the model folders runs in a small server of its own on the processor, beside the
//! language model, started on first use and stopped when it has not been used for ten minutes.

use std::sync::Arc;
use std::time::{Duration, Instant};

use ep_bus::{CommandError, Cx};
use ep_inference_adapter_llamacpp::{Config, LlamaCppSidecar};
use ep_inference_contract::{EmbedRequest, Embedded, Embedder, ModelKind, errors};
use ep_inference_core::embed;

use crate::catalog::{Catalog, Found};
use crate::{Inference, from_backend};

/// Vectors of texts, in place of a model (tests, other runtimes).
pub type EmbedFn = Arc<dyn Fn(&[String]) -> Result<Vec<Vec<f32>>, String> + Send + Sync>;

/// Texts of one call, and of one request to the server.
const MOST: usize = 64;
const BATCH: usize = 32;
/// Tokens the model reads of one text (e5: 512).
const CONTEXT: u32 = 512;
/// Unused this long, the server is stopped.
const IDLE: Duration = Duration::from_secs(600);

/// The embedding model to use: the smallest found (they are all small; the smallest starts first).
fn model_of(c: &Catalog) -> Option<&Found> {
    c.models
        .iter()
        .filter(|m| m.kind == ModelKind::Embedding)
        .min_by_key(|m| (m.size, m.id.clone()))
}

impl Inference {
    /// Use `f` for vectors, reported as `model` (tests; another runtime).
    pub fn use_embeddings(&self, model: &str, f: EmbedFn) {
        *self.embed_fake.write() = Some((model.to_string(), f));
    }

    /// The embedding model `embed` would use; nothing is started.
    pub(crate) async fn embedder(self: &Arc<Self>) -> Option<Embedder> {
        if let Some((model, _)) = self.embed_fake.read().as_ref() {
            return Some(Embedder {
                model: model.clone(),
            });
        }
        // Without a process starter (tests) nothing can run.
        self.spawner.as_ref()?;
        let c = self.searched(false).await;
        model_of(&c).map(|m| Embedder {
            model: m.id.clone(),
        })
    }

    /// Vectors of texts.
    ///
    /// # Errors
    /// No embedding model or runtime, or the model failed.
    pub(crate) async fn embed(
        self: &Arc<Self>,
        cx: &Cx,
        i: EmbedRequest,
    ) -> Result<Embedded, CommandError> {
        if i.texts.len() > MOST {
            return Err(CommandError::failed(
                errors::TOO_MANY_TEXTS,
                format!("at most {MOST} texts at a time"),
            ));
        }
        let fake = self.embed_fake.read().clone();
        let (model, vectors) = if let Some((model, f)) = fake {
            let texts: Vec<String> = i
                .texts
                .iter()
                .map(|t| embed::input(&model, i.kind, t))
                .collect();
            let v = f(&texts).map_err(|m| CommandError::failed(errors::START_FAILED, m))?;
            (model, v)
        } else {
            let sidecar = self.embedding_server(cx).await?;
            let model = sidecar.config().model_id.clone();
            let texts: Vec<String> = i
                .texts
                .iter()
                .map(|t| embed::input(&model, i.kind, t))
                .collect();
            let mut v = Vec::with_capacity(texts.len());
            for chunk in texts.chunks(BATCH) {
                if cx.is_cancelled() {
                    return Err(CommandError::Cancelled);
                }
                v.extend(sidecar.embed(chunk).await.map_err(from_backend)?);
            }
            *self.embed_used.lock() = Instant::now();
            (model, v)
        };
        let dims = vectors.first().map_or(0, Vec::len);
        Ok(Embedded {
            model,
            dims: u32::try_from(dims).unwrap_or(0),
            vectors,
        })
    }

    /// The embedding server, started when needed (one at a time).
    async fn embedding_server(
        self: &Arc<Self>,
        _cx: &Cx,
    ) -> Result<Arc<LlamaCppSidecar>, CommandError> {
        let c = self.searched(false).await;
        let model = model_of(&c)
            .ok_or_else(|| {
                CommandError::failed(errors::NO_EMBEDDING_MODEL, "no embedding model was found")
            })?
            .clone();
        let _one = self.embed_starting.lock().await;
        let running = self.embed_server.read().clone();
        if let Some(s) = running
            && s.config().model == model.path
            && s.is_running().await
        {
            // In use from now on: it is not stopped as unused before the texts arrive.
            *self.embed_used.lock() = Instant::now();
            return Ok(s);
        }
        let (backend, exe) = self.runtime();
        let exe = exe
            .ok_or_else(|| CommandError::failed(errors::NO_RUNTIME, "no llama.cpp build found"))?;
        let spawner = self
            .spawner
            .clone()
            .ok_or_else(|| CommandError::failed(errors::NO_RUNTIME, "no process starter"))?;
        let sidecar = Arc::new(LlamaCppSidecar::new(
            Config {
                exe,
                model: model.path.clone(),
                mmproj: None,
                mmproj_on_cpu: false,
                model_id: model.id.clone(),
                context: CONTEXT,
                // On the processor: small and quick there, and the card stays for the language model.
                gpu_layers: Some(0),
                device: None,
                compact: false,
                backend: format!("{backend:?}").to_lowercase(),
                log_file: self.log_file.clone(),
                embedding: true,
            },
            spawner,
        ));
        let took = sidecar.start().await.map_err(from_backend)?;
        tracing::info!(model = %model.id, ms = took.as_millis(), "embedding model started");
        *self.embed_server.write() = Some(sidecar.clone());
        *self.embed_used.lock() = Instant::now();
        // Stopped when unused for a while.
        let me = Arc::downgrade(self);
        let watched = Arc::downgrade(&sidecar);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(60)).await;
                let (Some(me), Some(s)) = (me.upgrade(), watched.upgrade()) else {
                    return;
                };
                if me.embed_used.lock().elapsed() > IDLE {
                    let current = me.embed_server.read().clone();
                    if current.is_some_and(|c| Arc::ptr_eq(&c, &s)) {
                        *me.embed_server.write() = None;
                    }
                    s.stop().await;
                    tracing::info!("embedding model stopped (unused)");
                    return;
                }
            }
        });
        Ok(sidecar)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn found(id: &str, size: u64, kind: ModelKind) -> Found {
        Found {
            id: id.into(),
            name: id.into(),
            path: PathBuf::from(format!("{id}.gguf")),
            size,
            licence: String::new(),
            kind,
            architecture: "bert".into(),
            quantisation: None,
            context: 512,
            cache_per_token: None,
        }
    }

    #[test]
    fn the_smallest_embedding_model_is_used_never_a_chat_model() {
        let c = Catalog {
            models: vec![
                found("qwen", 2_000, ModelKind::Chat),
                found("nomic", 140, ModelKind::Embedding),
                found("e5-small", 35, ModelKind::Embedding),
            ],
            ..Catalog::default()
        };
        assert_eq!(model_of(&c).map(|m| m.id.as_str()), Some("e5-small"));
        let none = Catalog {
            models: vec![found("qwen", 2_000, ModelKind::Chat)],
            ..Catalog::default()
        };
        assert!(model_of(&none).is_none());
    }
}
