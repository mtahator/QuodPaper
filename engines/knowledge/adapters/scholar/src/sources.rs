//! What is asked of which source, and in which order (CONTRACT.md, *References*).

use ep_knowledge_contract::{Notice, NoticeKind, ScholarName, Work};
use ep_text::ids;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};

use crate::client::Scholar;
use crate::matching::{self, Printed};
use crate::notices::{self, Said};
use crate::parse;

/// Where each source answers.
pub mod base {
    /// OpenAlex.
    pub const OPENALEX: &str = "https://api.openalex.org";
    /// Semantic Scholar graph API.
    pub const S2: &str = "https://api.semanticscholar.org/graph/v1";
    /// Semantic Scholar recommendations.
    pub const S2_RECOMMEND: &str = "https://api.semanticscholar.org/recommendations/v1";
    /// arXiv.
    pub const ARXIV: &str = "https://export.arxiv.org/api/query";
    /// Crossref.
    pub const CROSSREF: &str = "https://api.crossref.org";
    /// Europe PMC.
    pub const EUROPEPMC: &str = "https://www.ebi.ac.uk/europepmc/webservices/rest/search";
    /// English Wikipedia's API.
    pub const WIKIPEDIA: &str = "https://en.wikipedia.org/w/api.php";
}

const S2_FIELDS: &str =
    "title,authors,venue,year,abstract,externalIds,openAccessPdf,isOpenAccess,citationCount,url";

/// Encoded in a query: all but letters, digits and `-._~`.
const QUERY: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');
/// Encoded in an id within a path: `/` and `:` kept too (DOIs).
const PATH: &AsciiSet = &QUERY.remove(b'/').remove(b':');

fn enc(s: &str) -> String {
    utf8_percent_encode(s, QUERY).to_string()
}

fn id(s: &str) -> String {
    utf8_percent_encode(s, PATH).to_string()
}

/// What a reference gives to look it up with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lookup {
    /// The entry as printed.
    pub entry: Option<String>,
    /// DOI.
    pub doi: Option<String>,
    /// arXiv id.
    pub arxiv: Option<String>,
    /// Title.
    pub title: Option<String>,
    /// First author's family name.
    pub author: Option<String>,
    /// Year.
    pub year: Option<u32>,
}

/// URLs, one place (tests record answers by them).
pub mod url {
    use super::{S2_FIELDS, base, enc, id as pid};

    /// Crossref work by DOI.
    #[must_use]
    pub fn crossref_doi(doi: &str) -> String {
        format!("{}/works/{}", base::CROSSREF, pid(doi))
    }
    /// Crossref search.
    #[must_use]
    pub fn crossref_search(q: &str, n: u32) -> String {
        format!(
            "{}/works?query.bibliographic={}&rows={n}",
            base::CROSSREF,
            enc(q)
        )
    }
    /// OpenAlex work by DOI.
    #[must_use]
    pub fn openalex_doi(doi: &str) -> String {
        format!("{}/works/doi:{}", base::OPENALEX, pid(doi))
    }
    /// OpenAlex work by id.
    #[must_use]
    pub fn openalex_id(id: &str) -> String {
        format!("{}/works/{id}", base::OPENALEX)
    }
    /// OpenAlex search (by title when `title`).
    #[must_use]
    pub fn openalex_search(q: &str, n: u32, title: bool) -> String {
        if title {
            format!(
                "{}/works?filter=title.search:{}&per-page={n}",
                base::OPENALEX,
                enc(q)
            )
        } else {
            format!("{}/works?search={}&per-page={n}", base::OPENALEX, enc(q))
        }
    }
    /// OpenAlex works citing a work.
    #[must_use]
    pub fn openalex_citing(id: &str, n: u32) -> String {
        format!(
            "{}/works?filter=cites:{id}&sort=cited_by_count:desc&per-page={n}",
            base::OPENALEX
        )
    }
    /// The words of a comment, a reply, a correction or a retraction in a title.
    const NOTICE_WORDS: &str = "comment|commentary|reply|\"response to\"|rebuttal|critique|criticism|correspondence|\"letter to\"|erratum|corrigendum|correction|retraction|\"expression of concern\"";
    /// OpenAlex works citing a work whose titles have the words of a comment or a correction.
    #[must_use]
    pub fn openalex_notices(id: &str) -> String {
        format!(
            "{}/works?filter=cites:{id},title.search:{}&per-page=100",
            base::OPENALEX,
            enc(NOTICE_WORDS)
        )
    }
    /// OpenAlex works of a title citing a work.
    #[must_use]
    pub fn openalex_citing_titled(id: &str, title: &str) -> String {
        format!(
            "{}/works?filter=cites:{id},title.search:{}&per-page=5",
            base::OPENALEX,
            enc(title)
        )
    }
    /// Crossref records that update a DOI: corrections, retractions.
    #[must_use]
    pub fn crossref_updates(doi: &str) -> String {
        format!(
            "{}/works?filter=updates:{}&rows=10",
            base::CROSSREF,
            pid(doi)
        )
    }
    /// OpenAlex works a work cites (its references), most cited first.
    #[must_use]
    pub fn openalex_cited_by(id: &str, n: u32) -> String {
        format!(
            "{}/works?filter=cited_by:{id}&sort=cited_by_count:desc&per-page={n}",
            base::OPENALEX
        )
    }
    /// OpenAlex works by ids.
    #[must_use]
    pub fn openalex_ids(ids: &[String]) -> String {
        format!(
            "{}/works?filter=openalex:{}&per-page={}",
            base::OPENALEX,
            ids.join("|"),
            ids.len()
        )
    }
    /// Semantic Scholar paper by id (`DOI:…`, `ARXIV:…`, or its own).
    #[must_use]
    pub fn s2_paper(id: &str) -> String {
        format!("{}/paper/{}?fields={S2_FIELDS}", base::S2, pid(id))
    }
    /// Semantic Scholar search.
    #[must_use]
    pub fn s2_search(q: &str, n: u32) -> String {
        format!(
            "{}/paper/search?query={}&limit={n}&fields={S2_FIELDS}",
            base::S2,
            enc(q)
        )
    }
    /// Semantic Scholar citing papers.
    #[must_use]
    pub fn s2_citing(id: &str, n: u32) -> String {
        format!(
            "{}/paper/{}/citations?limit={n}&fields={S2_FIELDS}",
            base::S2,
            pid(id)
        )
    }
    /// Semantic Scholar references of a paper.
    #[must_use]
    pub fn s2_references(id: &str, n: u32) -> String {
        format!(
            "{}/paper/{}/references?limit={n}&fields={S2_FIELDS}",
            base::S2,
            pid(id)
        )
    }
    /// Semantic Scholar related papers.
    #[must_use]
    pub fn s2_related(id: &str, n: u32) -> String {
        format!(
            "{}/papers/forpaper/{}?limit={n}&fields={S2_FIELDS}",
            base::S2_RECOMMEND,
            pid(id)
        )
    }
    /// arXiv by id.
    #[must_use]
    pub fn arxiv_id(id: &str) -> String {
        format!("{}?id_list={}", base::ARXIV, enc(id))
    }
    /// arXiv search by title.
    #[must_use]
    pub fn arxiv_title(title: &str, n: u32) -> String {
        format!(
            "{}?search_query=ti:{}&max_results={n}",
            base::ARXIV,
            enc(&format!("\"{title}\""))
        )
    }
    /// arXiv search.
    #[must_use]
    pub fn arxiv_search(q: &str, n: u32) -> String {
        format!(
            "{}?search_query=all:{}&max_results={n}",
            base::ARXIV,
            enc(q)
        )
    }
    /// Europe PMC search.
    #[must_use]
    pub fn europepmc(q: &str, n: u32) -> String {
        format!(
            "{}?query={}&format=json&resultType=core&pageSize={n}",
            base::EUROPEPMC,
            enc(q)
        )
    }
    /// Wikipedia search: the plain-text introduction and address of the pages found.
    #[must_use]
    pub fn wikipedia_search(q: &str, n: u32) -> String {
        format!(
            "{}?action=query&format=json&formatversion=2&generator=search&gsrsearch={}&gsrlimit={n}&prop=extracts%7Cinfo&exintro=1&explaintext=1&exlimit={n}&inprop=url",
            base::WIKIPEDIA,
            enc(q)
        )
    }
}

fn json(body: Option<String>) -> serde_json::Value {
    body.and_then(|b| serde_json::from_str(&b).ok())
        .unwrap_or_default()
}

impl Scholar {
    /// A work by DOI: Crossref, enriched by OpenAlex.
    ///
    /// # Errors
    /// None knows it and one could not be asked.
    pub async fn by_doi(&self, doi: &str) -> Result<Option<Work>, String> {
        let Some(doi) = ids::doi(doi) else {
            return Ok(None);
        };
        let a = self
            .get(ScholarName::Crossref, &url::crossref_doi(&doi))
            .await;
        let b = self
            .get(ScholarName::OpenAlex, &url::openalex_doi(&doi))
            .await;
        let failed = a.as_ref().err().or(b.as_ref().err()).cloned();
        let a = a
            .ok()
            .flatten()
            .map(|x| parse::crossref_list(&json(Some(x))))
            .and_then(|l| l.into_iter().next());
        let b = b
            .ok()
            .flatten()
            .and_then(|x| parse::openalex(&json(Some(x))));
        Ok(match (a, b) {
            (Some(a), Some(b)) => Some(parse::merge(a, b)),
            (a, b) => match (a.or(b), failed) {
                // The source that did not answer may know it.
                (None, Some(e)) => return Err(e),
                (found, _) => found,
            },
        })
    }

    /// A work by arXiv id.
    ///
    /// # Errors
    /// arXiv failed.
    pub async fn by_arxiv(&self, id: &str) -> Result<Option<Work>, String> {
        let Some(id) = ids::arxiv(id) else {
            return Ok(None);
        };
        let body = self.get(ScholarName::Arxiv, &url::arxiv_id(&id)).await?;
        Ok(body.and_then(|b| {
            parse::arxiv(&b)
                .into_iter()
                .find(|w| w.ids.arxiv.as_deref() == Some(id.as_str()))
        }))
    }

    /// The work a printed reference names, by the title most like its own. Crossref is asked
    /// first (it answers without a daily limit), with the title and then with the whole entry;
    /// then OpenAlex and Semantic Scholar, and arXiv for a preprint or when one of them failed.
    /// Only a work whose title, author and year agree with the entry is taken.
    ///
    /// # Errors
    /// None was found and a source could not be asked: it may be found another time.
    pub async fn find(&self, l: &Lookup) -> Result<Option<Work>, String> {
        let author = l.author.as_deref().unwrap_or_default();
        let title = l.title.as_deref().map(str::trim).filter(|t| !t.is_empty());
        let made = title.map(|t| {
            let year = l.year.map(|y| format!(" {y}")).unwrap_or_default();
            format!("{author} {t}{year}").trim().to_string()
        });
        let Some(entry) = l.entry.as_deref().or(made.as_deref()) else {
            return Ok(None);
        };
        let printed = Printed {
            entry,
            title,
            year: l.year,
        };
        let mut err = None;
        let mut asks: Vec<(ScholarName, String)> = vec![];
        if let Some(m) = &made {
            asks.push((ScholarName::Crossref, url::crossref_search(m, 5)));
        }
        if l.entry.is_some() {
            let start: String = entry.chars().take(300).collect();
            asks.push((ScholarName::Crossref, url::crossref_search(&start, 5)));
        }
        if let Some(t) = title {
            let t = searchable(t);
            asks.push((ScholarName::OpenAlex, url::openalex_search(&t, 5, true)));
            let q = format!("{t} {author}");
            asks.push((ScholarName::SemanticScholar, url::s2_search(q.trim(), 5)));
            asks.push((ScholarName::Arxiv, url::arxiv_title(&t, 3)));
        }
        for (source, u) in asks {
            // OpenAlex and Semantic Scholar know arXiv's papers, and arXiv is asked once in three
            // seconds: only what looks like a preprint waits for it, or what they could not say.
            if source == ScholarName::Arxiv && err.is_none() && !preprint(entry) {
                continue;
            }
            let body = match self.get(source, &u).await {
                Ok(b) => b,
                Err(e) => {
                    err = Some(e);
                    continue;
                }
            };
            let Some(body) = body else { continue };
            let found = match source {
                ScholarName::Crossref => matching::crossref(&json(Some(body))),
                ScholarName::Arxiv => parse::arxiv(&body).into_iter().map(Into::into).collect(),
                ScholarName::OpenAlex => parse::openalex_list(&json(Some(body)))
                    .into_iter()
                    .map(Into::into)
                    .collect(),
                _ => parse::s2_list(&json(Some(body)))
                    .into_iter()
                    .map(Into::into)
                    .collect(),
            };
            if let Some(w) = matching::best(printed, found) {
                return Ok(Some(w));
            }
        }
        err.map_or(Ok(None), Err)
    }

    /// A reference looked up: by DOI, by arXiv id, else by title.
    ///
    /// # Errors
    /// Every source asked failed.
    pub async fn resolve(&self, l: &Lookup) -> Result<Option<Work>, String> {
        let mut found: Option<Work> = None;
        let mut err = None;
        if let Some(d) = &l.doi {
            match self.by_doi(d).await {
                Ok(w) => found = w,
                Err(e) => err = Some(e),
            }
        }
        if let Some(a) = &l.arxiv {
            match self.by_arxiv(a).await {
                Ok(Some(w)) => found = Some(found.map_or(w.clone(), |f| parse::merge(f, w))),
                Ok(None) => {}
                Err(e) => err = Some(e),
            }
        }
        if found.is_none() {
            match self.find(l).await {
                Ok(w) => found = w,
                Err(e) => err = Some(e),
            }
            // What OpenAlex adds (a free copy, the abstract) is had by DOI, without a search.
            if let Some(w) = &found
                && !w.sources.contains(&ScholarName::OpenAlex)
                && let Some(d) = &w.ids.doi
                && let Ok(Some(b)) = self.get(ScholarName::OpenAlex, &url::openalex_doi(d)).await
                && let Some(o) = parse::openalex(&json(Some(b)))
            {
                found = found.map(|f| parse::merge(f, o));
            }
        }
        // A free copy: OpenAlex knows most; Semantic Scholar when it does not.
        if let Some(w) = &found
            && w.links.pdf.is_none()
            && !w.sources.contains(&ScholarName::SemanticScholar)
            && !w.sources.contains(&ScholarName::OpenAlex)
        {
            let id = w
                .ids
                .doi
                .as_ref()
                .map(|d| format!("DOI:{d}"))
                .or_else(|| w.ids.arxiv.as_ref().map(|a| format!("ARXIV:{a}")));
            if let Some(id) = id
                && let Ok(Some(b)) = self
                    .get(ScholarName::SemanticScholar, &url::s2_paper(&id))
                    .await
                && let Some(s) = parse::s2(&json(Some(b)))
            {
                found = found.map(|f| parse::merge(f, s));
            }
        }
        match (found, err) {
            (None, Some(e)) => Err(e),
            (f, _) => Ok(f),
        }
    }

    /// Works matching words, from the sources asked (default OpenAlex, then Semantic Scholar).
    ///
    /// # Errors
    /// Every source failed.
    pub async fn search(
        &self,
        q: &str,
        sources: &[ScholarName],
        n: u32,
    ) -> Result<Vec<Work>, String> {
        let sources = if sources.is_empty() {
            &[ScholarName::OpenAlex, ScholarName::SemanticScholar][..]
        } else {
            sources
        };
        let mut out: Vec<Work> = vec![];
        let mut err = None;
        let mut any = false;
        for s in sources {
            let (u, read): (String, fn(&str) -> Vec<Work>) = match s {
                ScholarName::OpenAlex => (url::openalex_search(q, n, false), |b| {
                    parse::openalex_list(&json(Some(b.to_string())))
                }),
                ScholarName::SemanticScholar => (url::s2_search(q, n), |b| {
                    parse::s2_list(&json(Some(b.to_string())))
                }),
                ScholarName::Crossref => (url::crossref_search(q, n), |b| {
                    parse::crossref_list(&json(Some(b.to_string())))
                }),
                ScholarName::EuropePmc => (url::europepmc(q, n), |b| {
                    parse::europepmc_list(&json(Some(b.to_string())))
                }),
                ScholarName::Arxiv => (url::arxiv_search(q, n), parse::arxiv),
                ScholarName::Wikipedia => (url::wikipedia_search(q, n), |b| {
                    parse::wikipedia(&json(Some(b.to_string())))
                }),
                ScholarName::Entry => continue,
            };
            match self.get(*s, &u).await {
                Ok(b) => {
                    any = true;
                    for w in b.map(|b| read(&b)).unwrap_or_default() {
                        add(&mut out, w);
                    }
                }
                Err(e) => err = Some(e),
            }
            if out.len() >= n as usize {
                break;
            }
        }
        out.truncate(n as usize);
        match err {
            Some(e) if !any => Err(e),
            _ => Ok(out),
        }
    }

    /// The OpenAlex id of a work, looked up by DOI when missing.
    async fn openalex_of(&self, w: &Work) -> Option<String> {
        if let Some(i) = &w.ids.openalex {
            return Some(i.clone());
        }
        self.openalex_work(w).await?.ids.openalex
    }

    /// A work as OpenAlex knows it, by its DOI.
    async fn openalex_work(&self, w: &Work) -> Option<Work> {
        // A preprint known by its arXiv id alone has the DOI arXiv gives it.
        let d = w.ids.doi.clone().or_else(|| {
            w.ids
                .arxiv
                .as_ref()
                .map(|a| format!("10.48550/arxiv.{}", a.to_lowercase()))
        })?;
        let b = self
            .get(ScholarName::OpenAlex, &url::openalex_doi(&d))
            .await
            .ok()??;
        parse::openalex(&json(Some(b)))
    }

    /// The comments on a work, the replies, corrections and retractions: works citing it whose
    /// titles say so of it, the critique its own authors reply to, and what its publisher
    /// registered. The most cited works citing it seldom hold them.
    ///
    /// # Errors
    /// Every source failed.
    pub async fn notices(&self, w: &Work) -> Result<Vec<Notice>, String> {
        let known = self.openalex_work(w).await;
        let paper = known.as_ref().unwrap_or(w);
        let (cited, updates) = futures::join!(self.notices_citing(paper), self.updates(paper));
        let failed = match (&cited, &updates) {
            (Err(e), Err(_)) => Some(e.clone()),
            _ => None,
        };
        if let Some(e) = failed {
            return Err(e);
        }
        // What a publisher registered is told of its kind the surest.
        let mut out: Vec<Notice> = updates.unwrap_or_default();
        for n in cited.unwrap_or_default() {
            let same = |o: &Notice| {
                (o.work.ids.doi.is_some() && o.work.ids.doi == n.work.ids.doi)
                    || (o.work.ids.openalex.is_some() && o.work.ids.openalex == n.work.ids.openalex)
            };
            if !out.iter().any(same) {
                out.push(n);
            }
        }
        Ok(out)
    }

    async fn updates(&self, w: &Work) -> Result<Vec<Notice>, String> {
        let Some(doi) = w.ids.doi.as_deref() else {
            return Ok(vec![]);
        };
        let b = self
            .get(ScholarName::Crossref, &url::crossref_updates(doi))
            .await?;
        Ok(notices::updates(doi, &json(b)))
    }

    async fn notices_citing(&self, w: &Work) -> Result<Vec<Notice>, String> {
        let Some(id) = w.ids.openalex.as_deref() else {
            return Ok(vec![]);
        };
        let b = self
            .get(ScholarName::OpenAlex, &url::openalex_notices(id))
            .await?;
        let mut out = vec![];
        for found in parse::openalex_list(&json(b)) {
            match notices::said(w, &found) {
                Some(Said::About(kind)) => out.push(Notice { kind, work: found }),
                Some(Said::OwnReply(title)) => {
                    let u = url::openalex_citing_titled(id, &searchable(&title));
                    let b = self.get(ScholarName::OpenAlex, &u).await.ok().flatten();
                    let critique = parse::openalex_list(&json(b))
                        .into_iter()
                        .find(|c| parse::same_work(&title, None, c));
                    // A reply to something that does not cite the paper is about another one.
                    if let Some(work) = critique {
                        let kind = NoticeKind::Comment;
                        out.push(Notice { kind, work });
                        let kind = NoticeKind::Reply;
                        out.push(Notice { kind, work: found });
                    }
                }
                None => {}
            }
        }
        Ok(out)
    }

    fn s2_id(w: &Work) -> Option<String> {
        w.ids
            .s2
            .clone()
            .or_else(|| w.ids.doi.as_ref().map(|d| format!("DOI:{d}")))
            .or_else(|| w.ids.arxiv.as_ref().map(|a| format!("ARXIV:{a}")))
    }

    /// Papers citing a work, most cited first: OpenAlex, else Semantic Scholar.
    ///
    /// # Errors
    /// Every source failed.
    pub async fn citing(&self, w: &Work, n: u32) -> Result<Vec<Work>, String> {
        let mut err = None;
        if let Some(id) = self.openalex_of(w).await {
            match self
                .get(ScholarName::OpenAlex, &url::openalex_citing(&id, n))
                .await
            {
                Ok(Some(b)) => {
                    let l = parse::openalex_list(&json(Some(b)));
                    if !l.is_empty() {
                        return Ok(l);
                    }
                }
                Ok(None) => {}
                Err(e) => err = Some(e),
            }
        }
        if let Some(id) = Self::s2_id(w) {
            match self
                .get(ScholarName::SemanticScholar, &url::s2_citing(&id, n))
                .await
            {
                Ok(b) => return Ok(parse::s2_list(&json(b))),
                Err(e) => err = Some(e),
            }
        }
        err.map_or(Ok(vec![]), Err)
    }

    /// The works a work cites (its references), most cited first: OpenAlex, else Semantic
    /// Scholar.
    ///
    /// # Errors
    /// Every source failed.
    pub async fn references(&self, w: &Work, n: u32) -> Result<Vec<Work>, String> {
        let mut err = None;
        if let Some(id) = self.openalex_of(w).await {
            match self
                .get(ScholarName::OpenAlex, &url::openalex_cited_by(&id, n))
                .await
            {
                Ok(Some(b)) => {
                    let l = parse::openalex_list(&json(Some(b)));
                    if !l.is_empty() {
                        return Ok(l);
                    }
                }
                Ok(None) => {}
                Err(e) => err = Some(e),
            }
        }
        if let Some(id) = Self::s2_id(w) {
            match self
                .get(ScholarName::SemanticScholar, &url::s2_references(&id, n))
                .await
            {
                Ok(b) => return Ok(parse::s2_list(&json(b))),
                Err(e) => err = Some(e),
            }
        }
        err.map_or(Ok(vec![]), Err)
    }

    /// Papers related to a work: OpenAlex's related works, else Semantic Scholar's
    /// recommendations, else papers on the subject its title names (a web page or a report is in
    /// no source, and still has papers about the same thing).
    ///
    /// # Errors
    /// Every source failed.
    pub async fn related(&self, w: &Work, n: u32) -> Result<Vec<Work>, String> {
        let mut err = None;
        if let Some(id) = self.openalex_of(w).await {
            match self
                .get(ScholarName::OpenAlex, &url::openalex_id(&id))
                .await
            {
                Ok(Some(b)) => {
                    let mut ids = parse::openalex_related(&json(Some(b)));
                    ids.truncate(n as usize);
                    if !ids.is_empty() {
                        match self
                            .get(ScholarName::OpenAlex, &url::openalex_ids(&ids))
                            .await
                        {
                            Ok(b) => {
                                let l = parse::openalex_list(&json(b));
                                if !l.is_empty() {
                                    return Ok(l);
                                }
                            }
                            Err(e) => err = Some(e),
                        }
                    }
                }
                Ok(None) => {}
                Err(e) => err = Some(e),
            }
        }
        if let Some(id) = Self::s2_id(w) {
            match self
                .get(ScholarName::SemanticScholar, &url::s2_related(&id, n))
                .await
            {
                Ok(b) => {
                    let l = parse::s2_list(&json(b));
                    if !l.is_empty() {
                        return Ok(l);
                    }
                }
                Err(e) => err = Some(e),
            }
        }
        let words = subject(&w.title);
        if !words.is_empty() {
            match self.search(&words, &[], n + 1).await {
                Ok(mut l) => {
                    l.retain(|x| !parse::same_work(&w.title, None, x));
                    l.truncate(n as usize);
                    return Ok(l);
                }
                Err(e) => err = Some(e),
            }
        }
        err.map_or(Ok(vec![]), Err)
    }
}

/// The words of a title that name its subject, at most ten; none when fewer than two do.
fn subject(title: &str) -> String {
    let words: Vec<&str> = title
        .split_whitespace()
        .filter(|w| !w.contains("://"))
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|w| !w.is_empty() && !ep_text::words::is_stop(&w.to_lowercase()))
        .take(10)
        .collect();
    if words.len() < 2 {
        return String::new();
    }
    words.join(" ")
}

/// A printed entry that says it is a preprint.
fn preprint(entry: &str) -> bool {
    let e = entry.to_lowercase();
    [
        "arxiv",
        "preprint",
        "corr abs",
        "openreview",
        "under review",
    ]
    .iter()
    .any(|w| e.contains(w))
}

/// A title as a search takes it: letters, digits and single spaces (a comma splits OpenAlex's
/// filter, a quotation mark ends arXiv's phrase).
fn searchable(title: &str) -> String {
    title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Add a work to a list, merging it into one it repeats (same DOI, arXiv id or title).
fn add(out: &mut Vec<Work>, w: Work) {
    let same = |a: &Work| {
        (a.ids.doi.is_some() && a.ids.doi == w.ids.doi)
            || (a.ids.arxiv.is_some() && a.ids.arxiv == w.ids.arxiv)
            || a.title.eq_ignore_ascii_case(&w.title)
    };
    if let Some(i) = out.iter().position(same) {
        let a = out.remove(i);
        out.insert(i, parse::merge(a, w));
    } else {
        out.push(w);
    }
}
