//! `understanding.translate` (P1.M7.UI.2) through the bus, with recorded model replies: the
//! selection comes back in English, and numbers the translation lost are named. The language is told by
//! code, whatever the model says of it.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;

use ep_bus::{Bus, CommandError, Cx, Envelope, Permission, Spec, Stability};
use ep_inference::{Inference, Replay};
use ep_types::{BlobRef, Hash, MediaType};
use ep_understanding::Understanding;
use ep_understanding::contract::Translation;
use serde_json::{Value, json};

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

const FRENCH: &str = "Le rendement atteint 3,5 % en 2019 pour 120 turbines.";

fn says(language: &str, translation: &str) -> String {
    json!({ "language": language, "translation": translation }).to_string()
}

fn model(language: &str, translation: &str) -> Arc<Bus> {
    bus(Replay::new().on("translate.selection", &says(language, translation)))
}

#[tokio::test]
async fn a_selection_comes_back_in_english_with_its_numbers() {
    // The model's name of the language is not taken: code knows it.
    let good = model(
        "English",
        "The yield reaches 3.5% in 2019 for 120 turbines.",
    );
    let t = translate(&good, FRENCH).await.unwrap();
    assert_eq!((t.from.as_str(), t.english), ("French", false));
    assert_eq!(t.text, "The yield reaches 3.5% in 2019 for 120 turbines.");
    assert!(t.lost_numbers.is_empty(), "{t:?}");

    // A translation that dropped a number says so.
    let lossy = model("French", "The yield reaches 3.5% for the turbines.");
    let t = translate(&lossy, FRENCH).await.unwrap();
    assert_eq!(t.lost_numbers, vec!["2019".to_string(), "120".to_string()]);

    // Nothing selected.
    let e = translate(&lossy, "  ").await.unwrap_err();
    assert!(format!("{e:?}").contains("empty_selection"), "{e:?}");
}

#[tokio::test]
async fn english_is_given_back_without_a_model() {
    // No recording: a question to the model would fail.
    let none = bus(Replay::new());
    let t = translate(&none, "The  yield of the turbines is high.")
        .await
        .unwrap();
    assert!(t.english && t.model.is_empty(), "{t:?}");
    assert_eq!(t.text, "The yield of the turbines is high.");
}

#[tokio::test]
async fn what_the_model_did_not_translate_is_never_called_english() {
    // Given back as it was, or put into another language.
    for wrong in [
        FRENCH,
        "Die Ausbeute der Turbinen erreicht 2019 einen Wert von 3,5 %.",
    ] {
        let e = translate(&model("English", wrong), FRENCH)
            .await
            .unwrap_err();
        assert!(format!("{e:?}").contains("bad_output"), "{e:?}");
    }
}

#[tokio::test]
async fn a_few_words_are_read_with_the_language_of_their_page() {
    let on = |page: &'static str, answer: &str| {
        let bus = model("Klingon", answer);
        bus.register(
            Spec {
                name: "document.text",
                summary: "a page",
                stability: Stability::Experimental,
                permission: Permission::read(),
            },
            move |_: Cx, _: Value| async move {
                Ok::<_, CommandError>(
                    json!({ "page": 1, "text": page, "boxes": [], "words": [], "lines": [], "unknown": 0 }),
                )
            },
        )
        .unwrap();
        bus
    };
    let ask = async |bus: Arc<Bus>, text: &str| -> Translation {
        let file = BlobRef {
            hash: Hash::of(b"paper"),
            size: 5,
            media_type: MediaType::pdf(),
        };
        let input = json!({ "text": text, "file": file, "page": 1 });
        let v = bus
            .call(Envelope::new("understanding.translate", input))
            .await
            .unwrap();
        serde_json::from_value(v).unwrap()
    };
    let german = "Wir schlagen ein neues Verfahren zur Erkennung von Bildern vor.";
    let english = "We propose a new method for the recognition of images.";
    let t = ask(
        on(german, "Results of the measurement"),
        "Ergebnisse der Messung",
    )
    .await;
    assert_eq!((t.from.as_str(), t.english), ("German", false));
    // On an English page, and nothing to change: English.
    let t = ask(on(english, "Bayesian inference"), "Bayesian inference").await;
    assert_eq!((t.from.as_str(), t.english), ("English", true));
    // On an English page, but not English.
    let t = ask(
        on(english, "Results of the measurement"),
        "Ergebnisse der Messung",
    )
    .await;
    assert_eq!((t.from.as_str(), t.english), ("Klingon", false));
}
