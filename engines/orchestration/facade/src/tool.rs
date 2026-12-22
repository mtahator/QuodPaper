//! What a tool is: a name, a summary and a call. The engine brings its own (`tools.rs`); a host
//! or the Lab adds more with `Orchestration::add_tool`.

use std::future::Future;
use std::pin::Pin;
use std::sync::Weak;

use ep_bus::{Bus, CommandError, Cx, Envelope};
use ep_orchestration_contract::{Fact, ToolInfo};
use ep_types::{BlobRef, PaperId};
use serde::de::DeserializeOwned;
use serde_json::Value;

/// What a tool found, later.
pub type Finding<'a> = Pin<Box<dyn Future<Output = Result<Vec<Fact>, CommandError>> + Send + 'a>>;

/// A tool over papers. It only reads.
pub trait Tool: Send + Sync {
    /// Its name and what it finds.
    fn info(&self) -> ToolInfo;
    /// Look. Nothing found is an empty list; an error means it could not look.
    fn find<'a>(&'a self, ask: Ask<'a>) -> Finding<'a>;
}

/// A paper a tool may look in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaperItem {
    /// Its id.
    pub id: PaperId,
    /// Its title (the file's name when it has none).
    pub title: String,
    /// Its file.
    pub file: BlobRef,
}

/// One use of a tool.
#[derive(Clone, Copy)]
pub struct Ask<'a> {
    /// The call it belongs to.
    pub cx: &'a Cx,
    pub(crate) bus: &'a Weak<Bus>,
    /// What to look for.
    pub query: &'a str,
    /// Where: the papers asked for, or the whole library.
    pub papers: &'a [PaperItem],
    /// At most this many facts.
    pub limit: usize,
    /// When to stop (ms, the call's clock).
    pub until: i64,
}

impl Ask<'_> {
    /// Call an engine's command, for the same actor and in the time left.
    ///
    /// # Errors
    /// The command's own, `Cancelled`, or `DeadlineExceeded` when no time is left.
    pub async fn call<T: DeserializeOwned>(
        &self,
        command: &str,
        input: Value,
    ) -> Result<T, CommandError> {
        call(self.bus, self.cx, command, input, Some(self.until)).await
    }

    /// The paper of this id, when it may be looked in.
    #[must_use]
    pub fn paper(&self, id: PaperId) -> Option<&PaperItem> {
        self.papers.iter().find(|p| p.id == id)
    }
}

pub(crate) fn failed(kind: &str, e: impl std::fmt::Display) -> CommandError {
    CommandError::failed(kind, e)
}

/// Call another engine's command; cancelling `cx` cancels it too.
pub(crate) async fn call<T: DeserializeOwned>(
    bus: &Weak<Bus>,
    cx: &Cx,
    command: &str,
    input: Value,
    until: Option<i64>,
) -> Result<T, CommandError> {
    let bus = bus
        .upgrade()
        .ok_or_else(|| failed("io", "the bus is gone"))?;
    let mut env = Envelope::new(command, input);
    env.actor = cx.actor.clone();
    if let Some(until) = until {
        let left = u64::try_from(until - cx.clock.now_ms()).unwrap_or(0);
        if left == 0 {
            return Err(CommandError::DeadlineExceeded { deadline_ms: 0 });
        }
        env.deadline_ms = Some(left);
    }
    let id = env.id;
    let v = tokio::select! {
        r = bus.call(env) => r?,
        () = cx.cancel.cancelled() => {
            bus.cancel(id);
            return Err(CommandError::Cancelled);
        }
    };
    serde_json::from_value(v).map_err(|e| failed("bad_output", format!("{command}: {e}")))
}
