//! Texts for an embedding model: the words its family was trained with before a search or a passage,
//! and no longer than it reads.

use ep_inference_contract::EmbedKind;

/// Characters of a text given to the model: e5 and its kind read 512 tokens, about 1 500
/// characters of English; the rest is left out. Text dense in numbers and signs has more tokens
/// than that: the adapter cuts it by the model's own count.
pub const MOST_CHARS: usize = 1500;

/// `text` as the model `model` (a file name or id) wants it: e5 `query: ` / `passage: `, nomic
/// `search_query: ` / `search_document: `, bge a sentence before a search; others as it is.
#[must_use]
pub fn input(model: &str, kind: EmbedKind, text: &str) -> String {
    let m = model.to_lowercase();
    let prefix = if m.contains("e5") {
        match kind {
            EmbedKind::Query => "query: ",
            EmbedKind::Passage => "passage: ",
        }
    } else if m.contains("nomic") {
        match kind {
            EmbedKind::Query => "search_query: ",
            EmbedKind::Passage => "search_document: ",
        }
    } else if m.contains("bge") && kind == EmbedKind::Query {
        "Represent this sentence for searching relevant passages: "
    } else {
        ""
    };
    let text = ep_text::squash(text);
    let cut: String = text.chars().take(MOST_CHARS).collect();
    format!("{prefix}{cut}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_family_gets_its_own_words_and_long_texts_are_cut() {
        assert_eq!(
            input("e5-small-v2-q8_0", EmbedKind::Query, "carbon  stock"),
            "query: carbon stock"
        );
        assert_eq!(
            input("multilingual-e5-small", EmbedKind::Passage, "x"),
            "passage: x"
        );
        assert_eq!(
            input("nomic-embed-text-v1.5", EmbedKind::Passage, "x"),
            "search_document: x"
        );
        assert!(input("bge-small-en", EmbedKind::Query, "x").ends_with("passages: x"));
        assert_eq!(input("bge-small-en", EmbedKind::Passage, "x"), "x");
        let long = "word ".repeat(1000);
        assert_eq!(
            input("other", EmbedKind::Passage, &long).chars().count(),
            MOST_CHARS
        );
    }
}
