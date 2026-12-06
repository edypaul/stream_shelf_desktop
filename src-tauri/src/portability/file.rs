//! StreamShelf playlist file, version 1 (specs/006 contracts/playlist-file.md, research.md R8).
//!
//! The same types are written by export and read by import. Reading is lenient where the
//! contract says a value is optional or is cleaned later (import decides what a missing name or
//! address means); unknown fields are ignored so a later version 1 writer can add optional
//! fields. Absent values are written as `null`, and `languages` and `genres` are always present.

use serde::{Deserialize, Serialize};

/// `format` of every StreamShelf playlist file.
pub const FORMAT: &str = "streamshelf-playlists";
/// The only version this build writes and reads.
pub const VERSION: u32 = 1;
/// Suggested file name ending; the reader does not rely on it.
pub const EXTENSION: &str = "streamshelf.json";

/// The whole file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistFile {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub exported_at: Option<String>,
    #[serde(default)]
    pub app: Option<String>,
    pub playlists: Vec<FilePlaylist>,
}

/// One playlist, without its ID (playlists match by name).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePlaylist {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
    pub channels: Vec<FileChannel>,
}

/// One channel, in playlist order. `name` and `streamUrl` are always written; a file without
/// them is read, and import skips that channel (`missing_name`, `missing_url`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChannel {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub stream_url: Option<String>,
    #[serde(default)]
    pub logo_url: Option<String>,
    #[serde(default)]
    pub country_code: Option<String>,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub source_name: Option<String>,
    #[serde(default)]
    pub channel_id: Option<String>,
}

impl PlaylistFile {
    /// A version 1 file holding `playlists`.
    pub fn new(exported_at: String, app: String, playlists: Vec<FilePlaylist>) -> Self {
        Self {
            format: FORMAT.to_owned(),
            version: VERSION,
            exported_at: Some(exported_at),
            app: Some(app),
            playlists,
        }
    }

    /// Pretty-printed with two-space indentation, ending with a newline.
    pub fn to_json(&self) -> String {
        // Plain data with string keys: serializing cannot fail.
        let mut text = serde_json::to_string_pretty(self).expect("playlist file serializes");
        text.push('\n');
        text
    }
}

// 006 T041.
#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PlaylistFile {
        PlaylistFile::new(
            "2026-12-06T12:00:00.000Z".to_owned(),
            "StreamShelf 0.1.0".to_owned(),
            vec![FilePlaylist {
                name: "Morning News".to_owned(),
                description: String::new(),
                created_at: Some("2026-12-01T08:00:00.000Z".to_owned()),
                updated_at: Some("2026-12-06T07:30:00.000Z".to_owned()),
                channels: vec![
                    FileChannel {
                        name: Some("Example News".to_owned()),
                        stream_url: Some("https://example.org/live.m3u8".to_owned()),
                        logo_url: None,
                        country_code: Some("GB".to_owned()),
                        languages: vec!["en".to_owned()],
                        genres: vec!["news".to_owned()],
                        source_name: Some("Example public catalog".to_owned()),
                        channel_id: Some("ch_0123456789abcdef0123456789abcdef".to_owned()),
                    },
                    FileChannel {
                        name: Some("Bare".to_owned()),
                        stream_url: Some("https://example.org/bare".to_owned()),
                        logo_url: None,
                        country_code: None,
                        languages: vec![],
                        genres: vec![],
                        source_name: None,
                        channel_id: None,
                    },
                ],
            }],
        )
    }

    #[test]
    fn writes_the_contract_shape() {
        let expected = r#"{
  "format": "streamshelf-playlists",
  "version": 1,
  "exportedAt": "2026-12-06T12:00:00.000Z",
  "app": "StreamShelf 0.1.0",
  "playlists": [
    {
      "name": "Morning News",
      "description": "",
      "createdAt": "2026-12-01T08:00:00.000Z",
      "updatedAt": "2026-12-06T07:30:00.000Z",
      "channels": [
        {
          "name": "Example News",
          "streamUrl": "https://example.org/live.m3u8",
          "logoUrl": null,
          "countryCode": "GB",
          "languages": [
            "en"
          ],
          "genres": [
            "news"
          ],
          "sourceName": "Example public catalog",
          "channelId": "ch_0123456789abcdef0123456789abcdef"
        },
        {
          "name": "Bare",
          "streamUrl": "https://example.org/bare",
          "logoUrl": null,
          "countryCode": null,
          "languages": [],
          "genres": [],
          "sourceName": null,
          "channelId": null
        }
      ]
    }
  ]
}
"#;
        assert_eq!(sample().to_json(), expected);
    }

    #[test]
    fn reads_back_what_it_writes() {
        let file = sample();
        let back: PlaylistFile = serde_json::from_str(&file.to_json()).unwrap();
        assert_eq!(back, file);
    }

    #[test]
    fn ignores_unknown_fields_and_fills_optional_ones() {
        let text = r#"{
          "format": "streamshelf-playlists", "version": 1, "future": {"x": 1},
          "playlists": [{
            "name": "N", "extra": true,
            "channels": [{"name": "A", "streamUrl": "https://a.example/x", "rating": 5}, {}]
          }]
        }"#;
        let file: PlaylistFile = serde_json::from_str(text).unwrap();
        assert_eq!(file.exported_at, None);
        assert_eq!(file.app, None);
        let playlist = &file.playlists[0];
        assert_eq!(playlist.description, "");
        assert_eq!(playlist.created_at, None);
        assert_eq!(playlist.channels[0].languages, Vec::<String>::new());
        assert_eq!(playlist.channels[1].name, None);
        assert_eq!(playlist.channels[1].stream_url, None);
    }

    #[test]
    fn a_wrong_type_for_a_required_field_fails() {
        let text = r#"{"format": "streamshelf-playlists", "version": 1, "playlists": {}}"#;
        assert!(serde_json::from_str::<PlaylistFile>(text).is_err());
        let text =
            r#"{"format": "streamshelf-playlists", "version": 1, "playlists": [{"name": "N"}]}"#;
        assert!(
            serde_json::from_str::<PlaylistFile>(text).is_err(),
            "channels required"
        );
    }
}
