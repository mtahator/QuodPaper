//! The Document engine's view of the model the person chose for equations: the Inference engine
//! asks it, and the Knowledge engine says which papers must stay on this computer.

use std::sync::Arc;

use ep_bus::{Bus, CommandError, Cx, Link};
use ep_document::{PictureModel, Shown};
use ep_inference::contract::{Sensitivity, errors};
use ep_inference::{Inference, Seen};
use ep_inference_client::Model;
use ep_types::Hash;
use futures::future::BoxFuture;

/// See the module.
pub(crate) struct EquationModel {
    inference: Arc<Inference>,
    asks: Model,
}

impl EquationModel {
    pub(crate) fn new(inference: Arc<Inference>, bus: &Arc<Bus>) -> Self {
        let link = Link::default();
        link.set(bus);
        Self {
            inference,
            asks: Model::new(link),
        }
    }

    /// Whether this file may leave the computer. No answer means it may not.
    async fn sensitivity(&self, cx: &Cx, file: &Hash) -> Sensitivity {
        let none: [&str; 0] = [];
        self.asks.of_papers(cx, &none, &[file.to_hex()], None).await
    }
}

impl PictureModel for EquationModel {
    fn who<'a>(
        &'a self,
        cx: &'a Cx,
        file: &'a Hash,
    ) -> BoxFuture<'a, Result<String, CommandError>> {
        Box::pin(async move {
            let (model, here) = self.inference.equation_model().ok_or_else(|| {
                CommandError::failed(errors::NO_VISION_MODEL, "no model was chosen for equations")
            })?;
            if !here && self.sensitivity(cx, file).await == Sensitivity::LocalOnly {
                return Err(CommandError::failed(
                    errors::REMOTE_NOT_ALLOWED,
                    "this paper is kept offline: its pictures stay on this computer",
                ));
            }
            Ok(model)
        })
    }

    fn ask<'a>(
        &'a self,
        cx: &'a Cx,
        file: &'a Hash,
        system: &'a str,
        question: Vec<Shown>,
    ) -> BoxFuture<'a, Result<String, CommandError>> {
        Box::pin(async move {
            // Asked each time: the person may keep the paper offline while the work goes on.
            let sensitivity = self.sensitivity(cx, file).await;
            let question = question
                .into_iter()
                .map(|q| match q {
                    Shown::Text(t) => Seen::Words(t),
                    Shown::Png(p) => Seen::Png(p),
                })
                .collect();
            self.inference.see(cx, system, question, sensitivity).await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ep_bus::{Envelope, Permission, Spec, Stability};
    use serde_json::{Value, json};

    fn kind(e: &CommandError) -> &str {
        match e {
            CommandError::Failed { kind, .. } => kind,
            _ => "",
        }
    }

    /// The service the person chose sees a paper only when the library says it may leave.
    #[tokio::test]
    async fn a_paper_kept_offline_never_reaches_a_service() {
        for (answer, refused) in [(None, true), (Some(true), true), (Some(false), false)] {
            let bus = Arc::new(Bus::default());
            let inference = Inference::with_backend(Arc::new(ep_inference::Replay::new()));
            inference.register(&bus).unwrap();
            if let Some(local_only) = answer {
                let spec = Spec {
                    name: "knowledge.sensitivity",
                    summary: "a stand-in",
                    stability: Stability::Experimental,
                    permission: Permission::read(),
                };
                bus.register(spec, move |_: Cx, _: Value| async move {
                    Ok(json!({ "local_only": local_only }))
                })
                .unwrap();
            }
            let call = async |name: &str, v: Value| bus.call(Envelope::new(name, v)).await.unwrap();
            let server =
                json!({ "kind": "openai", "name": "U", "address": "https://gpu.example.org" });
            let id = call("inference.add_server", server).await["id"].clone();
            let models = json!({ "id": id, "models": ["big"] });
            call("inference.set_server_models", models).await;
            let to = format!("{}/big", id.as_str().unwrap());
            let model = EquationModel::new(inference, &bus);
            let file = Hash::of(b"a paper");
            let none = model.who(&Cx::test(), &file).await.unwrap_err();
            assert_eq!(kind(&none), errors::NO_VISION_MODEL);
            let choice = json!({ "runs": "hybrid", "routes": { "equations": to } });
            call("inference.choose", choice).await;
            let who = model.who(&Cx::test(), &file).await;
            if refused {
                assert_eq!(kind(&who.unwrap_err()), errors::REMOTE_NOT_ALLOWED);
                let q = vec![Shown::Png(vec![1])];
                let e = model.ask(&Cx::test(), &file, "", q).await.unwrap_err();
                assert_eq!(kind(&e), errors::REMOTE_NOT_ALLOWED);
            } else {
                assert_eq!(who.unwrap(), "big");
            }
        }
    }
}
