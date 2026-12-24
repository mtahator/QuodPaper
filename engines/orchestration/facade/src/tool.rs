//! What a tool is: a name, a summary and a call. The engine brings its own (`tools.rs`); a host
//! or the Lab adds more with `Orchestration::add_tool`.

use std::future::Future;
use std::pin::Pin;

use ep_bus::{CommandError, Cx, Link};
use ep_orchestration_contract::{Fact, Looking, ToolInfo, events};
use ep_types::{BlobRef, PaperId};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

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
    pub(crate) link: &'a Link,
    /// The question it is for, when somebody watches.
    pub(crate) stream: Option<&'a str>,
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
    /// Say what is being done, for the person who asked (`orchestration.looking`).
    pub fn say(&self, detail: impl Into<String>) {
        if let Some(id) = self.stream {
            let l = Looking {
                id: id.to_string(),
                detail: detail.into(),
            };
            self.link.publish(self.cx, events::LOOKING, json!(l));
        }
    }

    /// Call an engine's command, for the same actor and in the time left.
    ///
    /// # Errors
    /// The command's own, `Cancelled`, or `DeadlineExceeded` when no time is left.
    pub async fn call<T: DeserializeOwned>(
        &self,
        command: &str,
        input: Value,
    ) -> Result<T, CommandError> {
        self.link
            .call_within(self.cx, command, input, Some(left(self.cx, self.until)?))
            .await
    }

    /// The paper of this id, when it may be looked in.
    #[must_use]
    pub fn paper(&self, id: PaperId) -> Option<&PaperItem> {
        self.papers.iter().find(|p| p.id == id)
    }
}

/// The time left until `until` (ms).
pub(crate) fn left(cx: &Cx, until: i64) -> Result<u64, CommandError> {
    match u64::try_from(until - cx.clock.now_ms()) {
        Ok(ms) if ms > 0 => Ok(ms),
        _ => Err(CommandError::DeadlineExceeded { deadline_ms: 0 }),
    }
}
