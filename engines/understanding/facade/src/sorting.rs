//! `understanding.suggest_folders`: which papers belong together (founder request, 2026-11-24).
//!
//! Two questions to the model, both with an enforced schema: which folders there should be, and
//! which of them each paper goes into. The second answer can only name those folders, once per
//! paper, so every paper is in exactly one place or with the unsure ones. It only suggests.

use std::collections::HashSet;
use std::time::Instant;

use ep_bus::{CommandError, Cx};
use ep_document_contract::PageText;
use ep_inference_client::{Ask, Said, unreadable};
use ep_understanding_contract::{
    FolderSuggestion, SortPaper, SuggestFolders, SuggestedFolder, errors, events,
};
use serde_json::{Map, Value, json};

use super::prompts::PROMPTS;
use super::{Understanding, head, ms, squash};

/// Where a paper goes that fits nowhere.
const OTHER: &str = "Other";
/// Most papers at once, per question, and folders.
const MOST: usize = 300;
const PER_QUESTION: usize = 25;
const IN_NAMES: usize = 90;
const FOLDERS: usize = 8;
/// How many folders are worth having for this many papers (about three papers each).
fn worth(papers: usize) -> usize {
    papers.div_ceil(3).clamp(1, FOLDERS)
}

/// Text of the first page shown to the model.
const START: usize = 220;
/// Text of what is known about a paper, shown instead.
const ABOUT: usize = 320;
/// All lines of one question together (a model reads about 6000 tokens).
const ALL: usize = 13_000;
/// A line has at least this much of every paper.
const LEAST: usize = 70;

/// A folder name as it may be used: short, no control characters or path separators.
fn clean_folder(name: &str) -> Option<String> {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let s = squash(&s);
    let s = head(s.trim_matches(['.', ' ', '-']), 40).trim().to_string();
    (!s.is_empty() && !s.eq_ignore_ascii_case(OTHER)).then_some(s)
}

/// Folder names from the model, with the existing spelling where there is one; no doubles.
fn folder_names(said: &Value, existing: &[String], most: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    said["folders"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| clean_folder(n.as_str()?))
        .map(|n| {
            existing
                .iter()
                .find(|e| e.eq_ignore_ascii_case(&n))
                .cloned()
                .unwrap_or(n)
        })
        .filter(|n| seen.insert(n.to_lowercase()))
        .take(most)
        .collect()
}

impl Understanding {
    fn sorting(&self, cx: &Cx, id: Option<&str>, step: &str, done: usize, total: usize) {
        if let Some(id) = id {
            let data = json!({ "id": id, "step": step, "done": done, "total": total });
            self.link().publish(cx, events::SORTING, data);
        }
    }

    async fn line(&self, cx: &Cx, n: usize, p: &SortPaper) -> Result<String, CommandError> {
        if let Some(about) = p.about.as_deref().filter(|a| !a.trim().is_empty()) {
            return Ok(format!(
                "{n}. {} | {}",
                head(&squash(&p.title), 120),
                head(&squash(about), ABOUT)
            ));
        }
        let input = json!({ "file": p.file, "page": 1 });
        let start = match self
            .link()
            .call::<PageText>(cx, "document.text", input)
            .await
        {
            Ok(t) => squash(&t.text),
            Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
            // A scanned or damaged first page: its title has to do.
            Err(_) => String::new(),
        };
        Ok(format!(
            "{n}. {} | {}",
            head(&squash(&p.title), 120),
            head(&start, START)
        ))
    }

    /// Suggest folders for papers.
    ///
    /// # Errors
    /// No paper, too many, or the errors of `inference.complete`.
    #[allow(clippy::too_many_lines)] // two questions and their checks
    pub async fn suggest_folders(
        &self,
        cx: &Cx,
        i: SuggestFolders,
    ) -> Result<FolderSuggestion, CommandError> {
        let started = Instant::now();
        if i.papers.is_empty() {
            return Err(CommandError::failed(
                errors::NOTHING_TO_SORT,
                "select papers first",
            ));
        }
        if i.papers.len() > MOST {
            return Err(CommandError::failed(
                errors::TOO_MANY,
                format!("at most {MOST} papers at once"),
            ));
        }
        let id = i.stream.as_ref().map(|s| s.id.as_str());
        let total = i.papers.len();
        let mut lines = Vec::with_capacity(total);
        for (n, p) in i.papers.iter().enumerate() {
            self.sorting(cx, id, "reading", n, total);
            lines.push(self.line(cx, n + 1, p).await?);
        }
        self.sorting(cx, id, "thinking", 0, total);
        let existing: Vec<String> = i.folders.iter().map(|f| f.name.clone()).collect();
        // Many papers: every k-th, so that all kinds are seen.
        let step = total.div_ceil(IN_NAMES);
        let sample: Vec<&str> = lines.iter().step_by(step).map(String::as_str).collect();
        let most = worth(total);
        let have = if existing.is_empty() {
            "none".to_string()
        } else {
            existing.join("; ")
        };
        let schema = json!({ "type": "object", "properties": { "folders": { "type": "array", "items": { "type": "string", "minLength": 2, "maxLength": 32 }, "minItems": 1, "maxItems": most } }, "required": ["folders"], "additionalProperties": false });
        let question = format!("Existing folders: {have}\n\nWhich folders?");
        // As much of every paper as fits; when no names come of it, once more with less.
        let width = (ALL / sample.len().max(1)).max(LEAST);
        let mut answer = Err(CommandError::failed("bad_output", "no folder names"));
        for width in [width, LEAST] {
            let data: Vec<&str> = sample.iter().map(|l| head(l, width)).collect();
            let ask = Ask::prompt("sort.names", PROMPTS.get("sort.names")?, question.clone())
                .data(data.join("\n"))
                .schema(schema.clone());
            answer = self.model.json::<Value>(cx, ask).await;
            match &answer {
                Err(e) if unreadable(e) => {}
                _ => break,
            }
        }
        let Said { value: said, model } = answer?;
        let names = folder_names(&said, &existing, most);
        let mut groups: Vec<(String, Vec<String>)> =
            names.iter().map(|n| (n.clone(), vec![])).collect();
        let mut unsure = vec![];
        if names.is_empty() {
            unsure = i.papers.iter().map(|p| p.id.clone()).collect();
        } else {
            let mut choices: Vec<&str> = names.iter().map(String::as_str).collect();
            choices.push(OTHER);
            for (c, part) in lines.chunks(PER_QUESTION).enumerate() {
                let first = c * PER_QUESTION;
                self.sorting(cx, id, "sorting", first, total);
                let keys: Vec<String> = (first..first + part.len())
                    .map(|n| (n + 1).to_string())
                    .collect();
                let one = json!({ "type": "string", "enum": choices });
                let props: Map<String, Value> =
                    keys.iter().map(|k| (k.clone(), one.clone())).collect();
                let schema = json!({ "type": "object", "properties": props, "required": keys, "additionalProperties": false });
                let tokens = u32::try_from(part.len() * 16 + 40).unwrap_or(600);
                let ask = Ask::prompt(
                    "sort.assign",
                    PROMPTS.get("sort.assign")?,
                    format!("Folders: {}", choices.join("; ")),
                )
                .data(part.join("\n"))
                .schema(schema)
                .tokens(tokens);
                let said = match self.model.json::<Value>(cx, ask).await {
                    Ok(said) => said.value,
                    // One part that cannot be read does not lose the others: its papers stay where
                    // they are.
                    Err(e) if unreadable(&e) => {
                        tracing::warn!(%e, first, "papers could not be sorted");
                        Value::Null
                    }
                    Err(e) => return Err(e),
                };
                for (k, p) in keys.iter().zip(&i.papers[first..]) {
                    match groups
                        .iter_mut()
                        .find(|(n, _)| said[k.as_str()].as_str() == Some(n.as_str()))
                    {
                        Some((_, list)) => list.push(p.id.clone()),
                        None => unsure.push(p.id.clone()),
                    }
                }
            }
        }
        Ok(FolderSuggestion {
            folders: groups
                .into_iter()
                .filter(|(_, papers)| !papers.is_empty())
                .map(|(name, papers)| SuggestedFolder {
                    existing: i
                        .folders
                        .iter()
                        .find(|f| f.name == name)
                        .map(|f| f.id.clone()),
                    name,
                    papers,
                })
                .collect(),
            unsure,
            model,
            total_ms: ms(started),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn few_papers_get_few_folders() {
        assert_eq!([1, 2, 5, 9, 40, 300].map(worth), [1, 1, 2, 3, 8, 8]);
    }

    #[test]
    fn folder_names_are_clean_and_not_doubled() {
        let said = json!({ "folders": ["Renewable energy", "renewable Energy ", "a/b:c", "Other", "  ", "INVOICES", 5] });
        assert_eq!(
            folder_names(&said, &["Invoices".into()], 6),
            ["Renewable energy", "a b c", "Invoices"]
        );
        assert!(clean_folder(&"x".repeat(90)).unwrap().len() <= 40);
        assert_eq!(clean_folder("..\\..\\"), None);
    }
}
