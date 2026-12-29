//! The network: HTTPS GET with a generic client name and no personal details.

use std::time::{Duration, SystemTime};

use futures::future::BoxFuture;
use http_body_util::{BodyExt, Empty};
use hyper::body::Bytes;
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;

use crate::client::{Fetch, Reply};

/// What every request says it comes from (no contact details unless the person adds them).
pub const CLIENT_NAME: &str = "QuodPaper/0.1";

/// Most bytes read of one answer (a large PDF).
const MOST: usize = 200 << 20;

/// How often one answer may send on to another address: open archives do so four times and more.
const HOPS: u8 = 10;

/// HTTPS to the scholarly sources.
pub struct Http {
    client: Client<hyper_rustls::HttpsConnector<HttpConnector>, Empty<Bytes>>,
    agent: String,
}

impl Http {
    /// A client; `contact` (an address the person chose to give) is added to the client name.
    #[must_use]
    pub fn new(contact: Option<&str>) -> Self {
        let https = hyper_rustls::HttpsConnectorBuilder::new()
            .with_webpki_roots()
            .https_or_http()
            .enable_http1()
            .build();
        let agent = contact.map_or_else(
            || CLIENT_NAME.to_string(),
            |c| format!("{CLIENT_NAME} (mailto:{c})"),
        );
        Self {
            client: Client::builder(TokioExecutor::new()).build(https),
            agent,
        }
    }

    async fn fetch(&self, url: &str, hops: u8) -> Result<Reply, String> {
        let req = hyper::Request::get(url)
            .header("user-agent", &self.agent)
            .header(
                "accept",
                "application/json, application/atom+xml;q=0.9, */*;q=0.5",
            )
            .body(Empty::<Bytes>::new())
            .map_err(|e| e.to_string())?;
        let res = self.client.request(req).await.map_err(|e| e.to_string())?;
        let status = res.status().as_u16();
        if (300..400).contains(&status) && hops < HOPS {
            let to = res
                .headers()
                .get("location")
                .and_then(|l| l.to_str().ok())
                .map(str::to_string);
            if let Some(to) = to {
                let next = ep_text::webpage::absolute(&to, url)
                    .ok_or_else(|| format!("sent on to {to}, which is no web address"))?;
                return Box::pin(self.fetch(&next, hops + 1)).await;
            }
        }
        let retry_after = res
            .headers()
            .get("retry-after")
            .and_then(|l| wait_of(l.to_str().ok()?, SystemTime::now()));
        let body = http_body_util::Limited::new(res.into_body(), MOST)
            .collect()
            .await
            .map_err(|e| e.to_string())?
            .to_bytes();
        Ok(Reply {
            status,
            body: body.to_vec(),
            retry_after,
        })
    }
}

/// `Retry-After`: in seconds, or a date ("Wed, 21 Oct 2015 07:28:00 GMT"); a date gone by is no wait.
fn wait_of(said: &str, now: SystemTime) -> Option<Duration> {
    if let Ok(seconds) = said.trim().parse() {
        return Some(Duration::from_secs(seconds));
    }
    let mut words = said.split_whitespace().skip(1);
    let day: u64 = words.next()?.parse().ok()?;
    let month = words.next()?;
    let names = [
        "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec", "Jan", "Feb",
    ];
    let month = u64::try_from(names.iter().position(|n| *n == month)?).ok()?;
    let year: u64 = words.next()?.parse().ok()?;
    let mut clock = words.next()?.split(':').map(str::parse::<u64>);
    let mut part = || clock.next()?.ok();
    let (hours, minutes, seconds) = (part()?, part()?, part()?);
    if hours > 23 || minutes > 59 || seconds > 60 {
        return None;
    }
    if words.next() != Some("GMT") || !(1..=31).contains(&day) || !(1970..=9999).contains(&year) {
        return None;
    }
    // Days since 1970, with years that begin in March, so a leap day is the last of its year.
    let year = if month >= 10 { year - 1 } else { year };
    let days = year * 365 + year / 4 - year / 100 + year / 400 + (month * 153 + 2) / 5 + day;
    let days = days.checked_sub(719_469)?;
    let at = SystemTime::UNIX_EPOCH
        + Duration::from_secs(days * 86_400 + hours * 3600 + minutes * 60 + seconds);
    Some(at.duration_since(now).unwrap_or_default())
}

impl Fetch for Http {
    fn get<'a>(&'a self, url: &'a str) -> BoxFuture<'a, Result<Reply, String>> {
        Box::pin(self.fetch(url, 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wait_is_said_in_seconds_or_as_a_date() {
        let at = |s| SystemTime::UNIX_EPOCH + Duration::from_secs(s);
        let seconds = |n| Some(Duration::from_secs(n));
        assert_eq!(wait_of(" 30 ", at(0)), seconds(30));
        let date = "Wed, 21 Oct 2015 07:28:00 GMT";
        assert_eq!(wait_of(date, at(1_445_412_480 - 90)), seconds(90));
        assert_eq!(wait_of(date, at(1_445_412_480 + 90)), seconds(0));
        // The day after a leap day, and the first day there is.
        let date = "Fri, 01 Mar 2024 00:00:00 GMT";
        assert_eq!(wait_of(date, at(1_709_251_200 - 5)), seconds(5));
        assert_eq!(wait_of("Thu, 01 Jan 1970 00:00:07 GMT", at(0)), seconds(7));
        for odd in ["soon", "", "Wed, 21 Okt 2015 07:28:00 GMT", "-3"] {
            assert_eq!(wait_of(odd, at(0)), None, "{odd}");
        }
    }
}
