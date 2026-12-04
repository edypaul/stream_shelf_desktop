//! Stream and logo URL rules (research.md R4; data-model.md `Channel.streamUrl`,
//! `Channel.streamKey`, `Channel.logoUrl`).
//!
//! Nothing here performs network access. Blocking private/loopback hosts belongs to the
//! first phase that fetches URLs (research.md R4 note).

use url::Url;

use crate::models::import::SkipReason;

/// Longest accepted stream or logo URL, in characters.
pub const MAX_URL_CHARS: usize = 2048;

/// A stream URL that passed validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidUrl {
    /// The trimmed string exactly as given. Never shown in the UI or logs.
    pub original: String,
    /// WHATWG-normalized URL without its fragment: the stream identity.
    pub key: String,
}

fn parse_http(raw: &str) -> Result<Url, SkipReason> {
    if raw.chars().count() > MAX_URL_CHARS {
        return Err(SkipReason::FieldTooLong);
    }
    let url = Url::parse(raw).map_err(|_| SkipReason::InvalidUrl)?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err(SkipReason::UnsupportedScheme);
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err(SkipReason::InvalidUrl);
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(SkipReason::UrlHasCredentials);
    }
    Ok(url)
}

/// Validate a stream URL: http/https, a host, no credentials, ≤ 2,048 characters.
pub fn validate_stream_url(raw: &str) -> Result<ValidUrl, SkipReason> {
    let original = raw.trim();
    let mut url = parse_http(original)?;
    url.set_fragment(None);
    Ok(ValidUrl {
        original: original.to_owned(),
        key: url.into(),
    })
}

/// Keep a logo URL only if it would be a valid stream URL; otherwise drop it. An invalid
/// logo never causes the channel to be skipped (FR-016).
pub fn validate_logo_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    parse_http(trimmed).ok().map(|_| trimmed.to_owned())
}

/// `scheme://host[:port]` for logs and the UI. Never includes path, query or credentials.
pub fn redact(raw: &str) -> String {
    match Url::parse(raw.trim()) {
        Ok(url) => match (url.host_str(), url.port()) {
            (Some(host), Some(port)) => format!("{}://{host}:{port}", url.scheme()),
            (Some(host), None) => format!("{}://{host}", url.scheme()),
            (None, _) => format!("{}:", url.scheme()),
        },
        Err(_) => "(invalid link)".to_owned(),
    }
}

/// The host of a valid URL, used as a fallback channel name.
pub fn host_of(raw: &str) -> Option<String> {
    Url::parse(raw.trim())
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_http_and_https_and_keeps_original() {
        let v =
            validate_stream_url("  https://Live.Example.com:443/a/b.m3u8?token=x#frag ").unwrap();
        assert_eq!(
            v.original,
            "https://Live.Example.com:443/a/b.m3u8?token=x#frag"
        );
        assert_eq!(v.key, "https://live.example.com/a/b.m3u8?token=x");
        assert!(validate_stream_url("http://example.org/x").is_ok());
    }

    #[test]
    fn case_and_fragment_differences_share_a_key() {
        let a = validate_stream_url("http://EXAMPLE.com/live#one").unwrap();
        let b = validate_stream_url("http://example.com:80/live").unwrap();
        assert_eq!(a.key, b.key);
    }

    #[test]
    fn rejects_other_schemes() {
        for raw in [
            "rtmp://example.com/live",
            "file:///C:/x.ts",
            "javascript:alert(1)",
            "C:\\videos\\x.ts",
            "ftp://example.com/x",
        ] {
            assert_eq!(
                validate_stream_url(raw),
                Err(SkipReason::UnsupportedScheme),
                "{raw}"
            );
        }
    }

    #[test]
    fn rejects_invalid_urls() {
        for raw in [
            "not a url",
            "http://",
            "https://exa mple.com/x",
            "/relative/path",
        ] {
            assert_eq!(
                validate_stream_url(raw),
                Err(SkipReason::InvalidUrl),
                "{raw}"
            );
        }
    }

    #[test]
    fn rejects_credentials() {
        assert_eq!(
            validate_stream_url("https://user:pass@example.com/live"),
            Err(SkipReason::UrlHasCredentials)
        );
        assert_eq!(
            validate_stream_url("https://user@example.com/live"),
            Err(SkipReason::UrlHasCredentials)
        );
    }

    #[test]
    fn rejects_overlong_urls() {
        let long = format!("https://example.com/{}", "a".repeat(MAX_URL_CHARS));
        assert_eq!(validate_stream_url(&long), Err(SkipReason::FieldTooLong));
    }

    #[test]
    fn logo_rules_drop_instead_of_skip() {
        assert_eq!(
            validate_logo_url(" https://example.com/logo.png "),
            Some("https://example.com/logo.png".into())
        );
        let long = format!("https://example.com/{}", "a".repeat(MAX_URL_CHARS));
        for raw in [
            "",
            "logo.png",
            "data:image/png;base64,xx",
            "https://u:p@example.com/l.png",
            &long,
        ] {
            assert_eq!(validate_logo_url(raw), None, "{raw}");
        }
    }

    #[test]
    fn redact_keeps_scheme_and_host_only() {
        assert_eq!(
            redact("https://user:pw@live.example.com/path/x.m3u8?token=secret"),
            "https://live.example.com"
        );
        assert_eq!(
            redact("http://example.com:8080/a?b"),
            "http://example.com:8080"
        );
        assert_eq!(redact("garbage"), "(invalid link)");
    }
}
