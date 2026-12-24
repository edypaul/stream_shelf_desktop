# Validation: TV Guide (009)

Results of the checks in [quickstart.md](quickstart.md). Completed in T029.

## Manual scenarios

| ID | Result | Notes |
|---|---|---|
| G1 | Pass (backend, on a copy of the user's data) | Run by the assistant through the same `AppState` / `db::guides` code the Settings buttons call, on a copy of the user's real data folder (21 sources, 24,849 channels, schema 6); the user's own data was not touched. The copy upgraded to schema 7 with `backups/streamshelf-v6-….db` written first. A two-channel test guide (102 programmes, plain and gzip) read identically: credit "StreamShelf test guide", display the file name only, 0 matched (its channels weren't in the library). A guide built from the library itself (three guide IDs written in upper case, one channel name without a guide ID) read 4 channels / 40 programmes and matched 4: three by ID ignoring case, one by name; Now and Next were the programmes on air and following at the time of the check, with times stored in UTC (19:30–20:00 local at UTC−5 = 00:30–01:00 UTC). **Not checked here**: how the row looks on screen (covered by `GuidesSection.test.tsx`; to be seen by the user when US1 shows Now and Next) |
| G2 | Pass (user, 2026-12-23) | The user ran the dev app on their real data (upgraded from schema 6 to 7 with a backup) and added a test guide built read-only from their library: 10,649 guide channels by ID plus 20 by name only, 458,767 programmes (3 MB packed, 178 MB unpacked). Channel details showed Now with times, progress bar and time left, More/Less, Next and the guide name; the player showed Now in the top bar and Next in the bottom bar; the Home hero showed the Now line. Automated: Rust 702/702, Vitest 347/347; Now/Next lookup with the largest guide about 0.13 ms (median) |
| G4 | Pass (backend, same copy) | Turning the guide off made its channels unmatched at once and on matched them again; Remove deleted the guide and all its programmes; the channel count stayed 24,849 |
| G5 | Pass (user, 2026-12-23) | The user added a test playlist whose header names `https://guides.example.com/uk.xml.gz?key=…` in the dev app. Its Sources row offered "guides.example.com/uk.xml.gz" with no key shown; Cancel fetched nothing; Add showed the download failure in the TV guide section and the offer stayed |
| G3 | Not run | Needs a real XMLTV address the user is allowed to use; the web path (plain, gzip, not modified, failure kept, blocked and duplicate addresses, over 100 MB) is covered by `tests/guide.rs` against a local server |
