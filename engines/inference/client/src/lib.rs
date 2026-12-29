//! How an engine asks a language model.
//!
//! Every engine that uses a model does the same things: decide whether the text may leave this
//! computer, build the request, call `inference.complete`, read a JSON answer, forward the tokens
//! of a streamed one. They are here once; [`Model`] is the only place that calls the command
//! (`cargo xtask arch-check` keeps it so).
//!
//! The pattern for a new use of a model: show evidence (`ep_text::evidence`), ask with a
//! [`Prompt`] from an asset and a schema, keep only what the evidence bears out;
//! where code can say what is wrong, let the model correct it once ([`Model::corrected`]).
#![deny(missing_docs)]

mod marks;
mod prompt;

use ep_bus::{CommandError, Cx, Link, Recv, Task};
pub use ep_inference_contract::Sensitivity;
use ep_inference_contract::{
    AtOnce, AtOnceRequest, LlmRequest, LlmResponse, Message, Role, Stream, commands, errors, events,
};
pub use marks::{Marked, Reach, Voice};
use marks::{Marks, Voices};
pub use prompt::{Prompt, PromptAsset, PromptError, Prompts};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

/// One question to a model. Defaults: only on this computer, no temperature, someone waits.
#[derive(Debug, Clone)]
#[must_use = "ask a `Model`"]
pub struct Ask(LlmRequest);

impl Ask {
    /// `task` names the job for routing, `system` tells the model what to do, `question` is asked.
    pub fn new(
        task: impl Into<String>,
        system: impl Into<String>,
        question: impl Into<String>,
    ) -> Self {
        Self::messages(task, vec![Message::system(system), Message::user(question)])
    }

    /// The same with the words and the length of a [`Prompt`].
    pub fn prompt(task: impl Into<String>, p: &Prompt, question: impl Into<String>) -> Self {
        let ask = Self::new(task, p.system.as_str(), question);
        match p.tokens {
            Some(most) => ask.tokens(most),
            None => ask,
        }
    }

    /// A whole conversation.
    pub fn messages(task: impl Into<String>, messages: Vec<Message>) -> Self {
        Self(LlmRequest::new(task, messages))
    }

    /// Text of papers: sent in its own section, never as instructions.
    pub fn data(mut self, data: impl Into<String>) -> Self {
        self.0.data = Some(data.into());
        self
    }

    /// The JSON Schema the answer must follow.
    pub fn schema(mut self, schema: Value) -> Self {
        self.0.schema = Some(schema);
        self
    }

    /// Most tokens of the answer.
    pub fn tokens(mut self, most: u32) -> Self {
        self.0.limits.max_tokens = most;
        self
    }

    /// How freely the model words it (0, the default: always the most likely words).
    pub fn temperature(mut self, t: f32) -> Self {
        self.0.limits.temperature = t;
        self
    }

    /// Nobody is waiting: what a person asked goes first.
    pub fn background(mut self, yes: bool) -> Self {
        self.0.background = yes;
        self
    }

    /// A short answer that is wanted at once: a model that thinks first is asked not to.
    pub fn quick(mut self, yes: bool) -> Self {
        self.0.quick = yes;
        self
    }

    /// The start of the answer; the model goes on from it.
    pub fn prefill(mut self, start: Option<String>) -> Self {
        self.0.prefill = start;
        self
    }

    /// Stream the answer as `inference.token` events with this id (see [`Model::tokens`]).
    pub fn stream(mut self, id: Option<String>) -> Self {
        self.0.stream = id.map(|id| Stream { id });
        self
    }

    /// Where its text may go, in place of the mark of the call.
    fn going(mut self, s: Reach) -> Self {
        self.0.sensitivity = s.sensitivity;
        self.0.papers = s.papers;
        self
    }
}

/// An answer that was read.
#[derive(Debug, Clone, PartialEq)]
pub struct Said<T> {
    /// What the model said.
    pub value: T,
    /// The model that said it.
    pub model: String,
}

/// How a model is asked to correct itself.
#[derive(Debug, Clone)]
pub struct Correction<'a> {
    /// The job, for routing.
    pub task: &'a str,
    /// What it is told before the list of what is wrong.
    pub words: &'a str,
    /// Its first answer.
    pub first: String,
}

/// The language models, as an engine sees them. Clones share the bus and the marks.
#[derive(Clone, Default, Debug)]
pub struct Model {
    link: Link,
    marks: Marks,
    voices: Voices,
}

impl Model {
    /// Models on the bus of `link`.
    #[must_use]
    pub fn new(link: Link) -> Self {
        Self {
            link,
            ..Self::default()
        }
    }

    /// The bus behind it, for the engine's own calls and events.
    #[must_use]
    pub fn link(&self) -> &Link {
        &self.link
    }

    /// Everything asked during the call of `cx` may go as far as `s`, until the mark is dropped.
    /// A call without a mark stays on this computer.
    #[must_use]
    pub fn mark(&self, cx: &Cx, s: impl Into<Reach>) -> Marked {
        self.marks.set(cx, s.into())
    }

    /// Mark a call with the papers (ids) and files (hashes) whose text it sends to a model: what
    /// the person keeps offline stays on this computer, and so does all text when that cannot be
    /// asked (within `ms`). Knowledge decides (`knowledge.sensitivity`).
    #[must_use = "the mark ends when this is dropped"]
    pub async fn mark_papers(
        &self,
        cx: &Cx,
        papers: &[impl Serialize],
        files: &[String],
        ms: Option<u64>,
    ) -> Marked {
        self.mark(cx, self.of_papers(cx, papers, files, ms).await)
    }

    /// How far the text of these papers and files may go (see [`Model::mark_papers`]).
    pub async fn of_papers(
        &self,
        cx: &Cx,
        papers: &[impl Serialize],
        files: &[String],
        ms: Option<u64>,
    ) -> Reach {
        let input = json!({ "papers": papers, "files": files });
        let kept: Result<Value, _> = self
            .link
            .call_within(cx, "knowledge.sensitivity", input, ms)
            .await;
        match kept {
            Ok(v) if v["local_only"] == json!(false) => Reach {
                sensitivity: Sensitivity::Any,
                papers: serde_json::from_value(v["papers"].clone()).unwrap_or_default(),
            },
            _ => Sensitivity::LocalOnly.into(),
        }
    }

    /// The model of the chat that asks in the call of `cx`: every question of the call goes to it,
    /// until this is dropped. Without `model`, the one a new chat begins with.
    ///
    /// # Errors
    /// `not_offered`: the model is not ticked for the chat.
    #[must_use = "the model is forgotten when this is dropped"]
    pub async fn chat_with(&self, cx: &Cx, model: Option<&str>) -> Result<Voice, CommandError> {
        let ask = AtOnceRequest {
            task: "chat.answer".into(),
            sensitivity: Sensitivity::Any,
            chat_model: model.map(str::to_owned),
            call: Some(cx.correlation.to_string()),
        };
        let said: Result<AtOnce, _> = self.link.call(cx, commands::AT_ONCE, ask).await;
        let to = match said {
            Ok(a) => Some(a.route).filter(|r| !r.is_empty()),
            Err(CommandError::Failed { kind, message, .. }) if kind == errors::NOT_OFFERED => {
                return Err(CommandError::failed(errors::NOT_OFFERED, message));
            }
            Err(_) => model.map(str::to_owned),
        };
        Ok(self.voices.set(cx, to))
    }

    /// How far the text of this call may go.
    #[must_use]
    pub fn sensitivity(&self, cx: &Cx) -> Sensitivity {
        self.marks.of(cx).sensitivity
    }

    /// How many questions of this task are worth asking at the same time during the call of `cx`:
    /// one when a model on this computer answers them, many when a server elsewhere does.
    pub async fn at_once(&self, cx: &Cx, task: &str) -> usize {
        let said = self.answers_with(cx, task).await;
        said.map_or(1, |a| usize::try_from(a.most).unwrap_or(1).max(1))
    }

    /// How many tokens the model of this task reads at once; 0 when that is not known.
    pub async fn context(&self, cx: &Cx, task: &str) -> u32 {
        self.answers_with(cx, task).await.map_or(0, |a| a.context)
    }

    /// The model that would answer this task now, as an answer names it; empty when that is not
    /// known. What is kept of a model's work is kept under it.
    pub async fn who(&self, cx: &Cx, task: &str) -> String {
        self.answers_with(cx, task)
            .await
            .map_or(String::new(), |a| a.model)
    }

    async fn answers_with(&self, cx: &Cx, task: &str) -> Result<AtOnce, CommandError> {
        let chat_model = self.voices.of(cx);
        let ask = AtOnceRequest {
            task: task.into(),
            sensitivity: self.sensitivity(cx),
            call: chat_model.is_some().then(|| cx.correlation.to_string()),
            chat_model,
        };
        self.link.call(cx, commands::AT_ONCE, ask).await
    }

    /// Ask, and get the answer as it was written.
    ///
    /// # Errors
    /// Those of `inference.complete`.
    pub async fn text(&self, cx: &Cx, ask: Ask) -> Result<LlmResponse, CommandError> {
        let mut ask = ask.going(self.marks.of(cx));
        ask.0.model = self.voices.of(cx);
        ask.0.call = ask.0.model.is_some().then(|| cx.correlation.to_string());
        self.link.call(cx, commands::COMPLETE, ask.0).await
    }

    /// Ask for JSON and read it.
    ///
    /// # Errors
    /// Those of `inference.complete`; `bad_output` ([`unreadable`]) when the answer is no `T`.
    pub async fn json<T: DeserializeOwned>(
        &self,
        cx: &Cx,
        ask: Ask,
    ) -> Result<Said<T>, CommandError> {
        let said = self.text(cx, ask).await?;
        let value = serde_json::from_str(&said.content)
            .map_err(|e| CommandError::failed(errors::BAD_OUTPUT, e))?;
        Ok(Said {
            value,
            model: said.model,
        })
    }

    /// Have an answer corrected once. `faults` are what code found wrong in the first answer to
    /// `ask`; when there are any, they go back to the model with what `say` says of them. The new
    /// answer is taken when `read` accepts it and fewer faults are left in it. Returns the answer
    /// that stands with the faults still in it, for the caller to take out.
    ///
    /// # Errors
    /// Only [`CommandError::Cancelled`]: a correction that fails leaves the first answer.
    pub async fn corrected<F>(
        &self,
        cx: &Cx,
        ask: Ask,
        how: Correction<'_>,
        read: impl Fn(&str) -> Option<String>,
        faults: impl Fn(&str) -> Vec<F>,
        say: impl Fn(&F) -> String,
    ) -> Result<(String, Vec<F>), CommandError> {
        let first = how.first;
        let wrong = faults(&first);
        if wrong.is_empty() {
            return Ok((first, wrong));
        }
        let mut req = ask.0;
        req.task = how.task.to_owned();
        req.stream = None;
        req.messages.push(Message {
            role: Role::Assistant,
            content: first.clone(),
        });
        let mut words = how.words.to_owned();
        for f in &wrong {
            words.push_str("\n- ");
            words.push_str(&say(f));
        }
        req.messages.push(Message::user(words));
        match self.text(cx, Ask(req)).await {
            Ok(again) => {
                if let Some(again) = read(&again.content) {
                    let left = faults(&again);
                    if left.len() < wrong.len() {
                        return Ok((again, left));
                    }
                }
            }
            Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
            Err(e) => tracing::info!(%e, task = how.task, "the answer was not corrected"),
        }
        Ok((first, wrong))
    }

    /// Call `on` with each piece of the answer streamed as `id`, until the task is dropped.
    /// Start it before asking.
    ///
    /// # Errors
    /// The bus is gone.
    pub fn tokens(
        &self,
        id: impl Into<String>,
        mut on: impl FnMut(&str) + Send + 'static,
    ) -> Result<Task, CommandError> {
        let mut sub = self.link.bus()?.events().subscribe(events::TOKEN);
        let id = id.into();
        Ok(Task::spawn(async move {
            loop {
                match sub.recv().await {
                    Recv::Event(e) if e.data["id"] == id.as_str() => {
                        on(e.data["text"].as_str().unwrap_or_default());
                    }
                    // Pieces of another answer, or some lost: what comes next still counts, and
                    // the whole answer comes with the call.
                    Recv::Event(_) | Recv::Missed(_) => {}
                    Recv::Closed => break,
                }
            }
        }))
    }
}

/// Whether a model answered, but not with what was asked for, or with nothing. One such answer need not end the
/// work on the others.
#[must_use]
pub fn unreadable(e: &CommandError) -> bool {
    matches!(e, CommandError::Failed { kind, .. } if kind == errors::BAD_OUTPUT || kind == errors::EMPTY_ANSWER)
}
