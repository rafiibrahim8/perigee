use std::net::{Ipv4Addr, Ipv6Addr};

const LONGEST_HOSTNAME: usize = 253;
const LONGEST_LABEL: usize = 63;
const LONGEST_PORT: usize = 5;

/// Joins a host and port, adding the brackets that IPv6 hosts need.
pub fn format_endpoint(host: &str, port: u16) -> String {
    let bare_host = host
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(host);
    let (address, _zone) = bare_host.split_once('%').unwrap_or((bare_host, ""));
    if address.parse::<Ipv6Addr>().is_ok() {
        format!("[{bare_host}]:{port}")
    } else {
        format!("{bare_host}:{port}")
    }
}

/// Accepts `host:port`, where an IPv6 host is written in brackets.
pub fn is_endpoint(text: &str) -> bool {
    text.rsplit_once(':').is_some_and(|(host, port)| {
        port.len() <= LONGEST_PORT && parse_port(port).is_some() && is_host(host)
    })
}

pub(crate) fn parse_port(text: &str) -> Option<u16> {
    let only_digits = text.bytes().all(|byte| byte.is_ascii_digit());
    let port = text.parse().ok().filter(|port| *port != 0);
    port.filter(|_| only_digits)
}

fn is_host(host: &str) -> bool {
    if let Some(bracketed) = host.strip_prefix('[') {
        let address = bracketed.strip_suffix(']');
        return address.is_some_and(|address| address.parse::<Ipv6Addr>().is_ok());
    }
    let looks_like_ipv4 = host
        .bytes()
        .all(|byte| byte.is_ascii_digit() || byte == b'.');
    if looks_like_ipv4 {
        host.parse::<Ipv4Addr>().is_ok()
    } else {
        is_hostname(host)
    }
}

fn is_hostname(host: &str) -> bool {
    let name = host.strip_suffix('.').unwrap_or(host);
    name.len() <= LONGEST_HOSTNAME && name.split('.').all(is_hostname_label)
}

fn is_hostname_label(label: &str) -> bool {
    let has_valid_length = (1..=LONGEST_LABEL).contains(&label.len());
    let has_valid_characters = label
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    has_valid_length && has_valid_characters && !label.starts_with('-') && !label.ends_with('-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ipv6_hosts_get_brackets() {
        for (host, expected) in [
            ("203.0.113.10", "203.0.113.10:51820"),
            ("vpn.example.com", "vpn.example.com:51820"),
            ("2001:db8::1", "[2001:db8::1]:51820"),
            ("[2001:db8::1]", "[2001:db8::1]:51820"),
            ("fe80::1%eth0", "[fe80::1%eth0]:51820"),
        ] {
            assert_eq!(format_endpoint(host, 51820), expected);
        }
    }
}
