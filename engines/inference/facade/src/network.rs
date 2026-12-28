//! Telling the network log of a request (docs/design/network-log-2026-12-22.md).

use ep_bus::{Bus, Clock, SystemClock};
use ep_inference_contract::events;
use serde_json::json;

/// What a request was for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestPurpose {
    /// A model on another computer.
    Model,
    /// A file the person asked for.
    Download,
    /// A new version of the app: the list of versions, or the package.
    Update,
}

/// An address without its query, fragment, user and password, and its host.
fn bare(url: &str) -> (String, String) {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let (scheme, rest) = path.split_once("://").unwrap_or(("", path));
    let (authority, tail) = rest.find('/').map_or((rest, ""), |i| rest.split_at(i));
    let host = authority.rsplit('@').next().unwrap_or_default();
    let shown = if scheme.is_empty() {
        format!("{host}{tail}")
    } else {
        format!("{scheme}://{host}{tail}")
    };
    (shown, host.to_string())
}

/// Report a request that left this computer, or tried to (`status` 0: no answer).
pub fn report_request(bus: &Bus, purpose: RequestPurpose, url: &str, status: u16, ms: u32) {
    let (url, name) = bare(url);
    let purpose = match purpose {
        RequestPurpose::Model => "model",
        RequestPurpose::Download => "download",
        RequestPurpose::Update => "update",
    };
    bus.events().publish(
        events::NETWORK_REQUEST,
        json!({ "purpose": purpose, "name": name, "url": url, "status": status, "ms": ms }),
        SystemClock.now_ms(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_kept_without_what_could_be_a_secret() {
        assert_eq!(
            bare("https://me:pw@api.example.com:8443/v1/models?key=secret#x"),
            (
                "https://api.example.com:8443/v1/models".into(),
                "api.example.com:8443".into()
            )
        );
        assert_eq!(
            bare("https://example.org?key=secret"),
            ("https://example.org".into(), "example.org".into())
        );
        assert_eq!(
            bare("https://example.org/a@b/c.pdf"),
            ("https://example.org/a@b/c.pdf".into(), "example.org".into())
        );
    }
}
