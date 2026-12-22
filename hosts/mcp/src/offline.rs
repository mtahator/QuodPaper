//! What the person keeps offline is not given to an agent: the server cannot know where an agent
//! sends what it reads. With the whole app air-gapped nothing of the library is given; a paper
//! kept offline (itself or by a folder) is left out of lists and refused by name.

use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope};
use ep_types::{Hash, PaperId};
use serde_json::{Value, json};

/// Entries of these commands quote papers without always naming them: with anything kept offline,
/// one that names no paper is left out.
const QUOTING: &[&str] = &["workspace.get_chats", "workspace.provenance"];

/// Commands that look through the whole library when they are given no papers.
const SEARCHING: &[&str] = &["orchestration.use_tool", "orchestration.gather"];

fn refused() -> CommandError {
    CommandError::failed("offline", "the user keeps this offline, on this computer")
}

/// The ids of papers and hashes of files anywhere in a value.
#[derive(Default)]
struct Named {
    papers: Vec<PaperId>,
    files: Vec<Hash>,
}

impl Named {
    fn text(&mut self, s: &str) {
        // An id is never as long as a hash, so a string is one or the other.
        self.papers.extend(s.parse::<PaperId>().ok());
        self.files.extend(s.parse::<Hash>().ok());
    }

    fn walk(&mut self, v: &Value) {
        match v {
            Value::String(s) => self.text(s),
            Value::Array(a) => a.iter().for_each(|v| self.walk(v)),
            Value::Object(o) => o.iter().for_each(|(k, v)| {
                self.text(k);
                self.walk(v);
            }),
            _ => {}
        }
    }

    fn of(v: &Value) -> Self {
        let mut n = Self::default();
        n.walk(v);
        n
    }

    fn is_empty(&self) -> bool {
        self.papers.is_empty() && self.files.is_empty()
    }
}

/// Ask the Knowledge engine whether this must stay here; no answer means it must.
async fn stays(bus: &Bus, papers: Option<Vec<PaperId>>, files: Vec<Hash>) -> bool {
    let files: Vec<String> = files.iter().map(Hash::to_hex).collect();
    // own copy: it asks no model, and may ask of the whole library (no `papers`).
    bus.call(Envelope::new(
        "knowledge.sensitivity",
        json!({ "papers": papers, "files": files }),
    ))
    .await
    .ok()
    .and_then(|v| v.get("local_only").and_then(Value::as_bool))
    .unwrap_or(true)
}

/// Whether `v` names a paper or file that is kept offline.
async fn touches(bus: &Bus, v: &Value) -> bool {
    let n = Named::of(v);
    !n.is_empty() && stays(bus, Some(n.papers), n.files).await
}

/// What is kept offline, for one call.
pub struct Gap {
    bus: Arc<Bus>,
    command: String,
    /// Something in the library is kept offline.
    some: bool,
}

impl Gap {
    /// Look before the call runs.
    ///
    /// # Errors
    /// The app is air-gapped, or the call names something kept offline.
    pub async fn before(
        bus: &Arc<Bus>,
        command: &str,
        input: &Value,
    ) -> Result<Self, CommandError> {
        // No paper and no file: only the switch of the whole app answers yes.
        if stays(bus, Some(vec![]), vec![]).await {
            return Err(refused());
        }
        let some = stays(bus, None, vec![]).await;
        if some && command != "workspace.air_gap" && touches(bus, input).await {
            return Err(refused());
        }
        Ok(Self {
            bus: bus.clone(),
            command: command.into(),
            some,
        })
    }

    /// Name the papers that may be searched, so that those kept offline are not read at all and do
    /// not take the place of others in the answer.
    ///
    /// # Errors
    /// Every paper is kept offline, or the library cannot be read.
    pub async fn narrow(&self, input: &mut Value) -> Result<(), CommandError> {
        if !self.some || !SEARCHING.contains(&self.command.as_str()) {
            return Ok(());
        }
        let Value::Object(asked) = input else {
            return Ok(());
        };
        if asked.get("papers").is_some_and(|p| !p.is_null()) {
            return Ok(());
        }
        let all = self
            .bus
            .call(Envelope::new(
                "workspace.list_papers",
                json!({ "limit": 100_000, "offset": 0, "sort": "opened" }),
            ))
            .await?;
        let mut open = vec![];
        for paper in Named::of(
            &all.as_array()
                .into_iter()
                .flatten()
                .map(|p| p["id"].clone())
                .collect(),
        )
        .papers
        {
            if !stays(&self.bus, Some(vec![paper]), vec![]).await {
                open.push(paper);
            }
        }
        if open.is_empty() {
            return Err(refused());
        }
        asked.insert("papers".into(), json!(open));
        Ok(())
    }

    /// Take what is kept offline out of an answer.
    ///
    /// # Errors
    /// The answer is about something kept offline.
    pub async fn after(&self, mut answer: Value) -> Result<Value, CommandError> {
        if !self.some || self.command == "workspace.air_gap" {
            return Ok(answer);
        }
        if let Value::Array(all) = &mut answer {
            let quoting = QUOTING.contains(&self.command.as_str());
            let mut kept = Vec::with_capacity(all.len());
            for entry in all.drain(..) {
                let n = Named::of(&entry);
                let out = if n.is_empty() {
                    quoting
                } else {
                    stays(&self.bus, Some(n.papers), n.files).await
                };
                if !out {
                    kept.push(entry);
                }
            }
            *all = kept;
        }
        if touches(&self.bus, &answer).await {
            return Err(refused());
        }
        Ok(answer)
    }
}
