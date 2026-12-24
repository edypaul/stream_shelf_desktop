// Help → privacy, legal, troubleshooting and version sections (specs/007-release-hardening
// research.md R15). Legal and usage follows product spec §3; Privacy follows the constitution's
// local-first rules (Principle VI). Outside addresses are plain text, never live links.
import { useAppStatusStore } from "../../stores/appStatusStore";
import { FAILURES } from "../player/failures";
import { HelpLink, HelpSection, Ui } from "./HelpSection";

export function Privacy() {
  return (
    <HelpSection id="help-privacy" title="Privacy">
      <p>
        Everything StreamShelf keeps stays on this computer: your sources, channels, playlists,
        history and settings. There is no account, no tracking and no telemetry.
      </p>
      <p>StreamShelf goes online only to do what you asked for:</p>
      <ul>
        <li>to read web catalogs you added and check the channels they list;</li>
        <li>to read TV guides you added from a web address;</li>
        <li>to play a stream you chose;</li>
        <li>
          to download channel logos, while <Ui>Show channel logos</Ui> is on.
        </li>
      </ul>
      <p>
        The servers it contacts can see your IP address, as with any web page. StreamShelf sends
        them nothing else about you.
      </p>
      <p>
        Its log files record server names, never full addresses, file paths or channel names. A
        diagnostics report leaves your computer only if you send it yourself.
      </p>
    </HelpSection>
  );
}

export function LegalAndUsage() {
  return (
    <HelpSection id="help-legal" title="Legal and usage">
      <p>
        StreamShelf is a player and an organizer. It stores and opens stream addresses from the
        sources you add; it doesn&apos;t host, record or redistribute any stream.
      </p>
      <ul>
        <li>
          You are responsible for making sure you are allowed to watch the streams you add. Prefer
          official broadcaster feeds, public-domain channels and openly licensed streams.
        </li>
        <li>
          StreamShelf doesn&apos;t get around DRM, logins, subscriptions, paywalls or regional
          restrictions, and doesn&apos;t take streams from services in ways their terms forbid.
        </li>
        <li>
          It can only find channels listed in the sources you add. It can&apos;t promise that every
          stream can be found, or that a stream keeps working.
        </li>
        <li>
          A stream is called <Ui>Working</Ui> only after a check found playable media, not just
          because its server answered.
        </li>
        <li>
          Each source keeps its attribution. When a provider publishes terms of use, follow them;
          the <Ui>Terms</Ui> button on the source opens them.
        </li>
      </ul>
    </HelpSection>
  );
}

export function Troubleshooting() {
  return (
    <HelpSection id="help-troubleshooting" title="Troubleshooting">
      <h3 className="pt-2 text-base font-semibold">A stream won&apos;t play</h3>
      <p>The player says why. What each message means:</p>
      <dl className="space-y-2">
        {Object.entries(FAILURES).map(([reason, f]) => (
          <div key={reason}>
            <dt className="font-semibold">{f.message}</dt>
            <dd className="text-muted">{f.advice}</dd>
          </div>
        ))}
      </dl>
      <p>
        When a channel&apos;s sound uses a format StreamShelf can&apos;t play, the picture still
        plays and a note names the sound format.
      </p>

      <h3 className="pt-2 text-base font-semibold">A source won&apos;t load</h3>
      <ul>
        <li>The file or catalog must be an M3U playlist with at least one valid channel.</li>
        <li>It can be up to 20 MB, with up to 50,000 channels.</li>
        <li>
          A web catalog needs an internet connection, and its address can&apos;t be on your local
          network. If a refresh fails, the source keeps its channels and shows{" "}
          <Ui>Last refresh failed</Ui> with the reason.
        </li>
      </ul>

      <h3 className="pt-2 text-base font-semibold">StreamShelf can&apos;t read its data</h3>
      <p>
        If the data file is damaged, StreamShelf opens a recovery screen instead of the shelf. It
        deletes nothing.
      </p>
      <ul>
        <li>
          <Ui>Restore the latest backup</Ui> uses the copy made before the last upgrade.
        </li>
        <li>
          <Ui>Start with empty data</Ui> starts again; the damaged file is kept in the data folder
          under a new name.
        </li>
        <li>
          <Ui>Open the data folder</Ui> shows the files, and <Ui>Save diagnostics report…</Ui> saves
          a report to send for help.
        </li>
      </ul>
      <p>
        If the data was made by a newer version of StreamShelf, install that version again: this one
        won&apos;t change it.
      </p>

      <h3 className="pt-2 text-base font-semibold">
        Windows says &ldquo;Windows protected your PC&rdquo;
      </h3>
      <p>
        The installer isn&apos;t code-signed yet, so Windows SmartScreen can&apos;t tell who made
        it. See <HelpLink to="help-about">About this version</HelpLink> for how to check the file
        and go on.
      </p>

      <h3 className="pt-2 text-base font-semibold">Asking for help</h3>
      <p>
        In <Ui>Settings</Ui> → <Ui>About &amp; diagnostics</Ui>, choose{" "}
        <Ui>Save diagnostics report…</Ui>. The report holds the app version, Windows version,
        counts, recent check summaries and recent log lines. It has no stream addresses, file paths,
        or channel, playlist or source names. Read it before you send it. <Ui>Open log folder</Ui>{" "}
        shows the log files themselves.
      </p>
    </HelpSection>
  );
}

export function AboutThisVersion() {
  const version = useAppStatusStore((s) => s.status?.appVersion);
  return (
    <HelpSection id="help-about" title="About this version">
      <p>
        This is StreamShelf <Ui>{version ?? "(version unknown)"}</Ui>.
      </p>
      <p>
        It isn&apos;t code-signed yet. When you run the installer, Windows SmartScreen may show
        &ldquo;Windows protected your PC&rdquo;. To go on, select <Ui>More info</Ui>, check the file
        as below, then select <Ui>Run anyway</Ui>.
      </p>
      <p>
        Each installer is published with a <code>.sha256</code> file. To check your download, open
        PowerShell in the folder that holds the installer and run:
      </p>
      {/* Wraps instead of scrolling sideways: no sideways scrolling at 200% text, and no
          scroll area the keyboard can't reach. */}
      <pre className="whitespace-pre-wrap break-all rounded-md border border-border bg-bg px-3 py-2 text-sm">
        <code>Get-FileHash -Algorithm SHA256 .\StreamShelf_&lt;version&gt;_x64-setup.exe</code>
      </pre>
      <p>
        The <code>Hash</code> it prints must match the text in the <code>.sha256</code> file (case
        doesn&apos;t matter). If it doesn&apos;t, don&apos;t run the installer; download it again.
      </p>
      <p>
        StreamShelf never checks for updates by itself. New versions are published on the Releases
        page of the StreamShelf repository on GitHub. To update, download the newer installer from
        there and run it: it keeps your sources, channels, playlists and settings.
      </p>
    </HelpSection>
  );
}
