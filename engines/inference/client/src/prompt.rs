use std::collections::BTreeMap;

use serde::Deserialize;

/// What a model is told for one job, kept in an asset with its version.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prompt {
    /// Goes up with every change of the words, so that what they made can be told apart.
    pub version: u32,
    /// Most tokens of the answer.
    pub tokens: u32,
    /// The words.
    pub system: String,
}

/// The prompts of an engine by name: a TOML asset with one table for each.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(transparent)]
pub struct Prompts(BTreeMap<String, Prompt>);

/// An asset that does not read, or lacks a prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptError(String);

impl std::fmt::Display for PromptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "prompt asset: {}", self.0)
    }
}

impl std::error::Error for PromptError {}

impl Prompts {
    /// Read an asset.
    ///
    /// # Errors
    /// It does not read.
    pub fn read(asset: &str) -> Result<Self, PromptError> {
        toml::from_str(asset).map_err(|e| PromptError(e.to_string()))
    }

    /// The prompt called `name`.
    ///
    /// # Errors
    /// There is none.
    pub fn get(&self, name: &str) -> Result<&Prompt, PromptError> {
        self.0
            .get(name)
            .ok_or_else(|| PromptError(format!("no `{name}`")))
    }

    /// `name@version`, as provenance records what made a thing.
    #[must_use]
    pub fn used(&self, name: &str) -> String {
        let version = self.0.get(name).map_or(0, |p| p.version);
        format!("{name}@{version}")
    }

    /// The names, in order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_asset_is_read_by_name() {
        let p = Prompts::read("[cell]\nversion = 2\ntokens = 40\nsystem = \"Fill it.\"\n").unwrap();
        assert_eq!(p.get("cell").unwrap().system, "Fill it.");
        assert_eq!(p.used("cell"), "cell@2");
        assert!(p.get("row").is_err());
        assert_eq!(p.names().collect::<Vec<_>>(), ["cell"]);
        assert!(Prompts::read("[cell]\nversion = 2\n").is_err());
    }
}
