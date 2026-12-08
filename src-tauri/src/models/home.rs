//! Home screen view (specs/008-home-screen data-model.md). Computed by `db::home::home` from
//! existing tables each time Home is shown; nothing here is stored.

use serde::Serialize;
use ts_rs::TS;

use crate::models::channel::Genre;
use crate::models::discover::ChannelCard;
use crate::models::playback::RecentEntry;
use crate::models::playlist::PlaylistSummary;

/// data-model.md `HomeView`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HomeView {
    pub state: HomeState,
    pub library: LibrarySummary,
    /// `None` unless `state` is `ready`.
    pub hero: Option<HomeHero>,
    /// Only rows with at least one item, in the FR-003 order.
    pub rows: Vec<HomeRow>,
}

/// data-model.md `HomeState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum HomeState {
    /// No source at all: the welcome panel.
    NoSources,
    /// Sources exist but none is turned on.
    AllOff,
    Ready,
}

impl HomeState {
    /// Code written to logs.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoSources => "no_sources",
            Self::AllOff => "all_off",
            Self::Ready => "ready",
        }
    }
}

/// data-model.md `LibrarySummary`: counts over primary channels (one per stream, turned-on
/// sources only) and all sources.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LibrarySummary {
    pub sources: u32,
    pub enabled_sources: u32,
    pub channels: u32,
    pub checked: u32,
    pub playable: u32,
    pub last_checked_at: Option<String>,
}

/// data-model.md `HomeHero`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum HomeHero {
    /// The newest Recently Played entry still in a turned-on source.
    ContinueWatching {
        card: ChannelCard,
        #[serde(rename = "playedAt")]
        played_at: String,
    },
    /// The most reliable Working channel.
    Featured { card: ChannelCard },
    /// Ready, but nothing to resume and no Working channel: the panel points to Discover.
    None,
}

/// data-model.md `HomeRow`. Each row holds at most `HOME_ROW_ITEMS` items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum HomeRow {
    RecentlyPlayed {
        items: Vec<RecentEntry>,
        total: u32,
    },
    Playlists {
        items: Vec<PlaylistSummary>,
        total: u32,
    },
    Genre {
        genre: Genre,
        items: Vec<ChannelCard>,
        /// A 13th channel exists.
        more: bool,
    },
    RecentlyAdded {
        items: Vec<ChannelCard>,
        more: bool,
    },
}
