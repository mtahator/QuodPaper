//! E7: the sources cited where a paper names a method (design §8, §16.6), read through
//! `knowledge.resolve_reference` (metadata and abstract) when the network is allowed.

use std::collections::BTreeMap;

use ep_bus::{CommandError, Cx};
use ep_connections_contract::work::{SourceRead, TraceRequest};
use ep_connections_contract::{PaperId, errors};
use ep_connections_core::ladder;
use ep_connections_core::names::key;
use ep_knowledge_contract::{NetworkSetting, Work};
use serde_json::json;

use crate::{Connections, store_failed};

/// Sources read for one paper, by mention key.
type Kept = BTreeMap<String, Vec<SourceRead>>;

impl Connections {
    /// The sources read for a paper's mentions.
    pub(crate) async fn sources_of(
        &self,
        cx: &Cx,
        paper: PaperId,
    ) -> Result<Vec<SourceRead>, CommandError> {
        let t = self.tables(cx).await?;
        let kept: Kept = t
            .memo("sources", &paper.to_string())
            .map_err(store_failed)?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Ok(kept.into_values().flatten().collect())
    }

    /// Follow the citations at a mention (design §8.1 step 2): each cited entry is resolved and
    /// kept only when it names the method and is the cited work.
    #[allow(clippy::many_single_char_names)] // short names of one ladder step
    pub(crate) async fn trace(
        &self,
        cx: &Cx,
        i: &TraceRequest,
    ) -> Result<Vec<SourceRead>, CommandError> {
        let net: NetworkSetting = self
            .call(cx, "knowledge.network_setting", json!(null))
            .await?;
        if !net.allowed || net.air_gapped {
            return Err(CommandError::failed(
                errors::NETWORK_OFF,
                "the network is off: sources are not read",
            ));
        }
        let t = self.tables(cx).await?;
        let p = t
            .profile_data(i.paper)
            .map_err(store_failed)?
            .ok_or_else(|| CommandError::failed(errors::NO_PROFILE, "profile the paper first"))?;
        let (reg, profiles) = self.library_registry(cx).await?;
        let want = key(&i.mention);
        let m = profiles
            .iter()
            .find(|x| x.paper == i.paper)
            .and_then(|x| {
                x.mentions.iter().find(|m| {
                    m.key == want
                        || key(&m.name) == want
                        || m.short
                            .as_deref()
                            .is_some_and(|s| s.eq_ignore_ascii_case(i.mention.trim()))
                })
            })
            .cloned()
            .ok_or_else(|| {
                CommandError::failed(
                    errors::NOT_FOUND,
                    format!("the paper does not name {}", i.mention),
                )
            })?;
        // The method's names: the node's, else the mention's own.
        let mut names: Vec<String> = match reg.find(&m.name) {
            Some(n) => reg.node(n).names.iter().map(|x| x.name.clone()).collect(),
            None => vec![m.name.clone()],
        };
        if let Some(s) = &m.short {
            names.push(s.clone());
        }
        let mut out = Vec::new();
        for entry in ladder::entries(&m) {
            let Some(r) = p.references.iter().find(|r| r.index == entry) else {
                continue;
            };
            let w: Result<Work, _> = self
                .call(
                    cx,
                    "knowledge.resolve_reference",
                    json!({ "paper": i.paper, "index": entry, "network": true }),
                )
                .await;
            let w = match w {
                Ok(w) => w,
                Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
                Err(e) => {
                    out.push(SourceRead {
                        mention: m.key.clone(),
                        entry,
                        title: r.title.clone().unwrap_or_default(),
                        doi: r.doi.clone(),
                        year: r.year,
                        r#abstract: None,
                        kept: false,
                        why: format!("reading it failed: {e}"),
                        names: vec![],
                    });
                    continue;
                }
            };
            let (kept, why, found) = ladder::judge(&names, r, &w.title, w.r#abstract.as_deref());
            out.push(SourceRead {
                mention: m.key.clone(),
                entry,
                title: w.title,
                doi: w.ids.doi,
                year: w.year,
                r#abstract: w.r#abstract,
                kept,
                why,
                names: found,
            });
        }
        let mut all: Kept = t
            .memo("sources", &i.paper.to_string())
            .map_err(store_failed)?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        all.insert(m.key.clone(), out.clone());
        t.put_memo(
            "sources",
            &i.paper.to_string(),
            &serde_json::to_string(&all).map_err(|e| CommandError::failed("output", e))?,
        )
        .map_err(store_failed)?;
        Ok(out)
    }
}
