//! Address safety, layer 1 (research.md R2): which IP addresses and URLs may be contacted.
//!
//! Hand-written table because `Ipv4Addr::is_global` is unstable.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use url::{Host, Url};

use super::NetPolicy;
use crate::discovery::stream_url::MAX_URL_CHARS;

/// Why a URL may not be contacted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressError {
    /// Not http/https, no host, credentials, or too long.
    Invalid,
    /// Names or points at a local, private or otherwise non-public address.
    Blocked,
}

fn v4_in(ip: Ipv4Addr, net: [u8; 4], prefix: u32) -> bool {
    let mask = if prefix == 0 {
        0
    } else {
        u32::MAX << (32 - prefix)
    };
    (u32::from(ip) & mask) == (u32::from(Ipv4Addr::from(net)) & mask)
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    const BLOCKED: [([u8; 4], u32); 10] = [
        ([0, 0, 0, 0], 8),
        ([10, 0, 0, 0], 8),
        ([100, 64, 0, 0], 10),
        ([127, 0, 0, 0], 8),
        ([169, 254, 0, 0], 16),
        ([172, 16, 0, 0], 12),
        ([192, 0, 0, 0], 24),
        ([192, 168, 0, 0], 16),
        ([198, 18, 0, 0], 15),
        // Multicast, reserved and broadcast: 224.0.0.0 and above.
        ([224, 0, 0, 0], 3),
    ];
    !BLOCKED.iter().any(|&(net, prefix)| v4_in(ip, net, prefix))
}

/// The IPv4 address embedded in an IPv4-mapped (`::ffff:0:0/96`), IPv4-compatible
/// (`::/96`) or NAT64 (`64:ff9b::/96`) address.
fn embedded_v4(ip: Ipv6Addr) -> Option<Ipv4Addr> {
    let s = ip.segments();
    let tail = Ipv4Addr::new((s[6] >> 8) as u8, s[6] as u8, (s[7] >> 8) as u8, s[7] as u8);
    match s {
        [0, 0, 0, 0, 0, 0xffff, _, _] => Some(tail),
        [0x64, 0xff9b, 0, 0, 0, 0, _, _] => Some(tail),
        [0, 0, 0, 0, 0, 0, _, _] if !ip.is_unspecified() && !ip.is_loopback() => Some(tail),
        _ => None,
    }
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    if ip.is_unspecified() || ip.is_loopback() {
        return false;
    }
    if let Some(v4) = embedded_v4(ip) {
        return is_public_v4(v4);
    }
    let first = ip.segments()[0];
    let unique_local = (first & 0xfe00) == 0xfc00; // fc00::/7
    let link_local = (first & 0xffc0) == 0xfe80; // fe80::/10
    let multicast = (first & 0xff00) == 0xff00; // ff00::/8
    !(unique_local || link_local || multicast)
}

/// Whether `ip` is a public address (research.md R2 table).
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => is_public_v6(v6),
    }
}

fn is_loopback(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback(),
        IpAddr::V6(v6) => v6.is_loopback() || embedded_v4(v6).is_some_and(|v4| v4.is_loopback()),
    }
}

/// Whether `ip` may be contacted under `policy`. Only the test policy allows loopback.
pub fn allowed(ip: IpAddr, policy: &NetPolicy) -> bool {
    is_public(ip) || (policy.allow_loopback && is_loopback(ip))
}

/// `localhost` and `*.localhost` are refused by name, before any lookup.
pub fn is_local_name(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    host == "localhost" || host.ends_with(".localhost")
}

/// Check a URL before contacting it: the Phase 2 stream address rules, then the host.
/// IP-literal hosts are classified here, without DNS; names are checked again by the
/// filtering resolver when connecting.
pub fn check_url(url: &Url, policy: &NetPolicy) -> Result<(), AddressError> {
    if url.as_str().chars().count() > MAX_URL_CHARS
        || !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(AddressError::Invalid);
    }
    match url.host() {
        None => Err(AddressError::Invalid),
        Some(Host::Domain("")) => Err(AddressError::Invalid),
        Some(Host::Domain(name)) if is_local_name(name) => Err(AddressError::Blocked),
        Some(Host::Domain(_)) => Ok(()),
        Some(Host::Ipv4(ip)) if allowed(IpAddr::V4(ip), policy) => Ok(()),
        Some(Host::Ipv6(ip)) if allowed(IpAddr::V6(ip), policy) => Ok(()),
        Some(_) => Err(AddressError::Blocked),
    }
}

/// Parse and check a raw address.
pub fn parse_checked(raw: &str, policy: &NetPolicy) -> Result<Url, AddressError> {
    let url = Url::parse(raw.trim()).map_err(|_| AddressError::Invalid)?;
    check_url(&url, policy)?;
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn every_listed_range_is_blocked() {
        for s in [
            "0.0.0.0",
            "0.255.1.2",
            "10.0.0.1",
            "10.255.255.255",
            "100.64.0.1",
            "100.127.255.254",
            "127.0.0.1",
            "127.8.8.8",
            "169.254.169.254",
            "172.16.0.1",
            "172.31.255.255",
            "192.0.0.8",
            "192.168.1.1",
            "198.18.0.1",
            "198.19.255.255",
            "224.0.0.1",
            "239.255.255.250",
            "240.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "febf::1",
            "ff02::1",
        ] {
            assert!(!is_public(ip(s)), "{s} must be blocked");
        }
    }

    #[test]
    fn mapped_and_nat64_addresses_use_the_embedded_ipv4() {
        for s in [
            "::ffff:127.0.0.1",
            "::ffff:10.1.2.3",
            "::ffff:192.168.0.1",
            "64:ff9b::a00:1",
            "64:ff9b::c0a8:101",
            "::10.0.0.1",
        ] {
            assert!(!is_public(ip(s)), "{s} must be blocked");
        }
        for s in ["::ffff:8.8.8.8", "64:ff9b::808:808"] {
            assert!(is_public(ip(s)), "{s} is public");
        }
    }

    #[test]
    fn ordinary_public_addresses_pass() {
        for s in [
            "8.8.8.8",
            "1.1.1.1",
            "100.63.255.255",
            "100.128.0.0",
            "172.15.255.255",
            "172.32.0.0",
            "192.0.1.1",
            "198.17.255.255",
            "198.20.0.0",
            "223.255.255.255",
            "2001:4860:4860::8888",
            "2606:4700::1111",
        ] {
            assert!(is_public(ip(s)), "{s} is public");
        }
    }

    #[test]
    fn localhost_names_are_refused_without_dns() {
        let strict = NetPolicy::strict();
        for raw in [
            "http://localhost/x",
            "http://LOCALHOST:8080/x",
            "http://foo.localhost/x",
            "http://localhost./x",
        ] {
            assert_eq!(
                parse_checked(raw, &strict),
                Err(AddressError::Blocked),
                "{raw}"
            );
        }
        // Even the test policy refuses localhost by name.
        let tests = NetPolicy::for_tests(Default::default());
        assert_eq!(
            parse_checked("http://localhost/x", &tests),
            Err(AddressError::Blocked)
        );
    }

    #[test]
    fn ip_literal_urls_are_classified_directly() {
        let strict = NetPolicy::strict();
        for raw in [
            "http://127.0.0.1/x",
            "http://10.0.0.1/live.m3u8",
            "http://[::1]/x",
            "http://[fe80::1]/x",
            "http://2130706433/x", // 127.0.0.1 as a number
            "http://0x7f.1/x",
            "http://192.168.1.1:8080/x",
        ] {
            assert_eq!(
                parse_checked(raw, &strict),
                Err(AddressError::Blocked),
                "{raw}"
            );
        }
        assert!(parse_checked("https://8.8.8.8/x", &strict).is_ok());
        assert!(parse_checked("https://[2606:4700::1111]/x", &strict).is_ok());
        assert!(parse_checked("https://example.com/live.m3u8", &strict).is_ok());
    }

    #[test]
    fn test_policy_allows_loopback_only() {
        let tests = NetPolicy::for_tests(Default::default());
        assert!(parse_checked("http://127.0.0.1:9000/x", &tests).is_ok());
        assert_eq!(
            parse_checked("http://10.0.0.1/x", &tests),
            Err(AddressError::Blocked)
        );
        assert_eq!(
            parse_checked("http://127.0.0.1:9000/x", &NetPolicy::strict()),
            Err(AddressError::Blocked)
        );
    }

    #[test]
    fn invalid_addresses_are_invalid() {
        let strict = NetPolicy::strict();
        let long = format!("https://example.com/{}", "a".repeat(MAX_URL_CHARS));
        for raw in [
            "not a url",
            "ftp://example.com/x",
            "file:///C:/x",
            "https://user:pw@example.com/x",
            "https://user@example.com/x",
            long.as_str(),
        ] {
            assert_eq!(
                parse_checked(raw, &strict),
                Err(AddressError::Invalid),
                "{raw}"
            );
        }
    }
}
