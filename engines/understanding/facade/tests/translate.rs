//! `understanding.translate` (P1.M7.UI.2) through the bus, with recorded model replies: the
//! selection comes back in English, and numbers the translation lost are named.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope};
use ep_inference::{Inference, Replay};
use ep_understanding::Understanding;
use ep_understanding::contract::Translation;
use serde_json::json;

fn bus(replay: Replay) -> Arc<Bus> {
    let bus = Arc::new(Bus::default());
    Inference::with_backend(Arc::new(replay))
        .register(&bus)
        .unwrap();
    Understanding::new().register(&bus).unwrap();
    bus
}

async fn translate(bus: &Bus, text: &str) -> Result<Translation, CommandError> {
    bus.call(Envelope::new(
        "understanding.translate",
        json!({ "text": text }),
    ))
    .await
    .map(|v| serde_json::from_value(v).unwrap())
}

#[tokio::test]
async fn a_selection_comes_back_in_english_with_its_numbers() {
    let french = "Le rendement atteint 3,5 % en 2019 pour 120 turbines.";
    let good = bus(Replay::new().on(
        "translate.selection",
        r#"{"language":"French","english":false,"translation":"The yield reaches 3.5% in 2019 for 120 turbines."}"#,
    ));
    let t = translate(&good, french).await.unwrap();
    assert_eq!(
        (t.from.as_str(), t.english, t.text.as_str()),
        (
            "French",
            false,
            "The yield reaches 3.5% in 2019 for 120 turbines."
        )
    );
    assert!(t.lost_numbers.is_empty(), "{t:?}");

    // A translation that dropped a number says so.
    let lossy = bus(Replay::new().on(
        "translate.selection",
        r#"{"language":"French","english":false,"translation":"The yield reaches 3.5% for the turbines."}"#,
    ));
    let t = translate(&lossy, french).await.unwrap();
    assert_eq!(t.lost_numbers, vec!["2019".to_string(), "120".to_string()]);

    // English already: given back as it was.
    let same = bus(Replay::new().on(
        "translate.selection",
        r#"{"language":"English","english":true,"translation":"whatever"}"#,
    ));
    let t = translate(&same, "The  yield is high.").await.unwrap();
    assert_eq!((t.english, t.text.as_str()), (true, "The yield is high."));

    // Nothing selected.
    let e = translate(&same, "  ").await.unwrap_err();
    assert!(format!("{e:?}").contains("empty_selection"), "{e:?}");
}
