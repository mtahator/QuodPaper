//! HTTPS (and plain HTTP to this computer) with a streamed answer.

use std::sync::Arc;
use std::time::{Duration, Instant};

use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper_util::client::legacy::Client as Pool;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;

/// What every request says it comes from.
pub const CLIENT_NAME: &str = "QuodPaper/0.1";
/// Longest wait for a server to begin answering.
const BEGIN: Duration = Duration::from_secs(60);

/// A request that left this computer, or tried to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    /// The address asked.
    pub url: String,
    /// HTTP status (0: no answer).
    pub status: u16,
    /// Until the answer began.
    pub ms: u32,
}

/// Told of every request that leaves this computer.
pub type OnSent = Arc<dyn Fn(&Sent) + Send + Sync>;

/// A client for one or more servers.
pub struct Client {
    on_sent: Option<OnSent>,
    pool: Pool<hyper_rustls::HttpsConnector<HttpConnector>, Full<Bytes>>,
}

impl Default for Client {
    fn default() -> Self {
        let https = hyper_rustls::HttpsConnectorBuilder::new()
            .with_webpki_roots()
            .https_or_http()
            .enable_http1()
            .build();
        Self {
            on_sent: None,
            pool: Pool::builder(TokioExecutor::new()).build(https),
        }
    }
}

/// An answer whose body is read piece by piece.
pub struct Response {
    /// HTTP status.
    pub status: u16,
    body: Incoming,
}

impl Response {
    /// The next piece of the body; `None` at its end.
    ///
    /// # Errors
    /// The connection broke.
    pub async fn next(&mut self) -> Result<Option<Bytes>, String> {
        loop {
            match self.body.frame().await {
                None => return Ok(None),
                Some(Err(e)) => return Err(e.to_string()),
                Some(Ok(f)) => {
                    if let Ok(d) = f.into_data() {
                        return Ok(Some(d));
                    }
                }
            }
        }
    }

    /// The whole body as text.
    pub async fn text(mut self) -> String {
        let mut all = Vec::new();
        while let Ok(Some(b)) = self.next().await {
            all.extend_from_slice(&b);
        }
        String::from_utf8_lossy(&all).into_owned()
    }
}

impl Client {
    /// A client that reports every request to another computer.
    #[must_use]
    pub fn reporting(on_sent: OnSent) -> Self {
        Self {
            on_sent: Some(on_sent),
            ..Self::default()
        }
    }

    /// Send a request.
    ///
    /// # Errors
    /// The address is wrong, the server cannot be reached or did not begin to answer in time.
    pub async fn send(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, String)],
        body: Option<Vec<u8>>,
    ) -> Result<Response, String> {
        let mut b = hyper::Request::builder()
            .method(method)
            .uri(url)
            .header("user-agent", CLIENT_NAME)
            .header("accept", "application/json, text/event-stream");
        if body.is_some() {
            b = b.header("content-type", "application/json");
        }
        for (k, v) in headers {
            b = b.header(*k, v);
        }
        let req = b
            .body(Full::new(Bytes::from(body.unwrap_or_default())))
            .map_err(|e| e.to_string())?;
        let t0 = Instant::now();
        let res = match tokio::time::timeout(BEGIN, self.pool.request(req)).await {
            Ok(r) => r.map_err(|e| e.to_string()),
            Err(_) => Err("the server did not answer in time".to_string()),
        };
        if let Some(f) = &self.on_sent
            && !crate::on_this_computer(url)
        {
            f(&Sent {
                url: url.to_string(),
                status: res.as_ref().map_or(0, |r| r.status().as_u16()),
                ms: u32::try_from(t0.elapsed().as_millis()).unwrap_or(u32::MAX),
            });
        }
        let res = res?;
        Ok(Response {
            status: res.status().as_u16(),
            body: res.into_body(),
        })
    }
}
