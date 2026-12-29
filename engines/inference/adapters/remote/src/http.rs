//! HTTPS, and plain HTTP to this computer and the home network, with a streamed answer.
//!
//! Plain HTTP goes only to an address that was looked at: the name is looked up here, each address
//! is judged ([`crate::place`]), and that address is connected to. A server at home is asked nothing,
//! and gets no key, in a network the person did not trust. Redirects are never followed.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper_util::client::legacy::Client as Pool;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::{TokioExecutor, TokioIo};
use tokio::net::TcpStream;

use crate::place::{Parts, Place, addresses, parts, place_of_ip};

/// What every request says it comes from.
pub const CLIENT_NAME: &str = "QuodPaper/0.1";
/// Longest wait for a server to begin answering.
const BEGIN: Duration = Duration::from_secs(60);
/// The same for a computer at home and this one, which may load the model first.
const BEGIN_NEAR: Duration = Duration::from_mins(5);
/// Longest wait for a list or another short question.
const SHORT: Duration = Duration::from_secs(15);
/// Longest wait for a connection to a computer nearby.
const CONNECT_NEAR: Duration = Duration::from_secs(4);

/// What a refusal says when the network is not one the person trusted for this server.
pub const OTHER_NETWORK: &str = "this is another network than the one trusted for this server, so nothing was sent; to use it here, trust this network under Settings, AI model";

/// What tells one network from another: the hardware address of the next computer on the way to
/// this one, or something that holds until the app closes where the system says none. It is given
/// the address of the server and this computer's own address on the way there.
pub type NetworkMark = Arc<dyn Fn(IpAddr, IpAddr) -> String + Send + Sync>;

/// The networks in which a server at home may be asked.
#[derive(Clone, Copy, Debug)]
pub enum Trust<'a> {
    /// Those the person trusted before.
    Known(&'a [String]),
    /// The person says yes to this one now.
    Now,
}

/// One request.
pub struct Ask<'a> {
    /// Its method.
    pub method: &'a str,
    /// The address.
    pub url: &'a str,
    /// Headers beside the usual ones.
    pub headers: &'a [(&'a str, String)],
    /// The body.
    pub body: Option<Vec<u8>>,
    /// Where a server at home may be asked.
    pub trust: Trust<'a>,
}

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
    mark: Option<NetworkMark>,
    pool: Pool<hyper_rustls::HttpsConnector<HttpConnector>, Full<Bytes>>,
}

impl Default for Client {
    fn default() -> Self {
        let https = hyper_rustls::HttpsConnectorBuilder::new()
            .with_webpki_roots()
            .https_only()
            .enable_http1()
            .build();
        Self {
            on_sent: None,
            mark: None,
            pool: Pool::builder(TokioExecutor::new()).build(https),
        }
    }
}

/// An answer whose body is read piece by piece.
pub struct Response {
    /// HTTP status.
    pub status: u16,
    /// Seconds after which it may be asked again, when it says so (`retry-after`).
    pub wait: Option<u64>,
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

    /// Tell networks apart with `mark`. Without it no server at home is asked.
    #[must_use]
    pub fn telling_networks(mut self, mark: NetworkMark) -> Self {
        self.mark = Some(mark);
        self
    }

    /// Send a request.
    ///
    /// # Errors
    /// The address is wrong or not one for plain HTTP, the network is not a trusted one, the server
    /// cannot be reached or did not begin to answer in time.
    pub async fn send(&self, ask: Ask<'_>) -> Result<Response, String> {
        let t0 = Instant::now();
        // The app's own question may follow the address (`?limit=…`); an address itself has none.
        let to = parts(ask.url.split_once('?').map_or(ask.url, |(a, _)| a))?;
        let res = self.sent(&to, &ask).await;
        if let Some(f) = &self.on_sent
            && to.place() != Place::Here
        {
            f(&Sent {
                url: ask.url.to_string(),
                status: res.as_ref().map_or(0, |r| r.status),
                ms: u32::try_from(t0.elapsed().as_millis()).unwrap_or(u32::MAX),
            });
        }
        res
    }

    async fn sent(&self, to: &Parts, ask: &Ask<'_>) -> Result<Response, String> {
        let near = to.place() != Place::Internet;
        let mut b = hyper::Request::builder()
            .method(ask.method)
            .header("user-agent", CLIENT_NAME)
            .header("accept", "application/json, text/event-stream");
        if ask.body.is_some() {
            b = b.header("content-type", "application/json");
        }
        for (k, v) in ask.headers {
            b = b.header(*k, v);
        }
        b = if to.secure {
            b.uri(ask.url)
        } else {
            let path = if to.path.is_empty() { "/" } else { &to.path };
            let path = match ask.url.split_once('?') {
                Some((_, q)) => format!("{path}?{q}"),
                None => path.to_string(),
            };
            b.uri(path).header("host", to.authority())
        };
        let wait = match (&ask.body, near) {
            (None, true) => SHORT,
            (Some(_), true) => BEGIN_NEAR,
            _ => BEGIN,
        };
        let req = b
            .body(Full::new(Bytes::from(ask.body.clone().unwrap_or_default())))
            .map_err(|e| e.to_string())?;
        let late = || "the server did not answer in time".to_string();
        let res = if to.secure {
            tokio::time::timeout(wait, self.pool.request(req))
                .await
                .map_err(|_| late())?
                .map_err(|e| with_causes(&e))?
        } else {
            let (stream, _) = self.connect(to, ask.trust).await?;
            let (mut one, connection) =
                hyper::client::conn::http1::handshake::<_, Full<Bytes>>(TokioIo::new(stream))
                    .await
                    .map_err(|e| e.to_string())?;
            // It ends with the answer, or when the answer is no longer read.
            tokio::spawn(connection);
            tokio::time::timeout(wait, one.send_request(req))
                .await
                .map_err(|_| late())?
                .map_err(|e| with_causes(&e))?
        };
        Ok(Response {
            status: res.status().as_u16(),
            wait: res
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok()?.trim().parse().ok()),
            body: res.into_body(),
        })
    }

    /// The mark of the network in which this server at home is reached now; `None` for this
    /// computer. Nothing is sent.
    ///
    /// # Errors
    /// It cannot be reached.
    pub async fn network_of(&self, address: &str) -> Result<Option<String>, String> {
        Ok(self.connect(&parts(address)?, Trust::Now).await?.1)
    }

    /// Whether an address or name leads to an overlay network now, which asks for a yes of its own.
    ///
    /// # Errors
    /// The name leads nowhere.
    pub async fn is_overlay(address: &Parts) -> Result<bool, String> {
        let overlay = |a: &SocketAddr| place_of_ip(a.ip()) == Place::Overlay;
        Ok(addresses(address).await?.iter().all(overlay))
    }

    /// Connect over plain HTTP, and look at the network before anything is sent.
    async fn connect(
        &self,
        to: &Parts,
        trust: Trust<'_>,
    ) -> Result<(TcpStream, Option<String>), String> {
        if to.place() == Place::Internet {
            return Err(crate::NOT_SECURE.into());
        }
        let mut why = String::new();
        for a in addresses(to).await? {
            let stream = match tokio::time::timeout(CONNECT_NEAR, TcpStream::connect(a)).await {
                Ok(Ok(s)) => s,
                Ok(Err(e)) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
                    why = format!(
                        "connection refused: no program answers at {}",
                        to.authority()
                    );
                    continue;
                }
                Ok(Err(e)) => {
                    why = format!("cannot connect to {}: {e}", to.authority());
                    continue;
                }
                Err(_) => {
                    why = format!("cannot connect to {} in time", to.authority());
                    continue;
                }
            };
            let _ = stream.set_nodelay(true);
            if place_of_ip(a.ip()) == Place::Here {
                return Ok((stream, None));
            }
            let Some(mark) = self.mark.clone() else {
                return Err(OTHER_NETWORK.into());
            };
            // Asked after connecting: by then the system knows who is there.
            let own = stream.local_addr().map_err(|e| e.to_string())?.ip();
            let mark = if own == a.ip() {
                // An address of this very computer: nothing leaves it.
                "own".to_string()
            } else {
                tokio::task::spawn_blocking(move || mark(a.ip(), own))
                    .await
                    .map_err(|e| e.to_string())?
            };
            if let Trust::Known(known) = trust
                && !known.contains(&mark)
            {
                return Err(OTHER_NETWORK.into());
            }
            return Ok((stream, Some(mark)));
        }
        Err(why)
    }
}

/// An error with what caused it: the outer one only says that the connection failed.
fn with_causes(e: &dyn std::error::Error) -> String {
    let mut all = e.to_string();
    let mut cause = e.source();
    while let Some(c) = cause {
        all.push_str(": ");
        all.push_str(&c.to_string());
        cause = c.source();
    }
    all
}
