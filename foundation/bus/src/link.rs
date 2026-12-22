//! How an engine reaches the bus it is registered on: calls to other engines' commands, events,
//! and tasks that end with their owner.

use std::future::Future;
use std::sync::{Arc, Weak};

use parking_lot::RwLock;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::bus::Bus;
use crate::command::{CommandError, Envelope};
use crate::cx::Cx;

/// An engine's way back to the bus (weak: the bus owns the engine). Clones share it, so a
/// background task can keep one.
#[derive(Clone, Default)]
pub struct Link(Arc<RwLock<Weak<Bus>>>);

impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Link").field(&self.bus().is_ok()).finish()
    }
}

impl Link {
    /// Use this bus from now on (called when the engine registers its commands).
    pub fn set(&self, bus: &Arc<Bus>) {
        *self.0.write() = Arc::downgrade(bus);
    }

    /// The bus.
    ///
    /// # Errors
    /// It is gone, or was never set.
    pub fn bus(&self) -> Result<Arc<Bus>, CommandError> {
        self.0
            .read()
            .upgrade()
            .ok_or_else(|| CommandError::failed("io", "the bus is gone"))
    }

    /// Call another engine's command for the one who asked for `cx`; cancelling `cx` cancels it
    /// too.
    ///
    /// # Errors
    /// Those of the command; `bad_output` when its answer is not a `T`.
    pub async fn call<T: DeserializeOwned>(
        &self,
        cx: &Cx,
        command: &str,
        input: impl Serialize,
    ) -> Result<T, CommandError> {
        self.call_within(cx, command, input, None).await
    }

    /// The same, given up after `ms`.
    ///
    /// # Errors
    /// Those of [`Link::call`], and [`CommandError::DeadlineExceeded`].
    pub async fn call_within<T: DeserializeOwned>(
        &self,
        cx: &Cx,
        command: &str,
        input: impl Serialize,
        ms: Option<u64>,
    ) -> Result<T, CommandError> {
        let bus = self.bus()?;
        let input = serde_json::to_value(input).map_err(|e| CommandError::InvalidInput {
            message: format!("{command}: {e}"),
        })?;
        let mut env = Envelope::new(command, input);
        env.actor = cx.actor.clone();
        env.deadline_ms = ms;
        let nested = Nested {
            bus: &bus,
            id: env.id,
        };
        let v = tokio::select! {
            r = bus.call(env) => r?,
            () = cx.cancel.cancelled() => return Err(CommandError::Cancelled),
        };
        drop(nested);
        serde_json::from_value(v)
            .map_err(|e| CommandError::failed("bad_output", format!("{command}: {e}")))
    }

    /// Publish an event at the time of `cx` (nothing when the bus is gone).
    pub fn publish(&self, cx: &Cx, kind: &str, data: Value) {
        if let Ok(bus) = self.bus() {
            bus.events().publish(kind, data, cx.clock.now_ms());
        }
    }
}

/// A call inside another. Dropped before its end (the outer call was cancelled, ran out of time
/// or was given up), it cancels the inner one, which may have work of its own running.
struct Nested<'a> {
    bus: &'a Bus,
    id: uuid::Uuid,
}

impl Drop for Nested<'_> {
    fn drop(&mut self) {
        self.bus.cancel(self.id);
    }
}

/// A task that ends with its owner.
#[derive(Debug)]
#[must_use = "the task ends when this is dropped"]
pub struct Task(tokio::task::JoinHandle<()>);

impl Task {
    /// Start it.
    pub fn spawn(run: impl Future<Output = ()> + Send + 'static) -> Self {
        Self(tokio::spawn(run))
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ep_types::Actor;
    use serde_json::json;

    use super::*;
    use crate::{Permission, Spec, Stability};

    fn spec(name: &'static str) -> Spec {
        Spec {
            name,
            summary: "test",
            stability: Stability::Experimental,
            permission: Permission::read(),
        }
    }

    fn linked() -> (Arc<Bus>, Link) {
        let bus = Arc::new(Bus::default());
        let link = Link::default();
        assert!(link.bus().is_err());
        link.set(&bus);
        (bus, link)
    }

    #[tokio::test]
    async fn a_nested_call_keeps_who_asked() {
        let (bus, link) = linked();
        bus.register(spec("test.who"), |cx: Cx, (): ()| async move {
            Ok::<_, CommandError>(cx.actor)
        })
        .unwrap();
        let mut cx = Cx::test();
        cx.actor = Actor::Agent { name: "a".into() };
        let who: Actor = link.call(&cx, "test.who", ()).await.unwrap();
        assert_eq!(who, cx.actor);
        let wrong: Result<u32, _> = link.call(&cx, "test.who", ()).await;
        assert!(matches!(wrong, Err(CommandError::Failed { kind, .. }) if kind == "bad_output"));
    }

    #[tokio::test(start_paused = true)]
    async fn a_nested_call_ends_with_the_outer_one() {
        let (bus, link) = linked();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        bus.register(spec("test.wait"), move |cx: Cx, (): ()| {
            let tx = tx.clone();
            async move {
                // Work the call leaves running watches the token of the call.
                let token = cx.cancel.clone();
                tokio::spawn(async move {
                    token.cancelled().await;
                    let _ = tx.send(());
                });
                std::future::pending::<Result<(), CommandError>>().await
            }
        })
        .unwrap();
        // Cancelled.
        let cx = Cx::test();
        let token = cx.cancel.clone();
        let (r, ()) = tokio::join!(link.call::<()>(&cx, "test.wait", ()), async {
            tokio::time::sleep(Duration::from_millis(5)).await;
            token.cancel();
        });
        assert_eq!(r, Err(CommandError::Cancelled));
        assert_eq!(rx.recv().await, Some(()));
        // Out of time.
        let r = link
            .call_within::<()>(&Cx::test(), "test.wait", (), Some(5))
            .await;
        assert_eq!(r, Err(CommandError::DeadlineExceeded { deadline_ms: 5 }));
        assert_eq!(rx.recv().await, Some(()));
        // Dropped half way.
        let cx = Cx::test();
        let given_up = tokio::time::timeout(
            Duration::from_millis(5),
            link.call::<()>(&cx, "test.wait", ()),
        );
        assert!(given_up.await.is_err());
        assert_eq!(rx.recv().await, Some(()));
    }

    #[tokio::test]
    async fn events_carry_the_time_of_the_call() {
        let (bus, link) = linked();
        let mut sub = bus.events().subscribe("test.");
        link.publish(&Cx::test(), "test.said", json!({ "n": 1 }));
        let crate::Recv::Event(e) = sub.recv().await else {
            panic!("no event")
        };
        assert_eq!(
            (e.kind.as_str(), e.data["n"].as_u64()),
            ("test.said", Some(1))
        );
    }
}
