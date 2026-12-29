//! Questions with pictures to the model the person chose for equations (contract: *Pictures on a
//! server*). Apart from *Looking at pictures*, which stays on this computer: this work goes to a
//! server, so it has no default. It runs only when the person routed it, and never for a paper
//! that must stay here.

use std::sync::Arc;
use std::time::Instant;

use ep_bus::{Clock, CommandError, Cx, SystemClock};
use ep_inference_contract::{
    EQUATIONS_CHECK, EquationsCheck, EquationsModel, LlmRequest, Message, ModelCheck, Sensitivity,
    errors, events,
};
use ep_inference_core::{Image, PICTURE, prepare};
use serde_json::json;

use crate::servers::EQUATIONS;
use crate::{Inference, from_backend};

/// Room for one answer, with what is thought before it.
const ANSWER: u32 = 6000;

/// Whose picture is shown, and why.
#[derive(Clone, Debug, Default)]
pub struct Whose {
    /// How far it may go.
    pub sensitivity: Sensitivity,
    /// The papers (ids) it is from: what is used is counted for them.
    pub papers: Vec<String>,
    /// The app does this by itself: it stops at the limit of the paper.
    pub background: bool,
}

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
        let to = self.route(EQUATIONS);
        let (id, model) = to.server()?.split_once('/')?;
        let here = self.server(id).is_ok_and(|s| s.on_this_computer);
        Some((model.to_string(), here))
    }

    /// The model that reads equations now, with what is known of it and what it may do.
    pub(crate) fn equations_now(&self) -> Option<EquationsModel> {
        let to = self.route(EQUATIONS);
        let to = to.server()?;
        let (id, model) = to.split_once('/')?;
        let server = self.server(id).ok()?;
        let check = server
            .checks
            .get(model)
            .and_then(|c| c.equations.as_ref())
            .filter(|c| c.version == EQUATIONS_CHECK);
        let said = self.choices.read().enhance.clone();
        Some(EquationsModel {
            model: model.to_owned(),
            here: server.on_this_computer,
            fit: check.map(|c| c.fit),
            keeps_meaning: check.is_some_and(|c| c.keeps_meaning),
            enhance: said.filter(|(of, _)| *of == to).map(|(_, yes)| yes),
            server: server.name,
        })
    }

    /// Whether the model for equations may work by itself: it keeps their meaning, and the person
    /// said yes to it.
    #[must_use]
    pub fn may_enhance(&self) -> bool {
        self.equations_now()
            .is_some_and(|m| m.keeps_meaning && m.enhance == Some(true))
    }

    /// Keep what the check of the model for equations found.
    ///
    /// # Errors
    /// Another model was chosen meanwhile, or it could not be written down.
    pub fn keep_equations_check(
        &self,
        model: &str,
        check: EquationsCheck,
    ) -> Result<(), CommandError> {
        let to = self.route(EQUATIONS);
        let Some((id, _)) = to
            .server()
            .and_then(|to| to.split_once('/'))
            .filter(|(_, m)| *m == model)
        else {
            return Err(CommandError::failed(
                errors::NO_VISION_MODEL,
                "another model was chosen for equations meanwhile",
            ));
        };
        self.change(|c| {
            if let Some(s) = c.servers.iter_mut().find(|s| s.id == id) {
                // It answered, so a model never checked before is known to be there.
                s.checks
                    .entry(model.to_owned())
                    .or_insert_with(|| ModelCheck {
                        ok: true,
                        worked: true,
                        ..ModelCheck::default()
                    })
                    .equations = Some(check);
            }
        })?;
        // What waits for a suitable model looks again.
        if let Some(bus) = self.bus.read().upgrade() {
            bus.events()
                .publish(events::MODELS_CHANGED, json!({}), SystemClock.now_ms());
        }
        Ok(())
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
        whose: Whose,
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
        req.sensitivity = whose.sensitivity;
        req.papers = whose.papers;
        req.background = whose.background;
        req.limits.max_tokens = ANSWER;
        if self.equation_model().is_none() {
            return Err(CommandError::failed(
                errors::NO_VISION_MODEL,
                "no model was chosen for equations",
            ));
        }
        let to = self.goes_to(&req);
        let (backend, why) = self.served(&req, to.server()).ok_or_else(|| {
            CommandError::failed(
                errors::REMOTE_NOT_ALLOWED,
                "this paper may only go to a model on this computer",
            )
        })?;
        let paid = !backend.is_free();
        if paid {
            self.within_limit(cx, &req.papers, req.background).await?;
        }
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
        let r = backend.complete(&prepared, &|_| {}, &cancelled).await;
        self.told(cx, to.server(), &r);
        let c = r.map_err(from_backend)?;
        if paid {
            self.count_use(cx, &req.papers, &prepared, &c);
        }
        tracing::info!(
            task = EQUATIONS, %model, cut = c.cut, read = c.prompt_tokens, written = c.completion_tokens,
            ms = started.elapsed().as_millis(), "a model looked at an equation"
        );
        Ok(if c.cut { String::new() } else { c.text })
    }
}
