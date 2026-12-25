//! Reading Zotero: a sample `zotero.sqlite` (fixtures/zotero) and recorded answers of the local
//! API, served by a stand-in on a free port.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ep_workspace_contract::{ZoteroApi, ZoteroFrom};
use ep_workspace_zotero::{api::Api, sqlite};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../fixtures/zotero")
}

/// A Zotero data folder made from the sample: the database, Better BibTeX's, and two PDFs.
fn sample(dir: &Path) {
    let db = rusqlite::Connection::open(dir.join("zotero.sqlite")).unwrap();
    db.execute_batch(&std::fs::read_to_string(fixtures().join("sample.sql")).unwrap())
        .unwrap();
    let bbt = rusqlite::Connection::open(dir.join("better-bibtex.sqlite")).unwrap();
    bbt.execute_batch(&std::fs::read_to_string(fixtures().join("better-bibtex.sql")).unwrap())
        .unwrap();
    for (key, name) in [("ATT1", "lovelace.pdf"), ("ATT2", "turing.pdf")] {
        let d = dir.join("storage").join(key);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(name), format!("%PDF-1.4 {name}")).unwrap();
    }
}

#[test]
fn a_copy_of_zotero_sqlite_gives_the_personal_library() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("Zotero");
    std::fs::create_dir_all(&data).unwrap();
    sample(&data);
    let before = std::fs::read(data.join("zotero.sqlite")).unwrap();
    let scratch = dir.path().join("scratch");
    let lib = sqlite::library(&data, &scratch).unwrap();
    assert_eq!(lib.from, ZoteroFrom::Copy);

    // Group items, deleted items and notes are left out.
    let keys: Vec<&str> = lib.items.iter().map(|i| i.key.as_str()).collect();
    assert_eq!(keys, ["ITEM1", "ITEM2", "ITEM3"]);
    let ada = &lib.items[0];
    assert_eq!(ada.title, "Notes on the Analytical Engine");
    assert_eq!(ada.authors, ["Lovelace, Ada"]);
    assert_eq!(ada.year.as_deref(), Some("1843"));
    assert_eq!(ada.container.as_deref(), Some("Scientific Memoirs"));
    assert_eq!(ada.doi.as_deref(), Some("10.1000/ada.1843"));
    assert_eq!(ada.tags, ["computing", "history"]);
    assert_eq!(ada.collections, ["COLL2"]);
    assert_eq!(ada.citekey.as_deref(), Some("lovelace1843notes"));
    assert!(ada.pdf.as_deref().unwrap().ends_with("lovelace.pdf"));
    assert!(Path::new(ada.pdf.as_deref().unwrap()).is_file());
    assert_eq!(lib.items[2].authors, ["World Health Organization"]);
    assert_eq!(lib.items[2].pdf, None);

    let names: Vec<(&str, Option<&str>, u32)> = lib
        .collections
        .iter()
        .map(|c| (c.name.as_str(), c.parent.as_deref(), c.items))
        .collect();
    assert_eq!(
        names,
        [("Computing", None, 2), ("History", Some("COLL1"), 1)]
    );

    // The live file is untouched and the copies are gone.
    assert_eq!(std::fs::read(data.join("zotero.sqlite")).unwrap(), before);
    assert_eq!(std::fs::read_dir(&scratch).unwrap().count(), 0);
    assert!(sqlite::library(&dir.path().join("nowhere"), &scratch).is_err());
}

/// Serve recorded answers: each request's path (without the query) picks one.
async fn stand_in(answers: &'static [(&'static str, &'static str)]) -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = l.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let mut buf = vec![0u8; 16 * 1024];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("/");
                let bare = path.split('?').next().unwrap_or(path);
                let body = answers
                    .iter()
                    .find(|(p, _)| *p == bare)
                    .map_or("[]", |(_, b)| *b);
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTotal-Results: 1\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(reply.as_bytes()).await;
            });
        }
    });
    port
}

#[tokio::test]
async fn the_local_api_gives_the_same_library() {
    // Recorded from Zotero 7's local API (shortened to the fields read).
    static ANSWERS: &[(&str, &str)] = &[
        (
            "/api/users/0/collections",
            r#"[{"key":"COLL1","meta":{"numItems":1},"data":{"key":"COLL1","name":"Computing","parentCollection":false}}]"#,
        ),
        (
            "/api/users/0/items/top",
            r#"[{"key":"ITEM1","data":{"key":"ITEM1","itemType":"journalArticle","title":"Notes on the Analytical Engine","creators":[{"creatorType":"author","firstName":"Ada","lastName":"Lovelace"},{"creatorType":"editor","firstName":"Luigi","lastName":"Menabrea"}],"date":"1843-10-01","publicationTitle":"Scientific Memoirs","DOI":"10.1000/ADA.1843","tags":[{"tag":"history"}],"collections":["COLL1"]}},
               {"key":"NOTE5","data":{"key":"NOTE5","itemType":"note","note":"x"}}]"#,
        ),
        (
            "/api/users/0/items",
            r#"[{"key":"ATT1","data":{"key":"ATT1","itemType":"attachment","parentItem":"ITEM1","linkMode":"imported_file","contentType":"application/pdf"}}]"#,
        ),
        (
            "/api/users/0/items/ATT1/file/view/url",
            "file:///C:/Users/a/Zotero/storage/ATT1/lovelace%20notes.pdf",
        ),
        (
            "/better-bibtex/json-rpc",
            r#"{"jsonrpc":"2.0","id":1,"result":{"ITEM1":"lovelace1843notes"}}"#,
        ),
    ];
    let api = Api {
        port: stand_in(ANSWERS).await,
    };
    assert_eq!(api.status().await, ZoteroApi::On);
    let lib = api.library().await.unwrap();
    assert_eq!(lib.from, ZoteroFrom::Api);
    assert_eq!(lib.collections.len(), 1);
    assert_eq!(lib.collections[0].parent, None);
    assert_eq!(lib.items.len(), 1);
    let ada = &lib.items[0];
    assert_eq!(ada.authors, ["Lovelace, Ada"]);
    assert_eq!(ada.year.as_deref(), Some("1843"));
    assert_eq!(ada.doi.as_deref(), Some("10.1000/ada.1843"));
    assert_eq!(ada.tags, ["history"]);
    assert_eq!(ada.collections, ["COLL1"]);
    assert_eq!(
        ada.pdf.as_deref(),
        Some("C:/Users/a/Zotero/storage/ATT1/lovelace notes.pdf")
    );
    assert_eq!(ada.citekey.as_deref(), Some("lovelace1843notes"));
}

#[tokio::test]
async fn a_closed_zotero_is_known_quickly() {
    let closed = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    let began = Instant::now();
    assert_eq!(Api { port }.status().await, ZoteroApi::NotRunning);
    assert!(
        began.elapsed() < Duration::from_millis(500),
        "{:?}",
        began.elapsed()
    );
}

#[tokio::test]
async fn a_slow_zotero_is_waited_for() {
    // It takes the connection at once and thinks for two seconds.
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut s, _) = l.accept().await.unwrap();
        let _ = s.read(&mut [0u8; 4096]).await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        let _ = s
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n[]")
            .await;
    });
    assert_eq!(Api { port }.status().await, ZoteroApi::On);
}
