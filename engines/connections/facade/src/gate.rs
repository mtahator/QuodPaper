//! Questions to the scholarly sources side by side, a few at a time: how many a source takes in a
//! second is kept by the client of Knowledge; here it is held how many wait for an answer.

use std::sync::atomic::{AtomicUsize, Ordering};

use ep_bus::{CommandError, Cx};
use ep_connections_contract::PaperId;
use ep_knowledge_contract::errors::{SOURCE_FAILED, SOURCES_WAIT};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::sync::Semaphore;

use crate::{Connections, prepare::apart};

/// Questions out at the same time.
pub(crate) const SIDE_BY_SIDE: usize = 4;

/// Lets a few questions through at a time, and one at a time once a source asks to wait.
pub(crate) struct Gate {
    places: Semaphore,
    /// Places there are, those taken with them.
    left: AtomicUsize,
    wanted: AtomicUsize,
    /// The paper of a walk nobody asked for: it gives way to the person, and asks nothing more
    /// once a source asked to wait.
    ahead: Option<PaperId>,
    asked: AtomicUsize,
    failed: AtomicUsize,
}

impl Gate {
    pub(crate) fn new(ahead: Option<PaperId>) -> Self {
        Self {
            ahead,
            asked: AtomicUsize::new(0),
            failed: AtomicUsize::new(0),
            places: Semaphore::new(SIDE_BY_SIDE),
            left: AtomicUsize::new(SIDE_BY_SIDE),
            wanted: AtomicUsize::new(SIDE_BY_SIDE),
        }
    }

    fn told_to_wait(&self) -> bool {
        self.wanted.load(Ordering::SeqCst) == 1
    }

    /// The sources gave too little to keep what was made of it: one asked to wait, or more than
    /// half of the questions failed.
    pub(crate) fn gave_little(&self) -> bool {
        let of = |n: &AtomicUsize| n.load(Ordering::SeqCst);
        self.told_to_wait() || of(&self.failed) * 2 > of(&self.asked)
    }

    /// Ask one question of another engine when its turn comes.
    pub(crate) async fn ask<T: DeserializeOwned>(
        &self,
        me: &Connections,
        cx: &Cx,
        command: &str,
        input: Value,
    ) -> Result<T, CommandError> {
        let place = self
            .places
            .acquire()
            .await
            .map_err(|_| CommandError::Cancelled)?;
        if let Some(paper) = self.ahead {
            me.walks.give_way(paper).await;
            if self.told_to_wait() {
                return Err(CommandError::failed(SOURCES_WAIT, "a source asks to wait"));
            }
        }
        self.asked.fetch_add(1, Ordering::SeqCst);
        let said = me.call(&apart(cx), command, input).await;
        if let Err(CommandError::Failed { kind, .. }) = &said {
            if kind == SOURCES_WAIT {
                self.wanted.store(1, Ordering::SeqCst);
            }
            if kind == SOURCES_WAIT || kind == SOURCE_FAILED {
                self.failed.fetch_add(1, Ordering::SeqCst);
            }
        }
        // The place is not given back while there are more than wanted.
        let wanted = self.wanted.load(Ordering::SeqCst);
        let fewer = |left: usize| (left > wanted).then(|| left - 1);
        if self
            .left
            .try_update(Ordering::SeqCst, Ordering::SeqCst, fewer)
            .is_ok()
        {
            place.forget();
        }
        said
    }
}
