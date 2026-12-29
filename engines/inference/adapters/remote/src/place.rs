//! Where a server is: this computer, the home network, or the internet (docs/design/home-server.md).
//!
//! An address is judged as an IP address, never by how its text begins: `127.example.com` is a name
//! on the internet. A name is at home only while it leads to a home address, and the address that
//! was looked at is the one connected to.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

/// Where a server is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// This computer.
    Here,
    /// Another computer of the same private network.
    Home,
    /// 100.64.0.0/10: an overlay network such as Tailscale's, or the network of an internet provider.
    Overlay,
    /// Anywhere else.
    Internet,
}

/// What a name on the home network ends with.
const HOME_NAMES: [&str; 3] = [".local", ".lan", ".home.arpa"];

/// Where an IP address is.
#[must_use]
pub fn place_of_ip(ip: IpAddr) -> Place {
    match ip {
        IpAddr::V4(a) => place_of_v4(a),
        IpAddr::V6(a) => place_of_v6(a),
    }
}

fn place_of_v4(a: Ipv4Addr) -> Place {
    if a.is_loopback() {
        Place::Here
    } else if a.is_private() || a.is_link_local() {
        Place::Home
    } else if a.octets()[0] == 100 && (64..128).contains(&a.octets()[1]) {
        Place::Overlay
    } else {
        Place::Internet
    }
}

fn place_of_v6(a: Ipv6Addr) -> Place {
    if let Some(v4) = a.to_ipv4_mapped() {
        return place_of_v4(v4);
    }
    let s = a.segments();
    if a.is_loopback() {
        Place::Here
    } else if s[..3] == [0xfd7a, 0x115c, 0xa1e0] {
        // Tailscale's own part of the private addresses.
        Place::Overlay
    } else if s[0] & 0xfe00 == 0xfc00 || s[0] & 0xffc0 == 0xfe80 {
        Place::Home
    } else {
        Place::Internet
    }
}

/// The parts of an address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parts {
    /// `https`, not plain `http`.
    pub secure: bool,
    /// The host in small letters, an IPv6 address without its brackets.
    pub host: String,
    /// The port, when one is written.
    pub port: Option<u16>,
    /// What follows, without a trailing `/`: empty or `/v1`.
    pub path: String,
}

impl Parts {
    /// The host as an IP address, when it is one.
    #[must_use]
    pub fn ip(&self) -> Option<IpAddr> {
        self.host.parse().ok()
    }

    /// The port that is connected to.
    #[must_use]
    pub fn port_used(&self) -> u16 {
        self.port.unwrap_or(if self.secure { 443 } else { 80 })
    }

    /// Host and port as in an address.
    #[must_use]
    pub fn authority(&self) -> String {
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        self.port.map_or(host.clone(), |p| format!("{host}:{p}"))
    }

    /// The whole address.
    #[must_use]
    pub fn address(&self) -> String {
        let scheme = if self.secure { "https" } else { "http" };
        format!("{scheme}://{}{}", self.authority(), self.path)
    }

    /// Where it is, as far as its text says. A home name still has to lead to a home address.
    #[must_use]
    pub fn place(&self) -> Place {
        if let Some(ip) = self.ip() {
            return place_of_ip(ip);
        }
        if self.host == "localhost" {
            return Place::Here;
        }
        // A number is another way to write an IP address, which the system would understand.
        let last = self.host.rsplit('.').next().unwrap_or_default();
        let number = last.starts_with(|c: char| c.is_ascii_digit());
        let one_word = !self.host.contains('.');
        if !number && (one_word || HOME_NAMES.iter().any(|n| self.host.ends_with(n))) {
            Place::Home
        } else {
            Place::Internet
        }
    }
}

const NOT_AN_ADDRESS: &str = "this is not a server address";

/// Read `http(s)://host[:port][/path]`. A user name, a query and anything a browser and this app
/// could read in two ways are refused.
///
/// # Errors
/// Not such an address.
pub fn parts(address: &str) -> Result<Parts, String> {
    let a = address.trim();
    let (secure, rest) = if let Some(r) = a.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = a.strip_prefix("http://") {
        (false, r)
    } else {
        return Err("the address starts with https:// or http://".into());
    };
    let odd = |c: char| c.is_whitespace() || c.is_control() || "@\\?#%".contains(c);
    if rest.contains(odd) {
        return Err(NOT_AN_ADDRESS.into());
    }
    let (authority, path) = rest
        .find('/')
        .map_or((rest, ""), |i| (&rest[..i], &rest[i..]));
    let (host, port) = if let Some(v6) = authority.strip_prefix('[') {
        let (host, after) = v6.split_once(']').ok_or(NOT_AN_ADDRESS)?;
        host.parse::<Ipv6Addr>().map_err(|_| NOT_AN_ADDRESS)?;
        match after.strip_prefix(':') {
            Some(p) => (host, Some(p)),
            None if after.is_empty() => (host, None),
            None => return Err(NOT_AN_ADDRESS.into()),
        }
    } else {
        match authority.split_once(':') {
            Some((_, p)) if p.contains(':') => return Err(NOT_AN_ADDRESS.into()),
            Some((h, p)) => (h, Some(p)),
            None => (authority, None),
        }
    };
    let port = port
        .map(|p| {
            let digits = !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
            p.parse::<u16>()
                .ok()
                .filter(|n| digits && *n > 0)
                .ok_or("a port is a number from 1 to 65535")
        })
        .transpose()?;
    let v6 = authority.starts_with('[');
    let named = |c: char| c.is_alphanumeric() || "-._".contains(c);
    if host.is_empty() || (!v6 && !host.chars().all(named)) || host.starts_with('.') {
        return Err(NOT_AN_ADDRESS.into());
    }
    Ok(Parts {
        secure,
        host: host.to_lowercase(),
        port,
        path: path.trim_end_matches('/').to_string(),
    })
}

/// What the person wrote for a server at home: a whole address, or only `192.168.1.20`,
/// `gpu-box:5000`, `fd00::5` or `[fd00::5]:5000/v1`.
///
/// # Errors
/// It is no address, or one on the internet.
pub fn home_address(written: &str) -> Result<Parts, String> {
    let w = written.trim();
    let p = if w.contains("://") {
        parts(w)?
    } else if w.parse::<Ipv6Addr>().is_ok() {
        parts(&format!("http://[{w}]"))?
    } else {
        parts(&format!("http://{w}"))?
    };
    if p.place() == Place::Internet {
        return Err("this address is not on the home network".into());
    }
    Ok(p)
}

/// Where the server of an address is.
#[must_use]
pub fn place(address: &str) -> Place {
    parts(address).map_or(Place::Internet, |p| p.place())
}

/// The addresses of a server here or at home, to connect to now: a name that leads anywhere else
/// is not followed.
///
/// # Errors
/// The name leads nowhere, or out of the home network.
pub async fn addresses(p: &Parts) -> Result<Vec<SocketAddr>, String> {
    let port = p.port_used();
    if let Some(ip) = p.ip() {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    let found = tokio::net::lookup_host((p.host.as_str(), port))
        .await
        .map_err(|e| format!("the name {} was not found (dns): {e}", p.host))?;
    let here = p.place() == Place::Here;
    chosen(found, here).ok_or_else(|| {
        format!(
            "the name {} does not lead to a computer on the home network (dns)",
            p.host
        )
    })
}

/// Of the addresses a name led to, those on this computer (`here`) or at home; none if there is none.
fn chosen(found: impl Iterator<Item = SocketAddr>, here: bool) -> Option<Vec<SocketAddr>> {
    let near = |a: &SocketAddr| match place_of_ip(a.ip()) {
        Place::Here => here,
        Place::Home | Place::Overlay => !here,
        Place::Internet => false,
    };
    let near: Vec<SocketAddr> = found.filter(near).collect();
    (!near.is_empty()).then_some(near)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_judged_by_the_ip_address() {
        for (address, is) in [
            ("http://localhost:11434", Place::Here),
            ("http://127.0.0.1:8080/v1", Place::Here),
            ("http://127.9.9.9", Place::Here),
            ("http://[::1]:1234", Place::Here),
            ("http://[::ffff:127.0.0.1]", Place::Here),
            ("http://10.0.0.7", Place::Home),
            ("http://172.16.0.1", Place::Home),
            ("http://172.31.255.1", Place::Home),
            ("http://192.168.1.20:11434", Place::Home),
            ("http://169.254.3.4", Place::Home),
            ("http://[fd00::5]:5000", Place::Home),
            ("http://[fe80::1]", Place::Home),
            ("http://[::ffff:192.168.1.5]", Place::Home),
            ("http://gpu-box", Place::Home),
            ("http://Home-PC.local:1234", Place::Home),
            ("http://nas.lan", Place::Home),
            ("http://nas.home.arpa", Place::Home),
            ("http://100.64.0.1", Place::Overlay),
            ("http://100.127.255.9", Place::Overlay),
            ("http://[fd7a:115c:a1e0::1]", Place::Overlay),
            // Names that look like home, and addresses just outside of it.
            ("http://127.example.com", Place::Internet),
            ("http://127.0.0.1.example.com", Place::Internet),
            ("http://192.168.1.5.example.com", Place::Internet),
            ("http://localhost.example.org", Place::Internet),
            ("http://local", Place::Home),
            ("http://nas.local.example.org", Place::Internet),
            ("http://172.32.0.1", Place::Internet),
            ("http://172.15.0.1", Place::Internet),
            ("http://100.63.0.1", Place::Internet),
            ("http://100.128.0.1", Place::Internet),
            ("http://192.169.1.1", Place::Internet),
            ("http://11.0.0.1", Place::Internet),
            ("http://0.0.0.0:11434", Place::Internet),
            ("http://[2001:db8::1]", Place::Internet),
            ("http://[::ffff:8.8.8.8]", Place::Internet),
            // Other ways to write an IP address.
            ("http://2130706433", Place::Internet),
            ("http://0x7f000001", Place::Internet),
            ("http://127.1", Place::Internet),
            ("http://192.168.1", Place::Internet),
        ] {
            assert_eq!(place(address), is, "{address}");
        }
    }

    #[test]
    fn an_address_that_can_be_read_in_two_ways_is_none() {
        for a in [
            "http://localhost@example.com",
            "http://127.0.0.1:80@example.com/",
            "http://example.com#@localhost",
            "http://localhost\\.example.com",
            "http://local%68ost",
            "http://localhost?x",
            "http://[::1",
            "http://[::1]x",
            "http://[localhost]",
            "http://fd00::5",
            "http://a:b:c",
            "http://host:0",
            "http://host:65536",
            "http://host:+80",
            "http://host:",
            "http://.local",
            "http://a b",
            "ftp://localhost",
            "http://",
        ] {
            assert!(parts(a).is_err(), "{a}");
            assert_eq!(place(a), Place::Internet, "{a}");
        }
    }

    #[test]
    fn a_home_address_is_taken_as_it_is_written() {
        let read = |w: &str| home_address(w).map(|p| (p.address(), p.port, p.path));
        let is = |w: &str, address: &str, port: Option<u16>, path: &str| {
            assert_eq!(
                read(w).unwrap(),
                (address.to_string(), port, path.to_string()),
                "{w}"
            );
        };
        is("192.168.1.20", "http://192.168.1.20", None, "");
        is(
            " 192.168.1.20:5000 ",
            "http://192.168.1.20:5000",
            Some(5000),
            "",
        );
        is(
            "http://192.168.1.20:5000/v1/",
            "http://192.168.1.20:5000/v1",
            Some(5000),
            "/v1",
        );
        is("gpu-box/llm/v1", "http://gpu-box/llm/v1", None, "/llm/v1");
        is("fd00::5", "http://[fd00::5]", None, "");
        is("[fd00::5]:5000", "http://[fd00::5]:5000", Some(5000), "");
        is("https://nas.local", "https://nas.local", None, "");
        for w in [
            "8.8.8.8",
            "api.example.com",
            "192.168.1.5.example.com",
            "",
            "http://",
        ] {
            assert!(read(w).is_err(), "{w}");
        }
    }

    #[test]
    fn a_name_that_leads_out_of_the_home_is_not_followed() {
        let at = |ips: &[&str]| -> Vec<SocketAddr> {
            ips.iter()
                .map(|i| SocketAddr::new(i.parse().unwrap(), 80))
                .collect()
        };
        let pick = |ips: &[&str], here| chosen(at(ips).into_iter(), here);
        assert_eq!(pick(&["93.184.216.34"], false), None);
        assert_eq!(pick(&["127.0.0.1"], false), None);
        assert_eq!(pick(&["192.168.1.9"], true), None);
        assert_eq!(
            pick(&["93.184.216.34", "192.168.1.9"], false),
            Some(at(&["192.168.1.9"]))
        );
        assert_eq!(
            pick(&["::1", "127.0.0.1"], true),
            Some(at(&["::1", "127.0.0.1"]))
        );
    }
}
