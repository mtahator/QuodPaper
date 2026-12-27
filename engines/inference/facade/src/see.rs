//! Questions with pictures to the model the person chose for equations (contract: *Pictures on a
//! server*). Apart from *Looking at pictures*, which stays on this computer: this work goes to a
//! server, so it has no default. It runs only when the person routed it, and never for a paper
//! that must stay here.

use std::sync::Arc;
use std::time::Instant;

use ep_bus::{CommandError, Cx};
use ep_inference_contract::{LlmRequest, Message, Sensitivity, errors, events};
use ep_inference_core::{Image, PICTURE, prepare};
use serde_json::json;

use crate::servers::EQUATIONS;
use crate::{Inference, from_backend};

/// Room for one answer, with what is thought before it.
const ANSWER: u32 = 6000;

/// A piece of a question.
#[derive(Clone, Debug)]
pub enum Seen {
    /// Words.
    Words(String),
    /// A picture as PNG.
    Png(Vec<u8>),
}

impl Inference {
    /// The model that reads equations now, and whether it is on this computer; none when the
    /// person chose none.
    #[must_use]
    pub fn equation_model(&self) -> Option<(String, bool)> {
        let to = self.route(EQUATIONS)?;
        let (id, model) = to.split_once('/')?;
        let here = self.server(id).is_ok_and(|s| s.on_this_computer);
        Some((model.to_string(), here))
    }

    /// Ask the model for equations one question with pictures. The person's consent is the
    /// caller's to ask for.
    ///
    /// # Errors
    /// No model was chosen for this work, the paper must stay here, or the model gave no answer.
    pub async fn see(
        &self,
        cx: &Cx,
        system: &str,
        question: Vec<Seen>,
        sensitivity: Sensitivity,
    ) -> Result<String, CommandError> {
        let mut images = Vec::new();
        let mut words = Vec::new();
        for q in question {
            words.push(match q {
                // A mark in the words themselves would move the pictures.
                Seen::Words(w) => w.replace(PICTURE, " "),
                Seen::Png(bytes) => {
                    images.push(Image {
                        media_type: "image/png".into(),
                        bytes: Arc::new(bytes),
                    });
                    PICTURE.to_string()
                }
            });
        }
        let mut req = LlmRequest::new(
            EQUATIONS,
            vec![Message::system(system), Message::user(words.join("\n"))],
        );
        req.sensitivity = sensitivity;
        req.limits.max_tokens = ANSWER;
        if self.equation_model().is_none() {
            return Err(CommandError::failed(
                errors::NO_VISION_MODEL,
                "no model was chosen for equations",
            ));
        }
        let to = self.goes_to(&req);
        let (backend, why) = self.served(&req, to.as_deref()).ok_or_else(|| {
            CommandError::failed(
                errors::REMOTE_NOT_ALLOWED,
                "this paper may only go to a model on this computer",
            )
        })?;
        let model = backend.model().unwrap_or_default();
        self.publish(
            events::ROUTE_DECIDED,
            json!({ "task": EQUATIONS, "backend": backend.name(), "model": model, "reason": why, "server": true, "pictures": images.len() }),
            cx,
        );
        let mut prepared = prepare(&req);
        prepared.images = images;
        let started = Instant::now();
        let cancelled = || cx.is_cancelled();
        let c = backend
            .complete(&prepared, &|_| {}, &cancelled)
            .await
            .map_err(from_backend)?;
        tracing::info!(
            task = EQUATIONS, %model, cut = c.cut, read = c.prompt_tokens, written = c.completion_tokens,
            ms = started.elapsed().as_millis(), "a model looked at an equation"
        );
        Ok(if c.cut { String::new() } else { c.text })
    }
}
