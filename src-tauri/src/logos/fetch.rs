//! Logo downloads (research.md R7): shared network client, size cap, format signature and
//! dimension checks, host-only logging. No Tauri types here (constitution Principle V).

use std::time::Duration;

use reqwest::header::ACCEPT;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::net::Net;
use crate::net::fetch::{FetchError, FetchOptions, fetch_bounded};

/// Largest logo accepted (research.md R7).
pub const MAX_LOGO_BYTES: usize = 1024 * 1024;
/// Time allowed for one logo download.
pub const LOGO_TIMEOUT: Duration = Duration::from_secs(10);
/// Largest width or height accepted, in pixels (decompression-bomb guard).
pub const MAX_SIDE: usize = 4096;

/// An accepted image format, decided by the first bytes (data-model.md `LogoCache.format`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogoFormat {
    Png,
    Jpeg,
    Gif,
    Webp,
    Ico,
}

impl LogoFormat {
    pub const ALL: [LogoFormat; 5] = [Self::Png, Self::Jpeg, Self::Gif, Self::Webp, Self::Ico];

    pub fn as_db(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpeg",
            Self::Gif => "gif",
            Self::Webp => "webp",
            Self::Ico => "ico",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.as_db() == s)
    }

    /// The `Content-Type` the logo is served with.
    pub fn content_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Gif => "image/gif",
            Self::Webp => "image/webp",
            Self::Ico => "image/x-icon",
        }
    }
}

/// Why a logo was not accepted. Logged as `reason=…`; never shown with an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Network(FetchError),
    Status(u16),
    Empty,
    TooLarge,
    Format,
    Dimensions,
}

impl Refusal {
    pub fn reason(self) -> &'static str {
        match self {
            Self::Network(FetchError::InvalidAddress) => "invalid_address",
            Self::Network(FetchError::Blocked) => "blocked",
            Self::Network(FetchError::Dns) => "dns",
            Self::Network(FetchError::Connect) => "connect",
            Self::Network(FetchError::Timeout) => "timeout",
            Self::Network(FetchError::TooManyRedirects) => "too_many_redirects",
            Self::Network(FetchError::Cancelled) => "cancelled",
            Self::Status(_) => "http_status",
            Self::Empty => "empty",
            Self::TooLarge => "too_large",
            Self::Format => "format",
            Self::Dimensions => "dimensions",
        }
    }

    /// Cancelled by turning the setting off: not a failure worth remembering.
    pub fn is_cancelled(self) -> bool {
        self == Self::Network(FetchError::Cancelled)
    }
}

/// The format named by the leading bytes, if it is one we accept. SVG, HTML and every
/// other kind of data are `None`.
pub fn detect(bytes: &[u8]) -> Option<LogoFormat> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some(LogoFormat::Png)
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(LogoFormat::Jpeg)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some(LogoFormat::Gif)
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some(LogoFormat::Webp)
    } else if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        Some(LogoFormat::Ico)
    } else {
        None
    }
}

/// Accept `bytes` as a logo: a known signature and a readable header no larger than
/// 4,096 px on a side. Truncated headers are refused.
pub fn validate(bytes: &[u8]) -> Result<LogoFormat, Refusal> {
    if bytes.is_empty() {
        return Err(Refusal::Empty);
    }
    if bytes.len() > MAX_LOGO_BYTES {
        return Err(Refusal::TooLarge);
    }
    let format = detect(bytes).ok_or(Refusal::Format)?;
    let size = imagesize::blob_size(bytes).map_err(|_| Refusal::Format)?;
    if size.width == 0 || size.height == 0 {
        return Err(Refusal::Format);
    }
    if size.width > MAX_SIDE || size.height > MAX_SIDE {
        return Err(Refusal::Dimensions);
    }
    Ok(format)
}

/// Download and check one logo. Only the host is ever logged (FR-020d).
pub async fn fetch(
    net: &Net,
    url: &Url,
    cancel: &CancellationToken,
) -> Result<(Vec<u8>, LogoFormat), Refusal> {
    let host = url.host_str().unwrap_or("?");
    let result = download(net, url, cancel).await;
    match &result {
        Ok((bytes, format)) => log::info!(
            "logo fetched host={host} format={} bytes={}",
            format.as_db(),
            bytes.len()
        ),
        Err(refusal) if refusal.is_cancelled() => {}
        Err(refusal) => log::info!("logo refused host={host} reason={}", refusal.reason()),
    }
    result
}

async fn download(
    net: &Net,
    url: &Url,
    cancel: &CancellationToken,
) -> Result<(Vec<u8>, LogoFormat), Refusal> {
    let mut opts = FetchOptions::new(MAX_LOGO_BYTES + 1, LOGO_TIMEOUT);
    opts.headers.push((ACCEPT, "image/*".to_owned()));
    let response = fetch_bounded(net, url, &opts, cancel)
        .await
        .map_err(Refusal::Network)?;
    if !(200..300).contains(&response.status) {
        return Err(Refusal::Status(response.status));
    }
    if response.truncated || response.body.len() > MAX_LOGO_BYTES {
        return Err(Refusal::TooLarge);
    }
    // The declared content type is ignored: only the bytes decide.
    let format = validate(&response.body)?;
    Ok((response.body, format))
}

#[cfg(test)]
pub(crate) mod samples {
    //! Minimal valid images for tests.

    /// A PNG header with the given size (signature, IHDR chunk; enough for `imagesize`).
    pub fn png(width: u32, height: u32) -> Vec<u8> {
        let mut b = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        b.extend_from_slice(&13u32.to_be_bytes());
        b.extend_from_slice(b"IHDR");
        b.extend_from_slice(&width.to_be_bytes());
        b.extend_from_slice(&height.to_be_bytes());
        b.extend_from_slice(&[8, 6, 0, 0, 0]);
        b.extend_from_slice(&[0, 0, 0, 0]); // CRC (not checked)
        b
    }

    pub fn gif(width: u16, height: u16) -> Vec<u8> {
        let mut b = b"GIF89a".to_vec();
        b.extend_from_slice(&width.to_le_bytes());
        b.extend_from_slice(&height.to_le_bytes());
        b.extend_from_slice(&[0, 0, 0]);
        b
    }

    pub fn jpeg(width: u16, height: u16) -> Vec<u8> {
        let mut b = vec![0xFF, 0xD8];
        // APP0 (JFIF)
        b.extend_from_slice(&[0xFF, 0xE0, 0x00, 0x10]);
        b.extend_from_slice(b"JFIF\0");
        b.extend_from_slice(&[1, 1, 0, 0, 1, 0, 1, 0, 0]);
        // SOF0: length 17, precision 8, height, width, 3 components
        b.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x11, 0x08]);
        b.extend_from_slice(&height.to_be_bytes());
        b.extend_from_slice(&width.to_be_bytes());
        b.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
        b.extend_from_slice(&[0xFF, 0xD9]);
        b
    }

    /// A lossy WebP (VP8) header.
    pub fn webp(width: u16, height: u16) -> Vec<u8> {
        let mut vp8 = vec![0x30, 0x01, 0x00, 0x9D, 0x01, 0x2A];
        vp8.extend_from_slice(&width.to_le_bytes());
        vp8.extend_from_slice(&height.to_le_bytes());
        vp8.extend_from_slice(&[0; 10]);
        let mut b = b"RIFF".to_vec();
        b.extend_from_slice(&((4 + 8 + vp8.len()) as u32).to_le_bytes());
        b.extend_from_slice(b"WEBP");
        b.extend_from_slice(b"VP8 ");
        b.extend_from_slice(&(vp8.len() as u32).to_le_bytes());
        b.extend_from_slice(&vp8);
        b
    }

    /// An ICO directory with one entry (0 means 256 px).
    pub fn ico(width: u8, height: u8) -> Vec<u8> {
        let mut b = vec![0, 0, 1, 0, 1, 0];
        b.extend_from_slice(&[width, height, 0, 0, 1, 0, 32, 0]);
        b.extend_from_slice(&40u32.to_le_bytes());
        b.extend_from_slice(&22u32.to_le_bytes());
        b.extend_from_slice(&[0; 40]);
        b
    }
}

#[cfg(test)]
mod tests {
    use super::samples::*;
    use super::*;

    #[test]
    fn signatures_are_detected() {
        assert_eq!(detect(&png(1, 1)), Some(LogoFormat::Png));
        assert_eq!(detect(&jpeg(1, 1)), Some(LogoFormat::Jpeg));
        assert_eq!(detect(&gif(1, 1)), Some(LogoFormat::Gif));
        assert_eq!(detect(&webp(1, 1)), Some(LogoFormat::Webp));
        assert_eq!(detect(&ico(16, 16)), Some(LogoFormat::Ico));
        assert_eq!(detect(b"RIFF\0\0\0\0WAVE"), None, "RIFF that is not WebP");
    }

    #[test]
    fn every_accepted_format_validates_with_its_size() {
        for (bytes, format) in [
            (png(120, 90), LogoFormat::Png),
            (jpeg(120, 90), LogoFormat::Jpeg),
            (gif(120, 90), LogoFormat::Gif),
            (webp(120, 90), LogoFormat::Webp),
            (ico(32, 32), LogoFormat::Ico),
        ] {
            assert_eq!(validate(&bytes), Ok(format), "{format:?}");
        }
    }

    #[test]
    fn svg_html_text_and_empty_data_are_refused() {
        for bytes in [
            &b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>"[..],
            b"<?xml version=\"1.0\"?><svg/>",
            b"<!DOCTYPE html><html><body>not an image</body></html>",
            b"hello",
        ] {
            assert_eq!(validate(bytes), Err(Refusal::Format));
        }
        assert_eq!(validate(b""), Err(Refusal::Empty));
    }

    #[test]
    fn truncated_images_are_refused() {
        let full = png(64, 64);
        assert_eq!(validate(&full[..8]), Err(Refusal::Format), "signature only");
        assert_eq!(
            validate(&full[..14]),
            Err(Refusal::Format),
            "cut inside the header"
        );
        assert_eq!(validate(&gif(4, 4)[..7]), Err(Refusal::Format));
    }

    #[test]
    fn oversized_dimensions_are_refused() {
        assert_eq!(validate(&png(4096, 4096)), Ok(LogoFormat::Png));
        assert_eq!(validate(&png(4097, 10)), Err(Refusal::Dimensions));
        assert_eq!(validate(&png(10, 100_000)), Err(Refusal::Dimensions));
        assert_eq!(validate(&gif(5000, 1)), Err(Refusal::Dimensions));
        assert_eq!(validate(&png(0, 10)), Err(Refusal::Format));
    }

    #[test]
    fn more_than_one_megabyte_is_refused() {
        let mut big = png(10, 10);
        big.resize(MAX_LOGO_BYTES + 1, 0);
        assert_eq!(validate(&big), Err(Refusal::TooLarge));
        big.truncate(MAX_LOGO_BYTES);
        assert_eq!(validate(&big), Ok(LogoFormat::Png));
    }

    #[test]
    fn formats_round_trip_and_have_image_types() {
        for f in LogoFormat::ALL {
            assert_eq!(LogoFormat::parse(f.as_db()), Some(f));
            assert!(f.content_type().starts_with("image/"));
            assert!(!f.content_type().contains("svg"));
        }
        assert_eq!(LogoFormat::parse("svg"), None);
    }
}
