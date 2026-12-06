// Export actions shared by My Playlists and the playlist page (specs/006 contracts/ui.md
// "Export"). The save dialog opens in Rust; the webview only learns the file name and counts.
import { showToast } from "../../components/toastStore";
import {
  errorMessage,
  exportPlaylistM3u,
  exportPlaylists,
  type ExportOutcome,
} from "../../lib/tauri";

export const ADDRESS_NOTE =
  "The file contains the channels' stream addresses. Share it only with people you trust.";

const count = (n: number, noun: string) => `${n.toLocaleString()} ${noun}${n === 1 ? "" : "s"}`;
const playlistCount = (n: number) => count(n, "playlist");
const channelCount = (n: number) => count(n, "channel");

/** The stream-address note is shown after the first JSON export of the app run only. */
let noteShown = false;

/** Tests: show the note again. */
export function resetExportNote() {
  noteShown = false;
}

/** An error toast with the backend's message ("The file could not be saved: …"). */
function failed(e: unknown) {
  showToast({ message: errorMessage(e), tone: "error" });
}

/** Export one playlist, several, or all (`null`) to a StreamShelf playlist file. */
export async function exportToFile(playlistIds: string[] | null): Promise<ExportOutcome | null> {
  try {
    const outcome = await exportPlaylists(playlistIds);
    if (outcome.status === "saved") {
      showToast({
        message: `Saved ${outcome.fileName} (${playlistCount(outcome.playlists)}, ${channelCount(outcome.entries)}).`,
      });
      if (!noteShown) {
        noteShown = true;
        showToast({ message: ADDRESS_NOTE });
      }
    }
    return outcome;
  } catch (e: unknown) {
    failed(e);
    return null;
  }
}

/** Export one playlist as M3U. */
export async function exportToM3u(playlistId: string): Promise<ExportOutcome | null> {
  try {
    const outcome = await exportPlaylistM3u(playlistId);
    if (outcome.status === "saved") {
      showToast({ message: `Saved ${outcome.fileName} (${channelCount(outcome.entries)}).` });
      if (outcome.leftOut > 0) {
        const n = outcome.leftOut;
        showToast({
          message: `${channelCount(n)} without a usable address ${n === 1 ? "was" : "were"} left out.`,
        });
      }
    }
    return outcome;
  } catch (e: unknown) {
    failed(e);
    return null;
  }
}
