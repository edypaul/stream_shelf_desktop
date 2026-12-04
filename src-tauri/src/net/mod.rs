//! Safe outbound HTTP (research.md R1, R2). Tauri-free and database-free.
//!
//! Every request goes through one shared client that:
//! - never uses a proxy, so every host name goes through [`resolver::FilteringResolver`];
//! - follows redirects by hand, re-checking each hop ([`fetch`]);
//! - asks for uncompressed bodies, so size caps count real bytes;
//! - keeps no cookies.

pub mod address;
pub mod fetch;
pub mod host_gate;
pub mod resolver;

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use reqwest::header::{ACCEPT_ENCODING, HeaderMap, HeaderValue};

use host_gate::HostGates;

/// The address rules in force. Commands and the scanner only ever build
/// [`NetPolicy::strict`]; [`NetPolicy::for_tests`] exists for integration tests that use
/// local mock servers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetPolicy {
    pub(crate) allow_loopback: bool,
    /// Replaces the system resolver when set (tests only).
    pub(crate) host_map: Option<HashMap<String, IpAddr>>,
}

impl NetPolicy {
    /// Production rules: public addresses only, system DNS.
    pub fn strict() -> Self {
        Self {
            allow_loopback: false,
            host_map: None,
        }
    }

    /// Test rules: loopback is allowed (for local mock servers) and names resolve only
    /// through `host_map` (for example `a.test` → 127.0.0.1). Every other non-public
    /// address is still blocked.
    pub fn for_tests(host_map: HashMap<String, IpAddr>) -> Self {
        Self {
            allow_loopback: true,
            host_map: Some(
                host_map
                    .into_iter()
                    .map(|(k, v)| (k.to_ascii_lowercase(), v))
                    .collect(),
            ),
        }
    }

    pub fn is_strict(&self) -> bool {
        *self == Self::strict()
    }
}

/// Generic user agent (research.md R1).
pub fn user_agent() -> String {
    format!("StreamShelf/{} (stream check)", env!("CARGO_PKG_VERSION"))
}

/// The shared client, its policy and the per-host gates.
pub struct Net {
    pub(crate) client: reqwest::Client,
    pub(crate) policy: Arc<NetPolicy>,
    pub(crate) gates: Arc<HostGates>,
}

impl Net {
    /// Build the client for `policy` with the given host gates.
    pub fn new(policy: NetPolicy, gates: HostGates) -> Result<Self, String> {
        // reqwest is built without a bundled crypto provider; use ring. Its provider is
        // deprecated only for lacking post-quantum key exchange, which stream checks do
        // not need; aws-lc-rs would add a native build step on Windows.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let policy = Arc::new(policy);
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
        let client = reqwest::Client::builder()
            .dns_resolver(Arc::new(resolver::FilteringResolver::new(Arc::clone(
                &policy,
            ))))
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .user_agent(user_agent())
            .default_headers(headers)
            .connect_timeout(Duration::from_secs(60))
            .pool_idle_timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            client,
            policy,
            gates: Arc::new(gates),
        })
    }

    /// The production client: strict policy, default host gates.
    pub fn strict() -> Result<Self, String> {
        Self::new(NetPolicy::strict(), HostGates::default())
    }

    pub fn policy(&self) -> &NetPolicy {
        &self.policy
    }

    pub fn gates(&self) -> &HostGates {
        &self.gates
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn production_constructor_is_strict() {
        let net = Net::strict().expect("client builds");
        assert!(net.policy().is_strict());
        assert!(!NetPolicy::for_tests(HashMap::new()).is_strict());
    }

    #[test]
    fn user_agent_is_generic() {
        let ua = user_agent();
        assert!(ua.starts_with("StreamShelf/"));
        assert!(ua.ends_with("(stream check)"));
    }
}
