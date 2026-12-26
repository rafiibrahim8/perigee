//! Who is asking, and under which address they know this panel. Proxies tell
//! this in headers that anyone can write, so only trusted ones are believed.

use std::net::{IpAddr, SocketAddr};

use axum::http::{HeaderMap, HeaderName, HeaderValue, header, uri::Authority};
use perigee_core::address::{Address, Subnet};

const FORWARDED_FOR: HeaderName = HeaderName::from_static("x-forwarded-for");
const FORWARDED_HOST: HeaderName = HeaderName::from_static("x-forwarded-host");
const FORWARDED_PROTO: HeaderName = HeaderName::from_static("x-forwarded-proto");
const FETCH_SITE: HeaderName = HeaderName::from_static("sec-fetch-site");

/// The address in the visitor's browser, without a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub is_https: bool,
    pub host: String,
}

impl Site {
    pub fn origin(&self) -> String {
        let scheme = if self.is_https { "https" } else { "http" };
        format!("{scheme}://{}", self.host)
    }
}

pub struct Proxies<'a>(pub &'a [Subnet]);

impl Proxies<'_> {
    /// Every proxy appends whom it talked to. The last entry that no trusted
    /// proxy wrote about itself is therefore the first one that can be a lie.
    pub fn visitor(&self, peer: IpAddr, headers: &HeaderMap) -> IpAddr {
        let peer = peer.to_canonical();
        if !self.trusts(peer) {
            return peer;
        }
        let entries: Vec<&str> = headers
            .get_all(FORWARDED_FOR)
            .iter()
            .flat_map(|value| value.to_str().unwrap_or_default().split(','))
            .collect();
        let mut visitor = peer;
        for entry in entries.into_iter().rev() {
            let Some(address) = parse_address(entry.trim()) else {
                break;
            };
            visitor = address;
            if !self.trusts(address) {
                break;
            }
        }
        visitor
    }

    /// `is_https` is what the settings say, for proxies that do not say it.
    pub fn site(&self, peer: IpAddr, headers: &HeaderMap, is_https: bool) -> Site {
        let is_trusted = self.trusts(peer.to_canonical());
        let forwarded = |name| first_entry(headers, name).filter(|_| is_trusted);
        let host = forwarded(FORWARDED_HOST)
            .and_then(valid_host)
            .or_else(|| first_entry(headers, header::HOST).and_then(valid_host));
        let host = host.unwrap_or_else(|| "localhost".to_owned());
        let is_https = match forwarded(FORWARDED_PROTO) {
            Some("https") => true,
            Some("http") => false,
            // Whoever comes through SSH does so without the proxy.
            _ => is_https && !is_this_computer(&host),
        };
        Site { is_https, host }
    }

    /// Whether someone nobody told us about claims to be a proxy.
    pub fn is_unknown(&self, peer: IpAddr, headers: &HeaderMap) -> bool {
        headers.contains_key(FORWARDED_FOR) && !self.trusts(peer.to_canonical())
    }

    pub fn trusts(&self, address: IpAddr) -> bool {
        let address: Option<Address> = address.to_string().parse().ok();
        address.is_some_and(|address| self.0.iter().any(|proxy| proxy.contains(address)))
    }
}

/// Browsers send cookies along even when another website makes the request, so
/// a cookie alone does not prove that the visitor wanted this.
pub fn comes_from_this_site(headers: &HeaderMap, site: &Site, is_strict: bool) -> bool {
    let fetch_site = headers.get(FETCH_SITE).map(HeaderValue::as_bytes);
    if fetch_site.is_some_and(|from| from != b"same-origin" && from != b"none") {
        return false;
    }
    let origin = headers.get(header::ORIGIN).map(HeaderValue::as_bytes);
    if is_strict {
        let referer = headers.get(header::REFERER);
        let referer = referer.and_then(|value| origin_of(value.to_str().ok()?));
        let source = origin.or(referer.as_ref().map(String::as_bytes));
        return source == Some(site.origin().as_bytes());
    }
    // A proxy that is not configured may hide the scheme and the host. The
    // browser's own judgement does not depend on them.
    let Some(origin) = origin.filter(|_| fetch_site.is_none()) else {
        return true;
    };
    let host = origin
        .strip_prefix(b"https://")
        .or_else(|| origin.strip_prefix(b"http://"));
    host == Some(site.host.as_bytes())
}

fn origin_of(address: &str) -> Option<String> {
    let (scheme, rest) = address.split_once("://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    Some(format!("{scheme}://{host}"))
}

fn first_entry(headers: &HeaderMap, name: HeaderName) -> Option<&str> {
    let value = headers.get(name)?.to_str().ok()?;
    value.split(',').next().map(str::trim)
}

fn valid_host(host: &str) -> Option<String> {
    let authority: Authority = host.parse().ok()?;
    (!authority.as_str().contains('@')).then(|| authority.as_str().to_ascii_lowercase())
}

fn is_this_computer(host: &str) -> bool {
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    ["localhost", "127.0.0.1", "[::1]"].contains(&name)
}

fn parse_address(entry: &str) -> Option<IpAddr> {
    let address = entry.parse::<IpAddr>().or_else(|_| {
        let with_port = entry.parse::<SocketAddr>();
        with_port.map(|address| address.ip())
    });
    address.ok().map(|address| address.to_canonical())
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    const PROXY: &str = "172.18.0.2";

    fn headers(entries: &[(&'static str, &str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in entries {
            headers.append(*name, HeaderValue::from_str(value).unwrap());
        }
        headers
    }

    fn proxies() -> [Subnet; 2] {
        ["172.18.0.0/16", "10.0.0.0/8"].map(|text| text.parse().unwrap())
    }

    fn visitor(peer: &str, forwarded_for: &[&str]) -> String {
        let entries: Vec<_> = forwarded_for
            .iter()
            .map(|value| ("x-forwarded-for", *value))
            .collect();
        let visitor = Proxies(&proxies()).visitor(peer.parse().unwrap(), &headers(&entries));
        visitor.to_string()
    }

    #[test]
    fn only_trusted_proxies_name_the_visitor() {
        assert_eq!(visitor("192.0.2.9", &["198.51.100.1"]), "192.0.2.9");
        assert_eq!(visitor(PROXY, &["198.51.100.1"]), "198.51.100.1");
        assert_eq!(
            visitor("::ffff:172.18.0.2", &["2001:db8::1"]),
            "2001:db8::1"
        );
        assert_eq!(visitor(PROXY, &[]), PROXY);
    }

    #[test]
    fn visitors_cannot_pretend_to_have_another_address() {
        let real = "198.51.100.7";
        for forged in ["127.0.0.1", "10.0.0.1", "nonsense", ""] {
            assert_eq!(visitor(PROXY, &[&format!("{forged}, {real}")]), real);
            assert_eq!(visitor(PROXY, &[forged, real]), real);
            let two_proxies = format!("{forged}, {real}:4711, 10.0.0.5");
            assert_eq!(visitor(PROXY, &[&two_proxies]), real);
        }
        assert_eq!(visitor(PROXY, &["nonsense"]), PROXY);
    }

    #[test]
    fn only_trusted_proxies_name_the_site() {
        let headers = headers(&[
            ("host", "Panel.example.test:51821"),
            ("x-forwarded-host", "public.example.test"),
            ("x-forwarded-proto", "https"),
        ]);
        let site = |peer: &str| {
            let site = Proxies(&proxies()).site(peer.parse().unwrap(), &headers, false);
            site.origin()
        };
        assert_eq!(site("192.0.2.9"), "http://panel.example.test:51821");
        assert_eq!(site(PROXY), "https://public.example.test");
    }

    #[test]
    fn only_this_computer_itself_is_reached_without_https() {
        let origin = |host, proto: &[_]| {
            let entries = [&[("host", host)], proto].concat();
            let proxies = proxies();
            let site = Proxies(&proxies).site(PROXY.parse().unwrap(), &headers(&entries), true);
            site.origin()
        };
        for host in ["localhost:51821", "127.0.0.1:51821", "[::1]:51821"] {
            assert_eq!(origin(host, &[]), format!("http://{host}"));
        }
        for host in ["localhost.example.test", "127.0.0.1.example.test:443"] {
            assert_eq!(origin(host, &[]), format!("https://{host}"));
        }
        let through_proxy = origin("localhost", &[("x-forwarded-proto", "https")]);
        assert_eq!(through_proxy, "https://localhost");
    }

    #[test]
    fn unusable_hosts_are_not_repeated() {
        for host in ["", "a b", "user@evil.example", "evil.example/path"] {
            let site = Proxies(&[]).site(PROXY.parse().unwrap(), &headers(&[("host", host)]), true);
            assert_eq!(site.host, "localhost", "{host}");
        }
    }

    fn is_accepted(entries: &[(&'static str, &str)], is_strict: bool) -> bool {
        let site = Site {
            is_https: true,
            host: "panel.example.test".to_owned(),
        };
        comes_from_this_site(&headers(entries), &site, is_strict)
    }

    #[test]
    fn requests_from_other_websites_are_refused() {
        for is_strict in [false, true] {
            for entries in [
                [
                    ("sec-fetch-site", "cross-site"),
                    ("origin", "https://panel.example.test"),
                ],
                [
                    ("sec-fetch-site", "same-site"),
                    ("origin", "https://panel.example.test"),
                ],
            ] {
                assert!(!is_accepted(&entries, is_strict), "{entries:?}");
            }
            for origin in [
                "",
                "null",
                "https://attacker.example",
                "https://panel.example.test.attacker.example",
                "https://panel.example.test:8443",
                "ftp://panel.example.test",
            ] {
                assert!(!is_accepted(&[("origin", origin)], is_strict), "{origin}");
            }
        }
    }

    #[test]
    fn requests_from_this_site_are_accepted() {
        let origin = ("origin", "https://panel.example.test");
        for is_strict in [false, true] {
            assert!(is_accepted(&[origin], is_strict));
            assert!(is_accepted(
                &[("sec-fetch-site", "same-origin"), origin],
                is_strict
            ));
        }
    }

    #[test]
    fn without_a_configured_proxy_scripts_and_unknown_proxies_still_work() {
        assert!(is_accepted(&[], false));
        assert!(is_accepted(
            &[("origin", "http://panel.example.test")],
            false
        ));
        let behind_proxy = [
            ("sec-fetch-site", "same-origin"),
            ("origin", "https://public.example"),
        ];
        assert!(is_accepted(&behind_proxy, false));
    }

    #[test]
    fn with_a_configured_proxy_the_exact_origin_is_required() {
        assert!(!is_accepted(&[], true));
        assert!(!is_accepted(
            &[("origin", "http://panel.example.test")],
            true
        ));
        assert!(!is_accepted(&[("sec-fetch-site", "same-origin")], true));
        assert!(is_accepted(
            &[("referer", "https://panel.example.test/a?b")],
            true
        ));
        let forged = "https://panel.example.test@attacker.example/";
        assert!(!is_accepted(&[("referer", forged)], true));
        let empty_origin = [("origin", ""), ("referer", "https://panel.example.test/")];
        assert!(!is_accepted(&empty_origin, true));
    }
}
