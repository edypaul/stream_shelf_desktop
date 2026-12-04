//! Address safety, layer 2 (research.md R2): a DNS resolver that drops every non-public
//! address. reqwest then connects only to the addresses returned here, so a name cannot
//! resolve to a public address when checked and a private one when connecting.

use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use reqwest::dns::{Addrs, Name, Resolve, Resolving};

use super::{NetPolicy, address};

/// Why a name could not be used. Found again in reqwest's error chain by `fetch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolveError {
    /// The name does not resolve.
    NotFound,
    /// Every address it resolves to is non-public (or it is a `localhost` name).
    Blocked,
}

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFound => "name not found",
            Self::Blocked => "name resolves only to blocked addresses",
        })
    }
}

impl std::error::Error for ResolveError {}

/// Resolve `host` and keep only the addresses `policy` allows. Under the test policy the
/// host map replaces the system resolver; unmapped names do not resolve.
pub async fn resolve_filtered(host: &str, policy: &NetPolicy) -> Result<Vec<IpAddr>, ResolveError> {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if address::is_local_name(&host) {
        return Err(ResolveError::Blocked);
    }
    let found: Vec<IpAddr> = match &policy.host_map {
        Some(map) => map.get(&host).copied().into_iter().collect(),
        None => tokio::net::lookup_host((host.as_str(), 0))
            .await
            .map_err(|_| ResolveError::NotFound)?
            .map(|sa| sa.ip())
            .collect(),
    };
    if found.is_empty() {
        return Err(ResolveError::NotFound);
    }
    let allowed: Vec<IpAddr> = found
        .into_iter()
        .filter(|ip| address::allowed(*ip, policy))
        .collect();
    if allowed.is_empty() {
        Err(ResolveError::Blocked)
    } else {
        Ok(allowed)
    }
}

/// The resolver installed in the shared client.
pub struct FilteringResolver {
    policy: Arc<NetPolicy>,
}

impl FilteringResolver {
    pub fn new(policy: Arc<NetPolicy>) -> Self {
        Self { policy }
    }
}

impl Resolve for FilteringResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let policy = Arc::clone(&self.policy);
        let host = name.as_str().to_owned();
        Box::pin(async move {
            let ips = resolve_filtered(&host, &policy).await?;
            // Port 0 is replaced by the URL's port or the scheme default.
            let addrs: Addrs = Box::new(
                ips.into_iter()
                    .map(|ip| SocketAddr::new(ip, 0))
                    .collect::<Vec<_>>()
                    .into_iter(),
            );
            Ok(addrs)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn test_policy() -> NetPolicy {
        NetPolicy::for_tests(HashMap::from([
            ("a.test".to_owned(), "127.0.0.1".parse().unwrap()),
            ("private.test".to_owned(), "10.0.0.5".parse().unwrap()),
            ("public.test".to_owned(), "93.184.216.34".parse().unwrap()),
        ]))
    }

    #[tokio::test]
    async fn mapped_names_resolve_and_private_ones_are_blocked() {
        let p = test_policy();
        assert_eq!(
            resolve_filtered("A.test", &p).await,
            Ok(vec!["127.0.0.1".parse().unwrap()])
        );
        assert_eq!(
            resolve_filtered("public.test", &p).await.map(|v| v.len()),
            Ok(1)
        );
        assert_eq!(
            resolve_filtered("private.test", &p).await,
            Err(ResolveError::Blocked)
        );
        assert_eq!(
            resolve_filtered("missing.test", &p).await,
            Err(ResolveError::NotFound)
        );
        assert_eq!(
            resolve_filtered("localhost", &p).await,
            Err(ResolveError::Blocked)
        );
    }

    #[tokio::test]
    async fn strict_policy_blocks_localhost_without_lookup() {
        assert_eq!(
            resolve_filtered("sub.localhost", &NetPolicy::strict()).await,
            Err(ResolveError::Blocked)
        );
    }
}
