// Keyboard shortcuts (specs/007-release-hardening research.md R11, data-model.md "Shortcut"):
// one list that drives both the global key handler and the Keyboard shortcuts dialog.

/** Where a shortcut works, in the order the dialog shows them. */
export const SHORTCUT_AREAS = ["Anywhere", "Player", "Playlist", "Lists"] as const;
export type ShortcutArea = (typeof SHORTCUT_AREAS)[number];

export type Shortcut = {
  /** Display form, one item per key, e.g. ["Ctrl", "1"]. */
  keys: string[];
  area: ShortcutArea;
  action: string;
  /** False for single-character keys, which type text in a text field. */
  inTextFields: boolean;
};

/** The sidebar pages in order (NavSidebar `NAV_ITEMS`), for Ctrl+1 … Ctrl+9. */
export const NAV_PAGE_NAMES = [
  "Home",
  "Discover",
  "Countries",
  "Languages",
  "Genres",
  "My Playlists",
  "Recently Played",
  "Settings",
  "Help",
] as const;

const anywhere = (keys: string[], action: string): Shortcut => ({
  keys,
  area: "Anywhere",
  action,
  inTextFields: !(keys.length === 1 && keys[0].length === 1),
});

/** Keys that work only where focus is (player, playlist rows, lists): not in text fields. */
const local = (area: ShortcutArea, keys: string[], action: string): Shortcut => ({
  keys,
  area,
  action,
  inTextFields: false,
});

export const SHORTCUTS: readonly Shortcut[] = [
  ...NAV_PAGE_NAMES.map((name, i) => anywhere(["Ctrl", String(i + 1)], `Open ${name}`)),
  anywhere(["F1"], "Show keyboard shortcuts"),
  anywhere(["?"], "Show keyboard shortcuts"),
  anywhere(["Ctrl", "F"], "Search channels (opens Discover if needed)"),
  anywhere(["Esc"], "Close the open dialog, menu, panel or player"),

  // PlayerView `onKeyDown`, and Esc through its dialog.
  local("Player", ["Space"], "Play or pause"),
  local("Player", ["K"], "Play or pause"),
  local("Player", ["M"], "Mute or unmute"),
  local("Player", ["↑"], "Volume up"),
  local("Player", ["↓"], "Volume down"),
  local("Player", ["F"], "Full screen on or off"),

  // PlaylistPage `onRowKeyDown`, on a focused entry.
  local("Playlist", ["Alt", "↑"], "Move the entry up"),
  local("Playlist", ["Alt", "↓"], "Move the entry down"),
  local("Playlist", ["Alt", "Home"], "Move the entry to the top"),
  local("Playlist", ["Alt", "End"], "Move the entry to the bottom"),

  // ChannelGrid, the sidebar and the other lists.
  local("Lists", ["↑"], "Previous item, or the row above in the channel grid"),
  local("Lists", ["↓"], "Next item, or the row below in the channel grid"),
  local("Lists", ["←"], "Previous channel in the grid"),
  local("Lists", ["→"], "Next channel in the grid"),
  local("Lists", ["Home"], "First item, or the start of the grid row"),
  local("Lists", ["End"], "Last item, or the end of the grid row"),
  local("Lists", ["Ctrl", "Home"], "First channel in the grid"),
  local("Lists", ["Ctrl", "End"], "Last channel in the grid"),
  local("Lists", ["Page Up"], "A screen up in the channel grid"),
  local("Lists", ["Page Down"], "A screen down in the channel grid"),
  local("Lists", ["Enter"], "Open the focused item"),
];

/** What the global handler does for a key. */
export type GlobalAction =
  { kind: "navigate"; index: number } | { kind: "shortcuts" } | { kind: "search" };

/** The parts of a keyboard event the handler reads. */
export type KeyLike = Pick<
  KeyboardEvent,
  "key" | "code" | "ctrlKey" | "altKey" | "metaKey" | "shiftKey"
>;

/**
 * The global action for a key, or null. Single characters (`?`) are ignored in text fields;
 * Ctrl and function keys still work there (FR-017, FR-018).
 */
export function globalAction(e: KeyLike, inTextField: boolean): GlobalAction | null {
  if (e.altKey || e.metaKey) return null;
  if (e.ctrlKey) {
    if (e.shiftKey) return null;
    // `code` keeps Ctrl+1 working on keyboard layouts where the digit needs Shift.
    const digit = /^Digit([1-9])$/.exec(e.code)?.[1] ?? /^[1-9]$/.exec(e.key)?.[0];
    if (digit) return { kind: "navigate", index: Number(digit) - 1 };
    if (e.key.toLowerCase() === "f") return { kind: "search" };
    return null;
  }
  if (e.key === "F1") return { kind: "shortcuts" };
  if (e.key === "?" && !inTextField) return { kind: "shortcuts" };
  return null;
}

/** The display keys of an event, in the registry's form, for matching the two. */
export function displayKeys(e: KeyLike): string[] {
  const key = e.key.length === 1 ? e.key.toUpperCase() : e.key;
  const digit = /^Digit([0-9])$/.exec(e.code)?.[1];
  return [...(e.ctrlKey ? ["Ctrl"] : []), e.ctrlKey && digit ? digit : key];
}

/** True when typing in `el` should keep single-character keys as text. */
export function isTextField(el: Element | null): boolean {
  if (!(el instanceof HTMLElement)) return false;
  if (el.isContentEditable || el.getAttribute("role") === "combobox") return true;
  if (el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement) return true;
  if (el instanceof HTMLInputElement) {
    return !["button", "checkbox", "radio", "range", "reset", "submit", "color", "file"].includes(
      el.type,
    );
  }
  return false;
}
