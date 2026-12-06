// Settings → Playlists (specs/006-playlists-portability contracts/ui.md "Settings"): the same
// Import playlists… and Export all… flows as My Playlists.
import { useEffect, useState } from "react";
import { Download, Upload } from "lucide-react";
import { listPlaylists } from "../../lib/tauri";
import { exportToFile } from "../playlists/exportPlaylists";
import { usePlaylistImport } from "../playlists/usePlaylistImport";
import { buttonSecondary } from "./sources/styles";

export function PlaylistsSection() {
  const [count, setCount] = useState<number | null>(null);
  const refresh = () => {
    listPlaylists().then(
      // Test backends may answer unknown commands with null.
      (rows) => setCount(Array.isArray(rows) ? rows.length : 0),
      () => setCount(null),
    );
  };
  const importFlow = usePlaylistImport({ onImportedMany: refresh });

  useEffect(refresh, []);

  return (
    <section aria-labelledby="settings-playlists" className="mt-12">
      <h2 id="settings-playlists" className="text-xl font-semibold">
        Playlists
      </h2>
      <p className="mt-2 text-muted">Back up your playlists or move them to another device.</p>
      <div className="mt-4 flex flex-wrap gap-2">
        <button
          type="button"
          className={buttonSecondary}
          onClick={(e) => void importFlow.start(e.currentTarget)}
        >
          <Upload aria-hidden="true" className="h-4 w-4" />
          Import playlists…
        </button>
        <button
          type="button"
          className={buttonSecondary}
          disabled={!count}
          onClick={() => void exportToFile(null)}
        >
          <Download aria-hidden="true" className="h-4 w-4" />
          Export all…
        </button>
      </div>
      {importFlow.dialogs}
    </section>
  );
}
