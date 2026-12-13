//! The Phase 1 stub of `realization.from_selection` (P1.M7.BRG.2): the command and its contract are
//! on the bus, and it says the Lab is needed.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::Arc;

use ep_bus::{Bus, Envelope};
use ep_realization::RealizationStub;
use serde_json::json;

#[tokio::test]
async fn from_selection_is_on_the_bus_and_waits_for_the_lab() {
    let bus = Arc::new(Bus::default());
    RealizationStub::new().register(&bus).unwrap();
    assert!(
        bus.commands()
            .iter()
            .any(|c| c.name == "realization.from_selection")
    );
    let paper = "00000000-0000-0000-0000-000000000001";
    let e = bus
        .call(Envelope::new(
            "realization.from_selection",
            json!({ "paper": paper, "text": "Samples were dried at 105 °C for 24 h.", "kind": "protocol" }),
        ))
        .await
        .unwrap_err();
    assert!(format!("{e:?}").contains("not_available"), "{e:?}");
    let empty = bus
        .call(Envelope::new(
            "realization.from_selection",
            json!({ "paper": paper, "text": " " }),
        ))
        .await
        .unwrap_err();
    assert!(
        format!("{empty:?}").contains("empty_selection"),
        "{empty:?}"
    );
    // The contract checks its input: a wrong kind is refused before the engine.
    let bad = bus
        .call(Envelope::new(
            "realization.from_selection",
            json!({ "paper": paper, "text": "x", "kind": "poem" }),
        ))
        .await
        .unwrap_err();
    assert!(!format!("{bad:?}").contains("not_available"), "{bad:?}");
}
