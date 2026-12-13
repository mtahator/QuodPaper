//! HTTPS (and plain HTTP to this computer) with a streamed answer.

use std::time::Duration;

use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper_util::client::legacy::Client as Pool;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;

/// What every request says it comes from.
pub const CLIENT_NAME: &str = "QuodPaper/0.1";
/// Longest wait for a server to begin answering.
const BEGIN: Duration = Duration::from_secs(60);

/// A client for one or more servers.
pub struct Client {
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
        let res = tokio::time::timeout(BEGIN, self.pool.request(req))
            .await
            .map_err(|_| "the server did not answer in time".to_string())?
            .map_err(|e| e.to_string())?;
        Ok(Response {
            status: res.status().as_u16(),
            body: res.into_body(),
        })
    }
}
