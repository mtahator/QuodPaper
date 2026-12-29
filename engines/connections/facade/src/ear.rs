//! Listening beside long work. The hub keeps the last events of every kind for each listener, and
//! each command makes one too. Work that calls commands and listens only in between falls behind
//! by its own calls, is told so, asks how things stand, and so falls behind again, for ever.

use ep_bus::{EventHub, Recv, Subscription};
use tokio::sync::mpsc;

/// Hears the events of one kind all the time and keeps them until they are asked for.
pub(crate) struct Ear(mpsc::UnboundedReceiver<Recv>);

impl Ear {
    /// Listen from now on to events whose kind starts with this.
    pub(crate) fn on(hub: &EventHub, kind: &str) -> Self {
        let sub = hub.subscribe(kind);
        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(pass_on(sub, tx));
        Self(rx)
    }

    /// The next event; `Closed` when the bus is gone.
    pub(crate) async fn recv(&mut self) -> Recv {
        self.0.recv().await.unwrap_or(Recv::Closed)
    }
}

async fn pass_on(mut sub: Subscription, tx: mpsc::UnboundedSender<Recv>) {
    loop {
        let heard = tokio::select! {
            heard = sub.recv() => heard,
            () = tx.closed() => return,
        };
        let over = matches!(heard, Recv::Closed);
        if tx.send(heard).is_err() || over {
            return;
        }
    }
}
