# Data Model: Playlists and Portability (006)

Schema v5 → v6 through migration `0006_playlists`. The 0001 tables `playlists` and
`playlist_channels` were created in Phase 1 but never written by any feature; the migration
reshapes them (copying any rows it can).

## Playlist (table `playlists`, changed)

| Field | Column | Type | Rules |
|---|---|---|---|
| `Playlist.id` | `id` | TEXT PRIMARY KEY | `pl_` + 32 random hex characters; local only, never exported |
| `Playlist.name` | `name` | TEXT NOT NULL | Trimmed, control characters removed, 1–100 characters (FR-002) |
| `Playlist.nameKey` | `name_key` | TEXT NOT NULL, UNIQUE index `playlists_name_key` | `name` lower-cased with Unicode rules (research.md R10); duplicate names are refused |
| `Playlist.description` | `description` | TEXT NOT NULL DEFAULT '' | Trimmed, control characters removed except line breaks, 0–500 characters |
| `Playlist.createdAt` | `created_at` | TEXT NOT NULL | RFC 3339 UTC with milliseconds; kept from the file on import |
| `Playlist.updatedAt` | `updated_at` | TEXT NOT NULL | Set on every user change: rename, description, add, remove, move, merge (FR-001); not on snapshot refresh (R4) |

- **Limit**: at most 500 rows (FR-010); create and import refuse beyond it.
- **Order shown**: `name_key`, then `id` (Clarifications: A to Z ignoring case).
- **Deleting**: removes the row and, by `ON DELETE CASCADE`, its entries; nothing else
  (FR-003).

## PlaylistEntry (table `playlist_entries`, replaces `playlist_channels`)

| Field | Column | Type | Rules |
|---|---|---|---|
| `PlaylistEntry.playlistId` | `playlist_id` | TEXT NOT NULL REFERENCES `playlists(id)` ON DELETE CASCADE | |
| `PlaylistEntry.streamKey` | `stream_key` | TEXT NOT NULL | Phase 2 normalized stream key; PRIMARY KEY (`playlist_id`, `stream_key`): one entry per stream per playlist (FR-006, R1). Never crosses the bridge |
| `PlaylistEntry.entryId` | `entry_id` | TEXT NOT NULL | `pe_` + first 32 hex of SHA-256(`stream_key`) (R2); index `playlist_entries_entry` on (`playlist_id`, `entry_id`) UNIQUE |
| `PlaylistEntry.position` | `position` | INTEGER NOT NULL | Dense `0..n-1` per playlist (R5); index `playlist_entries_order` on (`playlist_id`, `position`) |
| `PlaylistEntry.name` | `name` | TEXT NOT NULL | Snapshot clean name, 1–200 characters |
| `PlaylistEntry.streamUrl` | `stream_url` | TEXT NOT NULL | Snapshot original address; passes Phase 2 `validate_stream_url`; never shown, logged or sent to the webview |
| `PlaylistEntry.logoUrl` | `logo_url` | TEXT NULL | Snapshot; passes `validate_logo_url`; never fetched for an unconnected entry (R12) |
| `PlaylistEntry.countryCode` | `country_code` | TEXT NULL | ISO 3166-1 alpha-2 from the Phase 2 normalizer |
| `PlaylistEntry.languages` | `languages` | TEXT NOT NULL DEFAULT '[]' | JSON array of Phase 2 language codes |
| `PlaylistEntry.genres` | `genres` | TEXT NOT NULL DEFAULT '[]' | JSON array of the app's `Genre` values |
| `PlaylistEntry.sourceName` | `source_name` | TEXT NULL | Snapshot display name of the source, ≤ 100 characters |
| `PlaylistEntry.channelId` | `channel_id` | TEXT NULL | Last connected channel ID (export, import fallback); not a foreign key |
| `PlaylistEntry.addedAt` | `added_at` | TEXT NOT NULL | RFC 3339 UTC with milliseconds |

- **Limit**: at most 5,000 entries per playlist (FR-010).
- **No foreign key to `channels`**: entries survive source removal (constitution Principle VI).
- **Scans** never read or write this table (FR-012).

### Connection (computed, research.md R3)

An entry is **connected** when `channels.stream_key = playlist_entries.stream_key AND
channels.is_primary = 1`; that channel supplies the current name, country, health, check time,
logo and source. Otherwise the entry is **Not in your sources** and shows its snapshot.

| State | Condition | Shown | Actions |
|---|---|---|---|
| Connected, healthy/unknown/checking/degraded | primary channel exists | current details, health chip, "Checked … ago" | Play, Remove, Move |
| Connected, unavailable | primary channel `health_status = 'unavailable'` | as above plus a "Not working" warning (FR-016) | Play, Remove, Move |
| Not in your sources | no primary channel | snapshot name, initials, "Not in your sources" | Play (saved address, R12), Remove, Move |

Transitions happen only through source changes (import, refresh, toggle, removal) that recompute
primaries; the entry row itself does not change, so order is untouched (FR-012).

### Snapshot refresh (R4)

For connected entries in the rows being read (or the whole playlist before export), the snapshot
columns are set from the primary channel and its source when any differ. `updated_at` is not
changed.

## Migration `0006_playlists`

1. Add `name_key` to `playlists`, fill it with `lower(trim(name))`, and create the unique index.
   (No feature has written `playlists`; the test covers a hand-made v5 row.)
2. Create `playlist_entries` and its indexes.
3. Copy `playlist_channels` rows whose `channel_id` still names a channel: `stream_key`, current
   name, address and details from that channel; position renumbered densely in old order;
   duplicate stream keys keep the lowest position. Rows whose channel no longer exists are
   dropped: no feature ever wrote this table, and keying them would mean normalizing addresses
   inside the migration.
4. Drop `playlist_channels` and `idx_playlist_channels_order`.
5. `entry_id` is filled by a Rust hook (`M::up_with_hook`, as 0004 runs
   `refresh_discovery_columns`), because SHA-256 is not available in SQL; a failure rolls the
   whole upgrade back to v5. A test checks every row has the right ID.

Upgrade test: `tests/migrations.rs::phase5_database_upgrades_to_v6`.

## Import preview (memory only)

| Field | Type | Notes |
|---|---|---|
| `token` | string | 32 random hex; one preview at a time; expires after 30 minutes |
| `fileName` | string | File name only, for the preview title |
| `playlists[]` | parsed playlists | cleaned names, descriptions, times and entries (with stream keys and addresses), kept in Rust only |
| per playlist `matchId` | string \| null | Existing playlist with the same `name_key` |
| per playlist counts | numbers | `total`, `inSources`, `newToYou`, `skipped` (by reason), `duplicates`, `trimmed` |

Skip reasons reuse Phase 2's `SkipReason` where they fit (`invalid_url`, `unsupported_scheme`,
`url_has_credentials`, `field_too_long`) plus `missing_name` and `missing_url`.

## Settings

No new settings. Nothing about playlists is exported with settings or vice versa (FR-019).
