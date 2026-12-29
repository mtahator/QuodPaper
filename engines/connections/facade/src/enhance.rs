//! Correcting equations by itself, so that the connections can use them (ADR-020): only with a
//! model that keeps the meaning of the made-up equations of its check, only after the person said yes to it once, at most three
//! equations of a paper, and only up to the limit of the paper. The map never waits for this.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use ep_bus::{CommandError, Cx, Recv};
use ep_connections_contract::work::{EnhanceState, Enhancing};
use ep_connections_contract::{PaperId, events};
use ep_document_contract::{Equation, EquationCheck, KnownEquation, KnownEquations, intel_errors};
use ep_inference_contract::{
    EquationsModel, Models, PaperUse, Sensitivity, errors as inference, events as models,
};
use ep_types::{BlobRef, Hash};
use serde_json::{Value, json};

use crate::ear::Ear;
use crate::prepare::apart;
use crate::{Connections, store_failed};

/// Equations of one paper that are corrected without being asked for.
const MOST: usize = 3;
/// Tokens for one equation, measured on whole papers (plan of 0.3.1, phase 0).
const TOKENS: u64 = 11_200;
/// How long the app is left alone after something changed.
const SETTLE: Duration = Duration::from_secs(3);
/// Failures in a row after which it stops until something changes.
const FAILURES: usize = 3;

/// The equations of one paper to look at, the most important first.
struct Open {
    paper: PaperId,
    file: BlobRef,
    equations: Vec<KnownEquation>,
}

/// Why no more equations are looked at now.
enum Stop {
    /// This paper only.
    Paper,
    /// All, until something changes; with what to say.
    All(Option<String>),
}

/// What of a paper is sent: not proven, not looked at before, the ones its text names most first.
/// What a model looked at already counts, also when a person asked for it.
fn main_ones(
    known: KnownEquations,
    tried: &BTreeSet<(Hash, String)>,
    file: &Hash,
) -> Vec<KnownEquation> {
    let all = known.equations;
    let looked = all.iter().filter(|e| e.looked_by.is_some()).count();
    let mut open: Vec<KnownEquation> = all
        .into_iter()
        .filter(|e| {
            e.read
                && !e.edited
                && !e.confirmed
                && !e.doubtful
                && e.check != EquationCheck::Sure
                && e.looked_by.is_none()
        })
        .collect();
    open.sort_by_key(|e| std::cmp::Reverse(e.mentions));
    open.truncate(MOST.saturating_sub(looked));
    open.retain(|e| !tried.contains(&(*file, e.object.clone())));
    open
}

fn kind_of(e: &CommandError) -> &str {
    match e {
        CommandError::Failed { kind, .. } => kind,
        _ => "",
    }
}

impl Connections {
    /// `connections.enhancing`.
    pub(crate) fn enhancing(&self) -> Enhancing {
        self.enhancing.lock().clone()
    }

    fn say(&self, cx: &Cx, now: &Enhancing) {
        let changed = *self.enhancing.lock() != *now;
        if changed {
            *self.enhancing.lock() = now.clone();
            self.publish(cx, events::ENHANCING, json!(now));
        }
    }

    /// The model chosen for equations, and the limit of a paper.
    async fn equation_model(&self, cx: &Cx) -> (Option<EquationsModel>, u64) {
        match self
            .call::<Models>(cx, "inference.models", json!(null))
            .await
        {
            Ok(m) => (m.equations, m.paper_limit),
            Err(_) => (None, 0),
        }
    }

    /// Whether a service may still use what one more equation takes for this paper.
    async fn has_room(&self, cx: &Cx, paper: PaperId) -> bool {
        let used: Result<Vec<PaperUse>, _> = self
            .call(cx, "inference.paper_use", json!({ "papers": [paper] }))
            .await;
        used.is_ok_and(|u| {
            u.first()
                .is_some_and(|u| u.limit == 0 || u.tokens + TOKENS <= u.limit)
        })
    }

    /// What is to be done in the open library, and how many papers wait at their limit.
    async fn open_equations(
        &self,
        cx: &Cx,
        here: bool,
        tried: &BTreeSet<(Hash, String)>,
    ) -> Result<(Vec<Open>, u32), CommandError> {
        // A profile says cheaply which papers have equations that are not proven.
        let wanting: BTreeSet<PaperId> = self
            .tables(cx)
            .await?
            .profiles()
            .map_err(store_failed)?
            .into_iter()
            .filter(|p| p.left_out > 0)
            .map(|p| p.paper)
            .collect();
        let (mut out, mut at_limit) = (Vec::new(), 0);
        for p in self.library_papers(cx).await? {
            if !wanting.contains(&p.id) {
                continue;
            }
            let Ok(known) = self.known_equations(cx, &p.file).await else {
                continue;
            };
            let equations = main_ones(known, tried, &p.file.hash);
            if equations.is_empty() {
                continue;
            }
            if !here {
                let own = apart(cx);
                let reach = self.model.of_papers(&own, &[p.id], &[], None).await;
                if reach.sensitivity == Sensitivity::LocalOnly {
                    continue;
                }
                if !self.has_room(cx, p.id).await {
                    at_limit += 1;
                    continue;
                }
            }
            out.push(Open {
                paper: p.id,
                file: p.file,
                equations,
            });
        }
        Ok((out, at_limit))
    }

    /// Correct what is open, now and whenever there may be more, until the bus is gone.
    pub(crate) async fn enhance_ahead(self: Arc<Self>, cx: Cx) {
        let Ok(bus) = self.model.link().bus() else {
            return;
        };
        let hear = |kind: &str| Ear::on(bus.events(), kind);
        let mut opened = hear(ep_workspace_contract::events::OPENED);
        let mut linked = hear(events::CHANGED);
        let mut chosen = hear(models::MODELS_CHANGED);
        drop(bus);
        // Equations a fault left open: tried again when a library is opened or a model chosen.
        let mut tried = BTreeSet::new();
        loop {
            tokio::time::sleep(SETTLE).await;
            self.enhance(&cx, &mut tried).await;
            let (there, anew) = tokio::select! {
                // Only what was heard opens them again: each one costs tokens.
                e = opened.recv() => { let anew = matches!(e, Recv::Event(_)); (e, anew) }
                e = chosen.recv() => { let anew = matches!(e, Recv::Event(_)); (e, anew) }
                e = linked.recv() => (e, false),
            };
            if matches!(there, Recv::Closed) {
                return;
            }
            if anew {
                tried.clear();
            }
        }
    }

    /// One round: tell what there is to ask, or do it.
    async fn enhance(&self, cx: &Cx, tried: &mut BTreeSet<(Hash, String)>) {
        let (model, limit) = self.equation_model(cx).await;
        let Some(m) = model.filter(|m| m.fit.is_none() || m.keeps_meaning) else {
            self.say(cx, &Enhancing::default());
            return;
        };
        let mut now = Enhancing {
            state: EnhanceState::Off,
            model: m.model.clone(),
            service: m.server.clone(),
            here: m.here,
            to_be_tried: m.fit.is_none(),
            limit,
            ..Enhancing::default()
        };
        if m.enhance == Some(false) {
            self.say(cx, &now);
            return;
        }
        let Ok((open, at_limit)) = self.open_equations(cx, m.here, tried).await else {
            self.say(cx, &Enhancing::default());
            return;
        };
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        now.equations = count(open.iter().map(|o| o.equations.len()).sum());
        now.papers = count(open.len());
        now.tokens = u64::from(now.equations) * TOKENS;
        now.at_limit = at_limit;
        if open.is_empty() {
            // What the last round did stays to be read.
            let last = self.enhancing();
            if last.state == EnhanceState::Rests && last.model == now.model {
                (now.done, now.proven, now.stopped) = (last.done, last.proven, last.stopped);
            }
            now.state = EnhanceState::Rests;
            self.say(cx, &now);
            return;
        }
        if m.enhance.is_none() {
            now.state = EnhanceState::Ask;
            self.say(cx, &now);
            return;
        }
        now.state = EnhanceState::Working;
        self.say(cx, &now);
        if m.fit.is_none() {
            let trial: Result<Value, _> = self
                .call(cx, "document.try_equation_model", json!(null))
                .await;
            if let Err(e) = trial {
                now.state = EnhanceState::Rests;
                now.stopped = Some(e.to_string());
                self.say(cx, &now);
                return;
            }
            let (after, _) = self.equation_model(cx).await;
            if !after.is_some_and(|a| a.keeps_meaning) {
                self.say(cx, &Enhancing::default());
                return;
            }
            now.to_be_tried = false;
        }
        now.stopped = self.work_through(cx, &m, open, tried, &mut now).await;
        // Taken back meanwhile: the next round says so.
        now.state = EnhanceState::Rests;
        self.say(cx, &now);
    }

    /// Look at these equations one after the other; why it stopped before the end.
    async fn work_through(
        &self,
        cx: &Cx,
        m: &EquationsModel,
        open: Vec<Open>,
        tried: &mut BTreeSet<(Hash, String)>,
        now: &mut Enhancing,
    ) -> Option<String> {
        let mut failed = 0;
        for o in open {
            for e in o.equations {
                match self.look_at(cx, m, o.paper, &o.file, &e).await {
                    Ok(sure) => {
                        failed = 0;
                        now.done += 1;
                        now.proven += u32::from(sure);
                        self.say(cx, now);
                    }
                    Err(Stop::Paper) => {
                        now.at_limit += 1;
                        break;
                    }
                    Err(Stop::All(why)) => {
                        tried.insert((o.file.hash, e.object));
                        failed += 1;
                        if why.is_none() || failed == FAILURES {
                            return why;
                        }
                    }
                }
            }
        }
        None
    }

    /// Have the model look at one equation; whether it is proven now.
    async fn look_at(
        &self,
        cx: &Cx,
        m: &EquationsModel,
        paper: PaperId,
        file: &BlobRef,
        e: &KnownEquation,
    ) -> Result<bool, Stop> {
        let (now, _) = self.equation_model(cx).await;
        let goes_on = now.is_some_and(|n| {
            n.model == m.model && n.server == m.server && n.enhance == Some(true) && n.keeps_meaning
        });
        if !goes_on {
            return Err(Stop::All(None));
        }
        if !m.here && !self.has_room(cx, paper).await {
            return Err(Stop::Paper);
        }
        let input = json!({ "file": file, "object": { "page": e.page, "id": e.object },
            "consent": true, "by_itself": true });
        let done: Result<Equation, _> = self.call(cx, "document.correct_equation", input).await;
        match done {
            Ok(e) => Ok(e.check == EquationCheck::Sure),
            Err(e) => Err(match kind_of(&e) {
                inference::PAPER_LIMIT | inference::REMOTE_NOT_ALLOWED => Stop::Paper,
                // Taken back, or no window draws: nothing can be done now.
                inference::CONSENT_NEEDED | intel_errors::NOT_DRAWN => Stop::All(None),
                _ => Stop::All(Some(e.to_string())),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn equation(
        object: &str,
        mentions: u32,
        check: EquationCheck,
        by: Option<&str>,
    ) -> KnownEquation {
        KnownEquation {
            object: object.into(),
            page: 1,
            read: true,
            latex: Some("x".into()),
            check,
            looked_by: by.map(Into::into),
            mentions,
            to_pick: false,
            likely: false,
            half_looked: false,
            doubtful: false,
            edited: false,
            confirmed: false,
            undrawn: false,
        }
    }

    #[test]
    fn at_most_three_of_a_paper_and_the_ones_named_most_first() {
        use EquationCheck::{Compare, Sure};
        let file = Hash::of(b"a");
        let all = || KnownEquations {
            equations: vec![
                equation("a", 0, Compare, None),
                equation("b", 5, Compare, None),
                equation("proven", 9, Sure, None),
                equation("c", 0, Compare, None),
                equation("d", 1, Compare, None),
                KnownEquation {
                    read: false,
                    ..equation("unread", 9, Compare, None)
                },
                KnownEquation {
                    edited: true,
                    confirmed: false,
                    ..equation("by hand", 9, Compare, None)
                },
            ],
        };
        let names = |k, tried: &BTreeSet<(Hash, String)>| -> Vec<String> {
            main_ones(k, tried, &file)
                .into_iter()
                .map(|e| e.object)
                .collect()
        };
        let none = BTreeSet::new();
        assert_eq!(names(all(), &none), ["b", "d", "a"]);
        // One that failed is not tried again, and no other takes its place.
        let tried = BTreeSet::from([(file, "b".to_owned())]);
        assert_eq!(names(all(), &tried), ["d", "a"]);
        // What was looked at counts.
        let mut k = all();
        k.equations.push(equation("e", 0, Compare, Some("m")));
        k.equations.push(equation("f", 0, Sure, Some("m")));
        assert_eq!(names(k, &none), ["b"]);
    }
}
