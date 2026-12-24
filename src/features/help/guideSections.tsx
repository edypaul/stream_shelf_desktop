// Help → the user guide sections (specs/007-release-hardening research.md R15). Wording matches
// the app's own labels; nothing here links to an outside page.
import { ShortcutTables } from "../../components/ShortcutsDialog";
import { useShortcutsStore } from "../../components/shortcutsStore";
import { CANNOT_PLAY_LABEL, CANNOT_PLAY_TEXT, HEALTH_LABEL } from "../../lib/health";
import { buttonSecondary } from "../settings/sources/styles";
import { HelpLink, HelpSection, Ui } from "./HelpSection";

export function GettingStarted() {
  return (
    <HelpSection id="help-getting-started" title="Getting started">
      <p>
        StreamShelf keeps a shelf of free, legally available TV channels from playlists you add. It
        comes with no channels: you choose where they come from.
      </p>
      <ol>
        <li>
          Open <Ui>Settings</Ui> and, under <Ui>Sources</Ui>, choose <Ui>Add playlist file…</Ui> or{" "}
          <Ui>Add catalog from web address…</Ui>.
        </li>
        <li>
          StreamShelf checks the channels in the background. You can browse while it works; the
          strip at the bottom of the sidebar shows its progress.
        </li>
        <li>
          Find channels in <Ui>Discover</Ui>, <Ui>Countries</Ui>, <Ui>Languages</Ui> or{" "}
          <Ui>Genres</Ui>. Open a channel to see its details, then choose <Ui>Play</Ui>.
        </li>
        <li>
          Keep the channels you like in <Ui>My Playlists</Ui>. Channels you play appear in{" "}
          <Ui>Recently Played</Ui>.
        </li>
      </ol>
      <p>
        <Ui>Home</Ui> (Ctrl+1) brings it together: <Ui>Continue watching</Ui> plays the last channel
        you played again, or a <Ui>Featured</Ui> channel that worked at its last check is shown
        instead. Below it are how many channels you have and when they were last checked, then rows
        for Recently Played, My Playlists, News, Movies, Sports, Music, Kids and Recently added.
        Genre rows only list channels that worked at their last check; <Ui>See all</Ui> opens the
        full list.
      </p>
    </HelpSection>
  );
}

export function Sources() {
  return (
    <HelpSection id="help-sources" title="Sources">
      <p>
        A source is an M3U playlist: a file on your computer, or a catalog at a web address.
        StreamShelf reads the channel list from it; it never runs anything a source contains.
      </p>
      <ul>
        <li>
          <Ui>Update from file…</Ui> reads a file source again. A web source is refreshed when
          checks start, or with <Ui>Refresh now</Ui>.
        </li>
        <li>
          Turning <Ui>Use this source</Ui> off hides its channels but keeps them. <Ui>Remove</Ui>{" "}
          deletes them; playlist entries that refer to them stay, marked{" "}
          <Ui>Not in your sources</Ui>.
        </li>
        <li>
          Each source shows who provides it. Sources you added show <Ui>Added by you</Ui>. When a
          provider publishes terms of use, the <Ui>Terms</Ui> button opens them in your browser.
        </li>
        <li>
          A catalog can be up to 20 MB with up to 50,000 channels. Addresses on your local network
          are blocked, so a catalog can&apos;t reach devices at home or at work.
        </li>
      </ul>
    </HelpSection>
  );
}

// 009 T027: the TV guide (specs/009-tv-guide contracts/ui.md).
export function TvGuide() {
  return (
    <HelpSection id="help-tv-guide" title="TV guide">
      <p>
        A TV guide shows what&apos;s on now and next for your channels. StreamShelf comes with no
        guides: in <Ui>Settings</Ui> → <Ui>TV guide</Ui>, choose <Ui>Add guide file…</Ui> or{" "}
        <Ui>Add guide from web address…</Ui> to add an XMLTV guide you are allowed to use.
      </p>
      <ul>
        <li>
          A channel matches a guide channel by its guide ID (<code>tvg-id</code> in the playlist),
          or else by its name when only one guide channel has it. Channels without a match simply
          show no guide.
        </li>
        <li>
          Matched channels show <Ui>Now</Ui> and <Ui>Next</Ui> in their details and in the player,
          and Home shows what&apos;s on now. Times are in your computer&apos;s time zone.
        </li>
        <li>
          StreamShelf keeps programmes from 6 hours ago to 3 days ahead. A web guide is refreshed
          when checks start, or with <Ui>Refresh now</Ui>; if a refresh fails, the programmes you
          have are kept.
        </li>
        <li>
          When a playlist names a guide, its source shows <Ui>Add this guide</Ui>. Nothing is
          downloaded until you choose it.
        </li>
        <li>
          A guide never hides channels or changes their health. Turning <Ui>Use this guide</Ui> off
          hides its programmes; <Ui>Remove</Ui> deletes them.
        </li>
      </ul>
    </HelpSection>
  );
}

const HEALTH_MEANING: [keyof typeof HEALTH_LABEL, string][] = [
  ["unknown", "StreamShelf hasn't checked the stream yet."],
  ["checking", "A check is running now."],
  ["healthy", "The last check found a playable stream."],
  ["degraded", "The stream answered, but slowly or not every time."],
  [
    "unavailable",
    "The last check couldn't play it. The reason is shown; “May be temporary” means it might work later.",
  ],
];

export function HealthLabels() {
  return (
    <HelpSection id="help-health" title="Health labels">
      <p>
        Each channel shows the result of its last check. A label describes that check only: no
        stream is guaranteed to keep working.
      </p>
      <dl className="grid grid-cols-[10rem_1fr] gap-x-4 gap-y-2">
        {HEALTH_MEANING.map(([status, meaning]) => (
          <div key={status} className="contents">
            <dt className="font-semibold">{HEALTH_LABEL[status]}</dt>
            <dd>{meaning}</dd>
          </div>
        ))}
      </dl>
      <p>
        <Ui>Working · {CANNOT_PLAY_LABEL}</Ui> (or <Ui>Unstable · {CANNOT_PLAY_LABEL}</Ui>) means
        the stream answered, but in a format the built-in player can&apos;t play. The channel&apos;s
        details give the reason, for example{" "}
        {[CANNOT_PLAY_TEXT.video_hevc, CANNOT_PLAY_TEXT.dash, CANNOT_PLAY_TEXT.flv]
          .map((reason) => `“${reason}”`)
          .join(", ")}
        . These channels are left out of <Ui>Working &amp; unstable</Ui> and Home; choose{" "}
        <Ui>{CANNOT_PLAY_LABEL}</Ui> in the health filter to list them. You can still try{" "}
        <Ui>Play</Ui>.
      </p>
      <p>
        Results are trusted for the time set in <Ui>Settings</Ui> → <Ui>Check freshness</Ui>.{" "}
        <Ui>Check now</Ui> in Settings checks the channels that are due; <Ui>Check again</Ui> in a
        channel&apos;s details checks that one channel.
      </p>
    </HelpSection>
  );
}

export function Playing() {
  return (
    <HelpSection id="help-playing" title="Playing">
      <p>
        Open a channel and choose <Ui>Play</Ui>. The player opens over the page; <Ui>Esc</Ui> or{" "}
        <Ui>Close player</Ui> closes it. <Ui>Live only</Ui> means the stream can&apos;t be paused or
        rewound, and <Ui>Sound only</Ui> means it has no picture.
      </p>
      <p>
        StreamShelf plays HLS streams, MPEG-TS streams (H.264 video with AAC or MP3 sound), internet
        radio sent as MP3 or AAC, and progressive video files. Transport streams and radio are live
        only: after a pause they continue from the live point. It doesn&apos;t play streams
        protected by DRM, and it never tries to get around a login, a paywall or a regional
        restriction.
      </p>
      <p>
        While <Ui>Keep playback history</Ui> is on, a channel is added to <Ui>Recently Played</Ui>{" "}
        once its picture or sound starts. The history stays on this device, and{" "}
        <Ui>Clear history</Ui> deletes it.
      </p>
      <p>
        If a stream doesn&apos;t play, the player says why. See{" "}
        <HelpLink to="help-troubleshooting">Troubleshooting</HelpLink> for what each message means.
      </p>
    </HelpSection>
  );
}

export function PlaylistsAndFiles() {
  return (
    <HelpSection id="help-playlists" title="Playlists and files">
      <ul>
        <li>
          Create a playlist in <Ui>My Playlists</Ui>, then add channels from their details with{" "}
          <Ui>Add to playlist</Ui>.
        </li>
        <li>
          Reorder entries by dragging them, or with <Ui>Alt</Ui> and the arrow, <Ui>Home</Ui> and{" "}
          <Ui>End</Ui> keys on a focused entry.
        </li>
        <li>
          A playlist keeps its entries when a source is removed. Those entries are marked{" "}
          <Ui>Not in your sources</Ui> and still play from their saved address.
        </li>
        <li>
          <Ui>Export…</Ui> on a playlist saves it as a StreamShelf playlist file or as M3U.{" "}
          <Ui>Settings</Ui> → <Ui>Playlists</Ui> → <Ui>Export all…</Ui> saves every playlist in one
          file, for a backup or another computer.
        </li>
        <li>
          <Ui>Import playlists…</Ui> shows what a file holds before anything is added.
        </li>
      </ul>
    </HelpSection>
  );
}

export function KeyboardShortcuts() {
  const show = useShortcutsStore((s) => s.show);
  return (
    <HelpSection id="help-shortcuts" title="Keyboard shortcuts">
      <p>
        Single-letter keys don&apos;t work while you type in a text field. Ctrl and F1 shortcuts
        always do. Press <Ui>F1</Ui>, or <Ui>?</Ui> outside a text field, to see this list from
        anywhere.
      </p>
      <button type="button" className={buttonSecondary} onClick={show}>
        Show as a dialog
      </button>
      <ShortcutTables idPrefix="help-shortcuts" />
    </HelpSection>
  );
}
