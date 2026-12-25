//! `workspace.add_to_project` (P1.M7.BRG.1): copy papers of the open library, with their details
//! and tags, into another project or library folder. That folder is opened on its own for the copy
//! and closed again; the open library stays open.

use std::path::PathBuf;
use std::sync::Arc;

use ep_bus::{CommandError, Cx};
use ep_store::rusqlite::params;
use ep_types::PaperId;
use ep_workspace_contract::{AddToProject, AddedToProject, errors};
use ep_workspace_core::clean_tags;
use serde_json::json;

use super::library::not_found;
use super::{Workspace, blocking, open_folder, sql_err, store_file};

#[allow(clippy::unused_async)] // the bus calls handlers as futures
impl Workspace {
    pub(crate) async fn add_to_project(
        self: Arc<Self>,
        cx: Cx,
        i: AddToProject,
    ) -> Result<AddedToProject, CommandError> {
        let o = self.require()?;
        let mut papers = Vec::with_capacity(i.papers.len());
        for id in &i.papers {
            let p = o
                .paper(*id)?
                .ok_or_else(|| not_found(format!("paper {id}")))?;
            let path = o.blobs.path_of(&p.file.hash);
            papers.push((p, path));
        }
        let ids: Vec<PaperId> = papers
            .iter()
            .map(|_| PaperId::from_uuid(cx.ids.next()))
            .collect();
        let now = cx.clock.now_ms();
        let root = PathBuf::from(&i.folder);
        let here = o.root.clone();
        let extra = clean_tags(&i.tags);
        let by = cx.clone();
        blocking(move || {
            // The other folder is only written to, never cleared of its removed papers here.
            let there = open_folder(&root, false)?;
            if there.root == here {
                return Err(CommandError::failed(
                    errors::CONFLICT,
                    "that is the library already open",
                ));
            }
            let (mut added, mut already) = (0, 0);
            for ((p, path), id) in papers.into_iter().zip(ids) {
                let (copy, came_back) = store_file(&there, &path, id, now, p.source_url.clone())?;
                if came_back {
                    // Said in that library's history; nothing shows it now, so nothing is told.
                    there.record(
                        &by,
                        "workspace.papers_restored",
                        json!({ "papers": [copy.paper.id] }),
                    );
                }
                if copy.already_present && !came_back {
                    already += 1;
                } else {
                    added += 1;
                }
                let target = copy.paper.id.to_string();
                let mut tags = p.tags.clone();
                tags.extend(extra.iter().cloned());
                let tags = clean_tags(&tags);
                let authors = serde_json::to_string(&p.authors).unwrap_or_else(|_| "[]".into());
                there
                    .db
                    .write(|t| {
                        // Details the person set there are kept; empty ones come from here.
                        t.execute(
                            "UPDATE paper SET title = coalesce(title, ?2), authors = CASE WHEN authors IS NULL OR authors = '[]' THEN ?3 ELSE authors END, doi = coalesce(doi, ?4), original_name = ?5, metadata_source = coalesce(metadata_source, ?6), year = coalesce(year, ?7), venue = coalesce(venue, ?8), looked_up_ms = coalesce(looked_up_ms, ?9) WHERE id = ?1",
                            params![target, p.title, authors, p.doi, p.original_name, p.metadata_source, p.year, p.venue, p.looked_up_ms],
                        )?;
                        for tag in &tags {
                            t.execute(
                                "INSERT OR IGNORE INTO paper_tag (paper, tag) VALUES (?1, ?2)",
                                params![target, tag],
                            )?;
                        }
                        Ok::<_, ep_store::rusqlite::Error>(())
                    })
                    .map_err(sql_err)?;
            }
            Ok(AddedToProject {
                project: there.manifest.name.clone(),
                added,
                already,
            })
        })
        .await
    }
}
