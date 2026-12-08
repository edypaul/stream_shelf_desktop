# Data Model: Home Screen (008)

Home stores nothing. Every type below is computed by `get_home()` from existing tables
([research.md](research.md) R1) and exported to TypeScript with `ts-rs`. **No migration**: the
schema stays at version 6.

## HomeView

| Field | Type | Rules |
|---|---|---|
| `state` | `HomeState` | `no_sources` when there is no source; `all_off` when no source is turned on; else `ready` |
| `library` | `LibrarySummary` | always present |
| `hero` | `HomeHero \| null` | null unless `state == ready` (FR-005, FR-006) |
| `rows` | `HomeRow[]` | only rows with at least one item, in the FR-003 order; empty unless `state == ready`, except the playlists row, which also shows in `all_off` |

`HomeState = no_sources | all_off | ready`

## LibrarySummary

| Field | Type | Source |
|---|---|---|
| `sources` | `u32` | all sources |
| `enabledSources` | `u32` | sources with `enabled = 1` |
| `channels` | `u32` | primary channels (one per stream, turned-on sources only) |
| `checked` | `u32` | primary channels with `last_checked_at` set |
| `playable` | `u32` | primary channels whose health is `healthy` or `degraded` |
| `lastCheckedAt` | `string \| null` | newest `last_checked_at` of a primary channel (R7) |

The status line's texts and the "nothing working" note (FR-014, FR-015) are derived from these
counts; see [contracts/ui.md](contracts/ui.md).

## HomeHero

Tagged by `kind`.

| Kind | Fields | Rule |
|---|---|---|
| `continue_watching` | `card: ChannelCard`, `playedAt: string` | the first Recently Played entry with a `channelId` (R4) |
| `featured` | `card: ChannelCard` | the first primary `healthy` channel in Reliability order (R3) |
| `none` | – | `ready`, but no usable history and no Working channel: the panel points to Discover |

`ChannelCard` is the existing Discover card (004): id, name, country, quality, health, last
checked, reason, logo flag. No stream address or key.

## HomeRow

Tagged by `kind`. Each row holds at most 12 items; `more` is true when a 13th exists.

| Kind | Fields | Items | **See all** |
|---|---|---|---|
| `recently_played` | `items: RecentEntry[]`, `total: u32` | newest 12 history entries, unavailable ones included (FR-008) | `#/recent` |
| `playlists` | `items: PlaylistSummary[]`, `total: u32` | most recently changed first (R6) | `#/playlists` |
| `genre` | `genre: Genre`, `items: ChannelCard[]`, `more: bool` | primary, `healthy`/`degraded`, that genre, Reliability order (R2) | Discover, only that genre |
| `recently_added` | `items: ChannelCard[]`, `more: bool` | primary, not `unavailable`, newest `created_at` first (R5) | Discover sorted by Recently added |

Genre rows exist only for `news`, `movies`, `sports`, `music`, `kids`, in that order (spec
Assumptions). `RecentEntry` and `PlaylistSummary` are the existing types (005/007 and 006):
`RecentEntry.id` is the opaque `re_` ID, never a stream key (FR-017).

## Constants

| Name | Value | Where |
|---|---|---|
| `HOME_ROW_ITEMS` | 12 | `src-tauri/src/db/home.rs` (the query asks for 13) |
| `HOME_GENRES` | news, movies, sports, music, kids | `src-tauri/src/db/home.rs` |

## Frontend state (not persisted)

`homeStore` (Zustand): `view: HomeView | null`, `loading`, `error`, `load()`. Cards on Home get
live health from the scan store's map through `patchChannel` (R8); row membership and order
change only on `load()`.
