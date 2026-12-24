// An in-memory playlist backend for front-end tests (specs/006 contracts/commands.md), on top of
// `mockSourcesBackend`. Mirrors the Rust rules the screens rely on: name checks, A–Z order,
// dense positions and Undo.
import type {
  AppError,
  ExportOutcome,
  PlaybackStart,
  PlaylistEntry,
  PlaylistMembership,
  PlaylistSummary,
} from "../lib/tauri";
import { NOW, mockSourcesBackend, type Call } from "./sourcesBackend";

type Handler = (args: Record<string, unknown>) => unknown;

export const minutesAgo = (n: number) => new Date(Date.now() - n * 60_000).toISOString();

export function makePlaylist(i: number, overrides: Partial<PlaylistSummary> = {}): PlaylistSummary {
  return {
    id: `pl_${i}`,
    name: `Playlist ${i}`,
    description: "",
    entryCount: 0,
    createdAt: NOW,
    updatedAt: NOW,
    ...overrides,
  };
}

export function makeEntry(i: number, overrides: Partial<PlaylistEntry> = {}): PlaylistEntry {
  return {
    entryId: `pe_${i}`,
    position: i,
    name: `Channel ${i}`,
    channelId: `ch_${i}`,
    countryName: "France",
    hasLogo: false,
    healthStatus: "healthy",
    lastCheckedAt: NOW,
    healthReason: null,
    cannotPlay: null,
    sourceName: "My list",
    ...overrides,
  };
}

const invalid = (message: string): AppError => ({ code: "validation", message });

export type PlaylistData = {
  playlists: PlaylistSummary[];
  /** Entries by playlist ID, in order. */
  entries: Map<string, PlaylistEntry[]>;
  /** Channel IDs by playlist ID, for the Add to playlist menu. */
  members: Map<string, Set<string>>;
};

/**
 * Serve the playlist commands from `data`, which the test may inspect and change. `extra`
 * overrides or adds handlers.
 */
export function mockPlaylistsBackend(
  data: Partial<PlaylistData> = {},
  extra: Partial<Record<string, Handler>> = {},
): { calls: Call[]; data: PlaylistData } {
  const state: PlaylistData = {
    playlists: data.playlists ?? [],
    entries: data.entries ?? new Map(),
    members: data.members ?? new Map(),
  };
  let next = 100;
  const removed: { playlistId: string; entry: PlaylistEntry }[] = [];

  const sorted = () =>
    [...state.playlists].sort((a, b) =>
      a.name.toLowerCase() < b.name.toLowerCase() ? -1 : a.name > b.name ? 1 : 0,
    );
  const find = (id: unknown) => {
    const p = state.playlists.find((x) => x.id === id);
    if (!p) throw { code: "not_found", message: "This playlist no longer exists." } as AppError;
    return p;
  };
  const entriesOf = (id: string) => state.entries.get(id) ?? [];
  const sync = (p: PlaylistSummary) => {
    const list = entriesOf(p.id).map((e, i) => ({ ...e, position: i }));
    state.entries.set(p.id, list);
    p.entryCount = list.length + (state.members.get(p.id)?.size ?? 0);
    p.updatedAt = new Date().toISOString();
    return { ...p };
  };
  const checkName = (name: unknown, except?: string) => {
    const clean = String(name ?? "").trim();
    if (!clean) throw invalid("Enter a playlist name.");
    if ([...clean].length > 100) throw invalid("Playlist names can be up to 100 characters.");
    if (
      state.playlists.some((p) => p.id !== except && p.name.toLowerCase() === clean.toLowerCase())
    ) {
      throw invalid("A playlist with this name already exists.");
    }
    return clean;
  };
  const create = (name: unknown, description: unknown) => {
    const p = makePlaylist(next++, {
      name: checkName(name),
      description: String(description ?? "").trim(),
    });
    state.playlists.push(p);
    return p;
  };

  const handlers: Record<string, Handler> = {
    list_playlists: () => sorted().map((p) => ({ ...p })),
    get_playlist: (a) => ({ ...find(a.playlistId) }),
    create_playlist: (a) => ({ ...create(a.name, a.description) }),
    update_playlist: (a) => {
      const p = find(a.playlistId);
      if (a.name !== null && a.name !== undefined) p.name = checkName(a.name, p.id);
      if (a.description !== null && a.description !== undefined) {
        p.description = String(a.description).trim();
      }
      p.updatedAt = new Date().toISOString();
      return { ...p };
    },
    delete_playlist: (a) => {
      find(a.playlistId);
      state.playlists = state.playlists.filter((p) => p.id !== a.playlistId);
      return null;
    },
    list_playlist_entries: (a) => {
      find(a.playlistId);
      const all = entriesOf(a.playlistId as string);
      const offset = a.offset as number;
      return { total: all.length, offset, items: all.slice(offset, offset + (a.limit as number)) };
    },
    remove_from_playlist: (a) => {
      const p = find(a.playlistId);
      const all = entriesOf(p.id);
      const entry = all.find((e) => e.entryId === a.entryId);
      if (entry) {
        removed.push({ playlistId: p.id, entry });
        state.entries.set(
          p.id,
          all.filter((e) => e !== entry),
        );
      }
      return sync(p);
    },
    undo_remove_from_playlist: (a) => {
      const p = find(a.playlistId);
      let i = removed.length - 1;
      while (
        i >= 0 &&
        !(removed[i].playlistId === p.id && removed[i].entry.entryId === a.entryId)
      ) {
        i--;
      }
      if (i < 0) throw invalid("This can no longer be undone.");
      const [{ entry }] = removed.splice(i, 1);
      const all = [...entriesOf(p.id)];
      all.splice(Math.min(entry.position, all.length), 0, entry);
      state.entries.set(p.id, all);
      return sync(p);
    },
    playlists_for_channel: (a): PlaylistMembership[] =>
      sorted().map((p) => ({
        id: p.id,
        name: p.name,
        contains: state.members.get(p.id)?.has(a.channelId as string) ?? false,
        full: p.entryCount >= 5000,
      })),
    add_to_playlist: (a) => {
      const p = find(a.playlistId);
      const set = state.members.get(p.id) ?? new Set();
      const already = set.has(a.channelId as string);
      set.add(a.channelId as string);
      state.members.set(p.id, set);
      return { status: already ? "already_there" : "added", playlist: sync(p) };
    },
    remove_channel_from_playlist: (a) => {
      const p = find(a.playlistId);
      state.members.get(p.id)?.delete(a.channelId as string);
      return sync(p);
    },
    create_playlist_with_channel: (a) => {
      const p = create(a.name, "");
      state.members.set(p.id, new Set([a.channelId as string]));
      return sync(p);
    },
    move_playlist_entry: (a) => {
      const p = find(a.playlistId);
      const all = [...entriesOf(p.id)];
      const from = all.findIndex((e) => e.entryId === a.entryId);
      if (from < 0) {
        throw { code: "not_found", message: "This channel is no longer in this playlist." };
      }
      const to = Math.max(0, Math.min(all.length - 1, a.toPosition as number));
      const [moved] = all.splice(from, 1);
      all.splice(to, 0, moved);
      state.entries.set(p.id, all);
      sync(p);
      return { position: to, total: all.length };
    },
    play_playlist_entry: (a): PlaybackStart => {
      const entry = entriesOf(find(a.playlistId).id).find((e) => e.entryId === a.entryId);
      return {
        status: "failed",
        failure: "no_answer",
        detail: null,
        channel: {
          id: entry?.channelId ?? String(a.entryId),
          name: entry?.name ?? "",
          healthStatus: "unknown",
          lastCheckedAt: null,
          healthReason: null,
          cannotPlay: null,
          hasLogo: false,
          notInSources: entry?.channelId === null,
        },
      };
    },
    export_playlists: (a): ExportOutcome => {
      const ids = a.playlistIds as string[] | null;
      const chosen = ids ? state.playlists.filter((p) => ids.includes(p.id)) : state.playlists;
      return {
        status: "saved",
        fileName:
          ids?.length === 1
            ? `${chosen[0]?.name ?? "Playlist"}.streamshelf.json`
            : "StreamShelf playlists.streamshelf.json",
        playlists: chosen.length,
        entries: chosen.reduce((n, p) => n + p.entryCount, 0),
        leftOut: 0,
      };
    },
    export_playlist_m3u: (a): ExportOutcome => {
      const p = find(a.playlistId);
      return {
        status: "saved",
        fileName: `${p.name}.m3u`,
        playlists: 1,
        entries: p.entryCount,
        leftOut: 0,
      };
    },
    preview_playlist_import: () => ({ status: "cancelled" }),
    apply_playlist_import: () => ({ created: [], merged: [], skipped: 0 }),
    cancel_playlist_import: () => null,
    ...Object.fromEntries(Object.entries(extra).filter(([, h]) => h)),
  } as Record<string, Handler>;

  const calls = mockSourcesBackend(handlers);
  return { calls, data: state };
}
