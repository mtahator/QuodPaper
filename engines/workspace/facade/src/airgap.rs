//! Papers and folders kept offline (plan 2026-12-12 C3): their text stays on this computer.

use std::sync::Arc;

use ep_bus::{CommandError, Cx};
use ep_store::rusqlite::params;
use ep_workspace_contract::{AirGap, AirGapQuery, SetAirGap, errors, events};
use serde_json::json;

use super::{Workspace, sql_err};

/// Papers given by id or file, and every folder holding them or holding those folders.
const QUERY: &str = "WITH RECURSIVE
    target(id) AS (
        SELECT id FROM paper
        WHERE id IN (SELECT value FROM json_each(?1)) OR hash IN (SELECT value FROM json_each(?2))
            OR id IN (SELECT paper FROM paper_version WHERE hash IN (SELECT value FROM json_each(?2)))
    ),
    holders(c) AS (
        SELECT collection FROM collection_paper WHERE paper IN (SELECT id FROM target)
        UNION
        SELECT k.parent FROM collection k JOIN holders h ON k.id = h.c WHERE k.parent IS NOT NULL
    )
    SELECT EXISTS (SELECT 1 FROM paper WHERE id IN (SELECT id FROM target) AND air_gapped = 1)
        OR EXISTS (SELECT 1 FROM collection WHERE id IN (SELECT c FROM holders) AND air_gapped = 1)
        OR (?3 AND (EXISTS (SELECT 1 FROM paper WHERE air_gapped = 1)
            OR EXISTS (SELECT 1 FROM collection WHERE air_gapped = 1))),
        (SELECT json_group_array(id) FROM target)";

// Bus handlers are async even when their work is synchronous.
#[allow(clippy::unused_async, clippy::unused_async_trait_impl)]
impl Workspace {
    pub(crate) async fn set_air_gap(
        self: Arc<Self>,
        cx: Cx,
        i: SetAirGap,
    ) -> Result<(), CommandError> {
        let o = self.require()?;
        let (table, id) = match (i.paper, i.collection) {
            (Some(p), None) => ("paper", p.to_string()),
            (None, Some(c)) => ("collection", c.to_string()),
            _ => {
                return Err(CommandError::InvalidInput {
                    message: "give one paper or one folder".into(),
                });
            }
        };
        let changed =
            o.db.write(|t| {
                t.execute(
                    &format!("UPDATE {table} SET air_gapped = ?2 WHERE id = ?1"),
                    params![id, i.on],
                )
            })
            .map_err(sql_err)?;
        if changed == 0 {
            return Err(CommandError::failed(
                errors::NOT_FOUND,
                format!("{table} {id}"),
            ));
        }
        o.record(
            &cx,
            "workspace.air_gap_changed",
            json!({ table: id, "on": i.on }),
        );
        if let Some(p) = i.paper
            && let Some(paper) = o.paper(p)?
        {
            self.publish(&cx, events::PAPER_CHANGED, &paper);
        }
        if let Some(c) = i.collection {
            self.say_folders(&cx, &[c], &[]);
        }
        Ok(())
    }

    pub(crate) async fn air_gap(
        self: Arc<Self>,
        _cx: Cx,
        i: AirGapQuery,
    ) -> Result<AirGap, CommandError> {
        let o = self.require()?;
        let papers = serde_json::to_string(&i.papers).unwrap_or_else(|_| "[]".into());
        let files: Vec<String> = i.files.iter().map(ep_types::Hash::to_hex).collect();
        let files = serde_json::to_string(&files).unwrap_or_else(|_| "[]".into());
        let (air_gapped, found): (bool, String) =
            o.db.read(|c| {
                c.query_row(QUERY, params![papers, files, i.library], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
            })
            .map_err(sql_err)?;
        Ok(AirGap {
            air_gapped,
            papers: serde_json::from_str(&found).unwrap_or_default(),
        })
    }
}
