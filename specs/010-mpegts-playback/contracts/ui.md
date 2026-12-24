# UI Contract: MPEG-TS Playback (010)

Follows the 005 player contract and the 007 accessibility rules. Wording below is exact unless
marked as an example.

## Player (changed)

- Live transport streams play like HLS: same top bar, controls, keyboard shortcuts, Now/Next
  (009) and sound-only view for streams without video.
- **Pause, then Play**: playback resumes at the live edge.
- **Sound note**: when the picture plays but the sound can't, a note at the top of the video
  area reads "The sound uses {format}, which StreamShelf can't play." (for example "AC-3 (Dolby
  Digital) audio"). It is a status message (polite live region), has a **Dismiss** button, and
  does not block the controls.
- **New failure** `unsupported_video`: "This channel uses {detail}, which StreamShelf can't
  play." Advice: "StreamShelf can play H.264 video with AAC or MP3 sound." Actions: **Check
  again**, **Close**.
- **Changed advice** for `unsupported`: "StreamShelf can play HLS streams, MPEG-TS streams and
  common MP4 or WebM video."

## Health label (changed)

Everywhere a health label appears (Discover and browse cards, channel details, Home hero and rows,
Recently Played, playlist entries, the player's top bar):

- A Working or Unstable channel with `cannotPlay` shows its label followed by
  "· Can't be played here", for example "Working · Can't be played here", with a "not playable"
  icon (hidden from screen readers) and a dashed border, so the difference is in text and shape,
  not colour. The accessible name is the full text.
- Channel details show the reason under the label, from the data model's reason texts (for
  example "Uses H.265 (HEVC) video").
- At 200% text the label wraps rather than being cut off.

## Health filter (changed)

Discover, Countries, Languages and Genres health filter choices, in order: All, Working &
unstable, Not working, Not checked yet, **Can't be played here** (each with its count). The
default stays "Working & unstable", which now leaves these channels out. The "hidden by health"
hint counts them as hidden.

## Home (changed)

Featured never picks a channel with `cannotPlay`; genre rows and the playable count leave them
out. Continue watching and Recently Played rows still show them, with the label.

## Help and README

Playing: transport streams and internet radio streams play; live only. Health labels: "Can't be
played here" and its reasons. Troubleshooting: the codec message.
