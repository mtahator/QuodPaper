//! What real work says of a server's model (contract: *The state of a model*), and the model that
//! every request of a chat's call keeps.

use std::time::{Duration, Instant};

use ep_bus::{CommandError, Cx};
use ep_inference_contract::{LlmRequest, ModelCheck, Server, errors, events};
use ep_inference_core::BackendError;
use ep_inference_remote::asked_to_wait;
use serde_json::json;

use crate::Inference;
use crate::modes::{self, CHAT, Goes};
use crate::servers::kind_of;

/// A call of the chat is over by then.
const CALL: Duration = Duration::from_secs(3600);

/// Two refusals of the same kind: the text of one may name the request.
fn same(a: &str, b: &str) -> bool {
    a == b || (a.starts_with("HTTP ") && a.get(..8) == b.get(..8))
}

/// The request was at fault, not the model: too long, or with a setting it does not take.
fn of_the_request(why: &str) -> bool {
    ["HTTP 400", "HTTP 413", "HTTP 422"]
        .iter()
        .any(|s| why.starts_with(s))
        && !["api key", "api_key", "credit", "billing"]
            .iter()
            .any(|w| why.to_lowercase().contains(w))
}

/// What a model did, as it is kept.
pub(crate) fn found(was: Option<&ModelCheck>, why: Option<String>, now: i64) -> ModelCheck {
    let was = was.cloned().unwrap_or_default();
    let wait = why.as_deref().and_then(asked_to_wait);
    ModelCheck {
        ok: why.is_none(),
        worked: why.is_none() || was.ok || was.worked,
        again_at: wait.map(|s| now.saturating_add(i64::try_from(s).unwrap_or(0) * 1000)),
        error: why,
        at: now,
        ..was
    }
}

/// Is what was found now news? A service that fails the same way again changes nothing.
fn news(s: &Server, model: &str, why: Option<&str>, now: i64) -> bool {
    let was = s.checks.get(model);
    match (was, why) {
        (None, _) => true,
        // It answers: also what another model said of the key or the credit is over.
        (Some(w), None) => !w.ok || s.checks.values().any(|o| !o.ok && o.at > w.at),
        (Some(w), Some(why)) => {
            w.ok || !same(w.error.as_deref().unwrap_or_default(), why)
                || (asked_to_wait(why).is_some() && w.again_at.is_none_or(|t| t < now))
        }
    }
}

impl Inference {
    /// Keep what a server's model did with real work, and tell when that is new.
    pub(crate) fn told<T>(&self, cx: &Cx, to: Option<&str>, r: &Result<T, BackendError>) {
        let Some((id, model)) = to.and_then(|t| t.split_once('/')) else {
            return;
        };
        let why = match r {
            Ok(_) => None,
            Err(BackendError::Cancelled) => return,
            Err(BackendError::Failed(w) | BackendError::Busy(w)) => Some(w.clone()),
            Err(e) => Some(e.to_string()),
        };
        if why.as_deref().is_some_and(of_the_request) {
            return;
        }
        let now = cx.clock.now_ms();
        let Ok(server) = self.server(id) else { return };
        if !server.models.iter().any(|m| m == model) || !news(&server, model, why.as_deref(), now) {
            return;
        }
        let kept = self.change(|c| {
            if let Some(s) = c.servers.iter_mut().find(|s| s.id == id) {
                let was = s.checks.get(model);
                // Work was given to it without a check: it keeps that work, as one that answered.
                let trusted = was.is_none_or(|c| c.error.is_none());
                let mut check = found(was, why, now);
                check.worked |= trusted;
                s.checks.insert(model.to_owned(), check);
            }
        });
        if let Err(e) = kept {
            tracing::warn!(%e, "the state of a model was not kept");
        }
        self.publish(events::MODELS_CHANGED, json!({}), cx);
    }

    /// Give a request of the chat its model: the one that was asked for, when it is ticked, else the
    /// one chosen last. Every later request of the same `call` keeps it, whatever is changed in the
    /// meantime: an answer ends with the model it began with.
    pub(crate) fn settle(&self, req: &mut LlmRequest) -> Result<(), CommandError> {
        let chat = match kind_of(&req.task) {
            CHAT => true,
            // The chat reads a paper for a question with its own model.
            "reading" => req.model.is_some(),
            _ => false,
        };
        if !chat {
            req.model = None;
            return Ok(());
        }
        let mut begun = self.begun.lock();
        begun.retain(|_, (_, at)| at.elapsed() < CALL);
        if let Some((to, _)) = req.call.as_ref().and_then(|c| begun.get(c))
            && req.model.as_ref().is_none_or(|m| m == to)
        {
            req.model = Some(to.clone());
            return Ok(());
        }
        let asked = req.model.take();
        let to = {
            let files = self.files();
            modes::chat_model(&self.choices.read(), asked.as_deref(), files.as_ref())
        };
        if let (Some(m), None) = (&asked, &to) {
            return Err(CommandError::failed(
                errors::NOT_OFFERED,
                format!("{m} is not ticked for the chat; choose a model in the chat"),
            ));
        }
        if let (Some(to), Some(call)) = (&to, &req.call) {
            begun.insert(call.clone(), (to.clone(), Instant::now()));
        }
        req.model = to;
        Ok(())
    }

    /// A chat about papers kept offline: a ticked model on this computer, when the chosen one is not.
    pub(crate) fn chat_here(&self, here: impl Fn(&str) -> bool) -> Option<Goes> {
        let files = self.files();
        let all = modes::ticked(&self.choices.read(), files.as_ref());
        all.iter()
            .map(|m| Goes::read(m))
            .find(|to| to.server().is_none_or(&here))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(checks: &[(&str, ModelCheck)]) -> Server {
        let mut s: Server = serde_json::from_value(json!({
            "id": "s", "kind": "openai", "name": "S", "address": "https://api.example.com" }))
        .unwrap();
        s.checks = checks
            .iter()
            .map(|(m, c)| ((*m).to_owned(), c.clone()))
            .collect();
        s
    }

    #[test]
    fn only_news_is_kept() {
        let ok = found(None, None, 10);
        assert!(ok.ok && ok.worked && ok.at == 10);
        let key = "HTTP 401: invalid key (request 1)";
        assert!(news(&server(&[]), "a", None, 11));
        assert!(!news(&server(&[("a", ok.clone())]), "a", None, 11));
        assert!(news(&server(&[("a", ok.clone())]), "a", Some(key), 11));
        let bad = found(Some(&ok), Some(key.into()), 20);
        assert!(!bad.ok && bad.worked, "it answered once");
        let s = server(&[("a", ok), ("b", bad)]);
        assert!(!news(
            &s,
            "b",
            Some("HTTP 401: invalid key (request 2)"),
            21
        ));
        assert!(news(&s, "b", Some("HTTP 402: no credit"), 21));
        assert!(news(&s, "a", None, 30), "the key is good again");
        assert!(!found(None, Some("no".into()), 1).worked);
    }

    #[test]
    fn a_request_that_is_wrong_says_nothing_of_the_model() {
        assert!(of_the_request("HTTP 400: the text is too long"));
        assert!(!of_the_request("HTTP 400: API key not valid"));
        assert!(!of_the_request("HTTP 429: slow down"));
    }

    #[test]
    fn when_it_is_free_again_is_known_only_from_the_service() {
        let said = found(
            None,
            Some("HTTP 429: slow down (asks to wait 30 s)".into()),
            1000,
        );
        assert_eq!(said.again_at, Some(31_000));
        let s = server(&[("a", said)]);
        let again = Some("HTTP 429: slow down (asks to wait 30 s)");
        assert!(!news(&s, "a", again, 2000) && news(&s, "a", again, 32_000));
        assert_eq!(
            found(None, Some("HTTP 429: busy".into()), 1000).again_at,
            None
        );
    }
}
