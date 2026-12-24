//! Cutting a live stream into segments and writing the rolling live playlist (010 research.md
//! R2 for transport streams, R5 for plain MP3 and ADTS-AAC radio streams).
//!
//! The segmenter is fed bytes as they arrive and keeps at most [`PLAYLIST_SEGMENTS`] finished
//! segments plus the one being filled, so a session holds at most about 36 MB. No I/O and no
//! Tauri types (constitution Principle V).

use std::time::Duration;

/// data-model.md `SEGMENT_TARGET`: a segment is cut at the first random-access picture after
/// this much media time (R2).
pub const SEGMENT_TARGET: Duration = Duration::from_secs(2);

/// data-model.md `SEGMENT_MAX_TIME`: a segment is cut at the next picture start after this
/// much media time even without a random-access picture (R2).
pub const SEGMENT_MAX_TIME: Duration = Duration::from_secs(6);

/// data-model.md `SEGMENT_MAX_BYTES`: a segment is cut when it reaches this size (R2). Above
/// about 24 Mbit/s this comes before [`SEGMENT_TARGET`]; see R2's tradeoff note.
pub const SEGMENT_MAX_BYTES: usize = 6 * 1024 * 1024;

/// data-model.md `PLAYLIST_SEGMENTS`: finished segments listed in the playlist and kept.
pub const PLAYLIST_SEGMENTS: usize = 5;

use std::collections::VecDeque;
use std::sync::Arc;

use tokio::time::Instant;

use super::audio::{self, AudioFormat};
use super::ts::{self, PacketReader, Pmt, VideoCodec};

/// The `EXT-X-TARGETDURATION` written in every live playlist (R2: forced cuts at 6 s).
pub const TARGET_DURATION_SECS: u64 = 6;

/// A PTS step longer than this is a jump, and the segment's length comes from arrival time.
const PTS_JUMP: Duration = Duration::from_secs(30);

/// One finished segment.
#[derive(Debug, Clone)]
pub struct Segment {
    pub seq: u64,
    pub duration: Duration,
    pub bytes: Arc<Vec<u8>>,
}

/// What a transport-stream segmenter keeps of the chosen program (research.md R2, R6).
#[derive(Debug, Clone)]
pub struct TsProgram {
    pub program: u16,
    pub pmt_pid: u16,
    pub pmt: Pmt,
    /// The video stream that sets the cuts; `None` for sound-only programs.
    pub video: Option<(u16, VideoCodec)>,
    /// PIDs offered to the engine (video first, then playable audio); others are dropped.
    pub keep: Vec<u16>,
}

/// The segment being filled.
#[derive(Debug)]
struct Filling {
    bytes: Vec<u8>,
    start_pts: Option<u64>,
    started_at: Instant,
}

/// The newest [`PLAYLIST_SEGMENTS`] finished segments and the live playlist naming them.
#[derive(Debug, Default)]
struct Ring {
    finished: VecDeque<Segment>,
    next_seq: u64,
}

impl Ring {
    fn push(&mut self, duration: Duration, bytes: Vec<u8>) {
        self.finished.push_back(Segment {
            seq: self.next_seq,
            duration,
            bytes: Arc::new(bytes),
        });
        self.next_seq += 1;
        while self.finished.len() > PLAYLIST_SEGMENTS {
            self.finished.pop_front();
        }
    }

    fn segment(&self, seq: u64) -> Option<Arc<Vec<u8>>> {
        self.finished
            .iter()
            .find(|s| s.seq == seq)
            .map(|s| Arc::clone(&s.bytes))
    }

    fn playlist(&self, prefix: &str) -> Option<String> {
        let first = self.finished.front()?;
        let longest = self
            .finished
            .iter()
            .map(|s| s.duration.as_secs_f64().round() as u64)
            .max()
            .unwrap_or(0);
        let mut text = format!(
            "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:{}\n#EXT-X-MEDIA-SEQUENCE:{}\n",
            longest.max(TARGET_DURATION_SECS),
            first.seq
        );
        for s in &self.finished {
            text.push_str(&format!(
                "#EXTINF:{:.3},\n{prefix}/{}\n",
                s.duration.as_secs_f64(),
                s.seq + 1
            ));
        }
        Some(text)
    }

    fn held_bytes(&self) -> usize {
        self.finished.iter().map(|s| s.bytes.len()).sum()
    }
}

/// Cuts a live stream into segments and keeps the newest [`PLAYLIST_SEGMENTS`]: a transport
/// stream (R2) or a plain MP3 or ADTS-AAC stream (R5).
#[derive(Debug)]
pub enum Segmenter {
    Ts(Box<TsSegmenter>),
    Audio(AudioSegmenter),
}

impl Segmenter {
    /// A segmenter for a transport stream of `program`.
    pub fn ts(program: TsProgram) -> Self {
        Self::Ts(Box::new(TsSegmenter::new(program)))
    }

    /// A segmenter for a plain audio stream of `format`.
    pub fn audio(format: AudioFormat) -> Self {
        Self::Audio(AudioSegmenter::new(format))
    }

    /// Feeds bytes that arrived at `now`. False when the data stopped being the stream it
    /// started as (sync lost for good).
    pub fn push(&mut self, chunk: &[u8], now: Instant) -> bool {
        match self {
            Self::Ts(s) => s.push(chunk, now),
            Self::Audio(s) => s.push(chunk),
        }
    }

    /// The name of the video format a later PMT switched to, when it can't be played.
    pub fn unplayable_video(&self) -> Option<&'static str> {
        match self {
            Self::Ts(s) => s.unplayable_video,
            Self::Audio(_) => None,
        }
    }

    fn ring(&self) -> &Ring {
        match self {
            Self::Ts(s) => &s.ring,
            Self::Audio(s) => &s.ring,
        }
    }

    /// Finished segments, oldest first.
    pub fn segments(&self) -> &VecDeque<Segment> {
        &self.ring().finished
    }

    /// The bytes of finished segment `seq`, if still kept.
    pub fn segment(&self, seq: u64) -> Option<Arc<Vec<u8>>> {
        self.ring().segment(seq)
    }

    /// The live playlist naming the kept segments as `<prefix>/<seq + 1>`; `None` before
    /// the first segment is finished.
    pub fn playlist(&self, prefix: &str) -> Option<String> {
        self.ring().playlist(prefix)
    }

    /// Bytes held: kept segments plus the one being filled (and, for audio, a partial frame).
    pub fn held_bytes(&self) -> usize {
        self.ring().held_bytes()
            + match self {
                Self::Ts(s) => s.filling.as_ref().map_or(0, |f| f.bytes.len()),
                Self::Audio(s) => s.filling.len() + s.pending.len(),
            }
    }

    /// Content type of the segments.
    pub fn content_type(&self) -> &'static str {
        match self {
            Self::Ts(_) => LIVE_TS_TYPE,
            Self::Audio(s) => s.format.content_type(),
        }
    }
}

/// Content type of live transport-stream segments.
pub const LIVE_TS_TYPE: &str = "video/mp2t";

/// Cuts a transport stream at random-access pictures (R2) and rewrites its tables (R6).
#[derive(Debug)]
pub struct TsSegmenter {
    reader: PacketReader,
    program: TsProgram,
    /// The PID whose picture (or frame) starts may begin a segment.
    main_pid: u16,
    pat: Vec<u8>,
    pmt: Vec<u8>,
    pat_cc: u8,
    pmt_cc: u8,
    filling: Option<Filling>,
    /// When the first possible start was seen while waiting for a random-access picture.
    waiting_since: Option<Instant>,
    /// The newest PTS of the main stream.
    last_pts: Option<u64>,
    ring: Ring,
    /// Later PAT/PMT copies, to notice a change of video format (spec edge case).
    psi: ts::PsiReader,
    unplayable_video: Option<&'static str>,
}

impl TsSegmenter {
    fn new(program: TsProgram) -> Self {
        let main_pid = program
            .video
            .map(|(pid, _)| pid)
            .or_else(|| program.keep.first().copied())
            .unwrap_or(0x1FFF);
        let pat = ts::pat_section(program.program, program.pmt_pid);
        let pmt = ts::pmt_section(&program.pmt, &program.keep);
        Self {
            reader: PacketReader::new(),
            program,
            main_pid,
            pat,
            pmt,
            pat_cc: 0,
            pmt_cc: 0,
            filling: None,
            waiting_since: None,
            last_pts: None,
            ring: Ring::default(),
            psi: ts::PsiReader::new(),
            unplayable_video: None,
        }
    }

    fn watch_tables(&mut self, packet: &[u8], pid: u16) {
        self.psi.push_packet(packet);
        if pid != self.program.pmt_pid {
            return;
        }
        let Some(pmt) = self.psi.pmt(pid) else {
            return;
        };
        let video = pmt.streams.iter().find_map(|e| match e.kind() {
            ts::EsKind::Video(codec) => Some(codec),
            _ => None,
        });
        if let Some(codec) = video
            && !codec.playable()
            && self.program.video.map(|(_, c)| c) != Some(codec)
        {
            self.unplayable_video = Some(codec.name());
        }
    }

    fn push(&mut self, chunk: &[u8], now: Instant) -> bool {
        let mut reader = std::mem::take(&mut self.reader);
        let ok = reader.push(chunk, |packet| self.on_packet(packet, now));
        self.reader = reader;
        ok
    }

    fn on_packet(&mut self, packet: &[u8], now: Instant) {
        let Some(p) = ts::parse_packet(packet) else {
            return;
        };
        if p.pid == 0 || p.pid == self.program.pmt_pid {
            self.watch_tables(packet, p.pid);
        }
        // The stream's own PAT and PMT, and streams not offered, are dropped (R6).
        if !self.program.keep.contains(&p.pid) {
            return;
        }
        if p.pid == self.main_pid && p.start {
            let pts = ts::pes_pts(p.payload);
            let random_access = match self.program.video {
                Some((_, codec)) => ts::is_random_access(&p, codec),
                None => true,
            };
            match &self.filling {
                None => {
                    let since = *self.waiting_since.get_or_insert(now);
                    if random_access || now.duration_since(since) >= SEGMENT_MAX_TIME {
                        self.open(pts, now);
                    }
                }
                Some(f) => {
                    let elapsed = elapsed(f, pts, now);
                    if (random_access && elapsed >= SEGMENT_TARGET) || elapsed >= SEGMENT_MAX_TIME {
                        self.close(pts, now);
                        self.open(pts, now);
                    }
                }
            }
            if pts.is_some() {
                self.last_pts = pts;
            }
        }
        let full = match &self.filling {
            None => return, // before the first start
            Some(f) => f.bytes.len() + ts::PACKET_LEN > SEGMENT_MAX_BYTES,
        };
        if full {
            let pts = self.last_pts;
            self.close(pts, now);
            self.open(pts, now);
        }
        if let Some(f) = self.filling.as_mut() {
            f.bytes.extend_from_slice(packet);
        }
    }

    fn open(&mut self, pts: Option<u64>, now: Instant) {
        let mut bytes = ts::psi_packets(0, &self.pat, &mut self.pat_cc);
        bytes.extend(ts::psi_packets(
            self.program.pmt_pid,
            &self.pmt,
            &mut self.pmt_cc,
        ));
        self.filling = Some(Filling {
            bytes,
            start_pts: pts,
            started_at: now,
        });
    }

    fn close(&mut self, end_pts: Option<u64>, now: Instant) {
        let Some(f) = self.filling.take() else {
            return;
        };
        let duration = elapsed(&f, end_pts, now);
        self.ring.push(duration, f.bytes);
    }
}

/// Cuts a plain MP3 or ADTS-AAC stream at frame boundaries every ~2 s by sample count; each
/// segment starts with an ID3 tag timing it on the 90 kHz clock (R5).
#[derive(Debug)]
pub struct AudioSegmenter {
    format: AudioFormat,
    /// Bytes not yet placed: a partial frame, or data being searched for sync.
    pending: Vec<u8>,
    filling: Vec<u8>,
    /// Samples in the segment being filled, and their rate.
    filling_samples: u64,
    sample_rate: u32,
    /// Samples before the segment being filled: the segment's start time.
    start_samples: u64,
    /// Bytes skipped looking for the next frame since the last good one.
    lost: usize,
    ring: Ring,
}

/// Bytes of junk after which a plain audio stream counts as lost (like TS sync, R5).
const AUDIO_LOST_LIMIT: usize = 1024 * 1024;

/// The first segment's time on the 90 kHz clock: not zero, as hls.js treats 0 as unset.
const AUDIO_FIRST_PTS: u64 = 90_000;

impl AudioSegmenter {
    fn new(format: AudioFormat) -> Self {
        Self {
            format,
            pending: Vec::new(),
            filling: Vec::new(),
            filling_samples: 0,
            sample_rate: 0,
            start_samples: 0,
            lost: 0,
            ring: Ring::default(),
        }
    }

    fn push(&mut self, chunk: &[u8]) -> bool {
        self.pending.extend_from_slice(chunk);
        let mut at = 0;
        loop {
            let rest = &self.pending[at..];
            // Tags between frames (some servers send song titles this way) are skipped.
            if rest.starts_with(b"ID3") {
                match crate::validation::sniff::id3_len(rest) {
                    Some(len) if rest.len() >= len => {
                        at += len;
                        continue;
                    }
                    Some(_) => break,
                    None if rest.len() < 10 => break,
                    None => {}
                }
            }
            if rest.len() < 9 {
                break;
            }
            match audio::frame(rest, self.format) {
                Some(f) if rest.len() >= f.len => {
                    // A frame counts when the next one follows it, or the data ends there.
                    let next = &rest[f.len..];
                    let follows = next.len() < 9
                        || next.starts_with(b"ID3")
                        || audio::frame(next, self.format).is_some();
                    if !follows {
                        at += 1;
                        self.lost += 1;
                        continue;
                    }
                    if next.len() < 9 && !next.starts_with(b"ID3") && self.lost > 0 {
                        break; // just found again: wait for the next frame to confirm
                    }
                    let frame = rest[..f.len].to_vec();
                    self.add_frame(&frame, f);
                    at += f.len;
                    self.lost = 0;
                }
                Some(_) => break, // the rest of this frame hasn't arrived
                None => {
                    at += 1;
                    self.lost += 1;
                }
            }
            if self.lost > AUDIO_LOST_LIMIT {
                self.pending.clear();
                return false;
            }
        }
        self.pending.drain(..at);
        true
    }

    fn add_frame(&mut self, frame: &[u8], f: audio::Frame) {
        if self.filling.is_empty() {
            let rate = u64::from(f.sample_rate.max(1));
            let pts = AUDIO_FIRST_PTS + self.start_samples * 90_000 / rate;
            self.filling = audio::timestamp_tag(pts);
            self.sample_rate = f.sample_rate;
        }
        self.filling.extend_from_slice(frame);
        self.filling_samples += u64::from(f.samples);
        let rate = u64::from(self.sample_rate.max(1));
        let duration = Duration::from_secs_f64(self.filling_samples as f64 / rate as f64);
        if duration >= SEGMENT_TARGET || self.filling.len() >= SEGMENT_MAX_BYTES {
            let bytes = std::mem::take(&mut self.filling);
            self.ring.push(duration, bytes);
            self.start_samples += self.filling_samples;
            self.filling_samples = 0;
        }
    }
}

/// Media time since `f` started: from the PTS when both ends have one and the step is
/// plausible, else from arrival time (R2).
fn elapsed(f: &Filling, pts: Option<u64>, now: Instant) -> Duration {
    if let (Some(start), Some(pts)) = (f.start_pts, pts) {
        let d = ts::pts_duration(ts::pts_diff(start, pts));
        if d <= PTS_JUMP {
            return d;
        }
    }
    now.duration_since(f.started_at)
}

/// 010 T008: cutting transport streams and the playlist (research.md R2, R6).
#[cfg(test)]
mod tests {
    use super::*;
    use crate::playback::ts::{PACKET_LEN, PsiReader, parse_packet, parse_pat, parse_pmt};
    use crate::playback::tsgen::{
        self, AUDIO_PID, AUDIO2_PID, Es, PMT_PID, TsStream, VIDEO_PID, st,
    };

    /// The program of `stream`, as the start path chooses it.
    fn program_of(stream: &TsStream) -> TsProgram {
        let mut s = stream.clone();
        let mut psi = PsiReader::new();
        let mut reader = PacketReader::new();
        let bytes = s.seconds(0.5);
        reader.push(&bytes, |p| psi.push_packet(p));
        let f = psi.formats().unwrap();
        let ts::Decision::Play { keep, .. } = f.decide() else {
            panic!("plays");
        };
        TsProgram {
            program: f.program,
            pmt_pid: f.pmt_pid,
            pmt: f.pmt,
            video: f.video,
            keep,
        }
    }

    /// Feeds `seconds` of `stream` one unit at a time, the clock following the PTS.
    fn feed(seg: &mut Segmenter, stream: &mut TsStream, seconds: f64, clock: &mut Instant) {
        let end = stream.video_pts + (seconds * 90_000.0) as u64;
        while stream.video_pts < end {
            let before = stream.video_pts;
            let unit = stream.next_unit();
            assert!(seg.push(&unit, *clock));
            *clock += ts::pts_duration(stream.video_pts - before);
        }
    }

    fn run(mut stream: TsStream, seconds: f64) -> Segmenter {
        let mut seg = Segmenter::ts(program_of(&stream));
        let mut clock = Instant::now();
        feed(&mut seg, &mut stream, seconds, &mut clock);
        seg
    }

    fn pids(bytes: &[u8]) -> Vec<u16> {
        bytes
            .chunks(PACKET_LEN)
            .map(|p| parse_packet(p).unwrap().pid)
            .collect()
    }

    fn secs(d: Duration) -> f64 {
        d.as_secs_f64()
    }

    #[test]
    fn cuts_at_the_first_random_access_picture_after_two_seconds() {
        // An IDR every second: cuts every 2 s.
        let mut s = TsStream::h264_aac();
        s.gop = 25;
        let seg = run(s, 9.0);
        let durations: Vec<f64> = seg.segments().iter().map(|s| secs(s.duration)).collect();
        assert_eq!(durations, vec![2.0; 4]);
        // An IDR every 3 s: the first one after 2 s is at 3 s.
        let mut s = TsStream::h264_aac();
        s.gop = 75;
        let seg = run(s, 12.5);
        let durations: Vec<f64> = seg.segments().iter().map(|s| secs(s.duration)).collect();
        assert_eq!(durations, vec![3.0; 4]);
    }

    #[test]
    fn every_segment_starts_with_pat_pmt_and_a_random_access_picture() {
        let seg = run(TsStream::h264_aac(), 9.0);
        assert!(seg.segments().len() >= 4);
        for s in seg.segments() {
            let b = &s.bytes;
            assert_eq!(b.len() % PACKET_LEN, 0);
            let pat = parse_packet(&b[..PACKET_LEN]).unwrap();
            assert_eq!(pat.pid, 0);
            assert_eq!(parse_pat(&pat.payload[1..]), Some(vec![(1, PMT_PID)]));
            let pmt = parse_packet(&b[PACKET_LEN..2 * PACKET_LEN]).unwrap();
            assert_eq!(pmt.pid, PMT_PID);
            assert!(parse_pmt(&pmt.payload[1..]).is_some());
            let first = parse_packet(&b[2 * PACKET_LEN..3 * PACKET_LEN]).unwrap();
            assert_eq!(first.pid, VIDEO_PID);
            assert!(ts::is_random_access(&first, VideoCodec::H264));
            // The stream's own PAT/PMT copies are not repeated inside.
            assert_eq!(pids(b).iter().filter(|&&p| p == 0).count(), 1);
            assert_eq!(pids(b).iter().filter(|&&p| p == PMT_PID).count(), 1);
        }
    }

    #[test]
    fn a_stream_joined_mid_picture_group_starts_at_the_next_random_access_picture() {
        let mut s = TsStream::h264_aac();
        let _ = s.seconds(0.6); // skip the first IDR
        let mut input = tsgen::junk(500);
        input.extend(s.seconds(5.0));
        let mut seg = Segmenter::ts(program_of(&TsStream::h264_aac()));
        assert!(seg.push(&input, Instant::now()));
        let first = &seg.segments()[0].bytes;
        let p = parse_packet(&first[2 * PACKET_LEN..3 * PACKET_LEN]).unwrap();
        assert!(ts::is_random_access(&p, VideoCodec::H264));
    }

    #[test]
    fn without_random_access_pictures_cuts_are_forced_after_six_seconds() {
        let mut s = TsStream::h264_aac();
        s.gop = 100_000; // only the very first picture is an IDR
        let seg = run(s, 19.0);
        let durations: Vec<f64> = seg.segments().iter().map(|s| secs(s.duration)).collect();
        assert_eq!(durations, vec![6.0; 3]);
    }

    #[test]
    fn segments_never_exceed_six_megabytes() {
        let mut s = TsStream::h264_aac();
        s.frame_bytes = 400_000; // 80 Mbit/s: 6 MB comes before 2 s
        let seg = run(s, 8.0);
        assert!(seg.segments().len() >= 3);
        for s in seg.segments() {
            assert!(s.bytes.len() <= SEGMENT_MAX_BYTES, "{}", s.bytes.len());
            assert!(s.bytes.len() > SEGMENT_MAX_BYTES - 500_000);
        }
    }

    #[test]
    fn sound_only_transport_streams_cut_every_two_seconds() {
        let seg = run(TsStream::audio_only(st::AAC_ADTS), 9.0);
        let durations: Vec<f64> = seg.segments().iter().map(|s| secs(s.duration)).collect();
        assert_eq!(durations.len(), 4);
        for d in durations {
            assert!((2.0..2.1).contains(&d), "{d}");
        }
        for s in seg.segments() {
            assert_eq!(pids(&s.bytes)[..2], [0, PMT_PID]);
            assert_eq!(pids(&s.bytes)[2], AUDIO_PID);
        }
    }

    #[test]
    fn durations_fall_back_to_arrival_time_when_the_pts_jumps() {
        let mut s = TsStream::h264_aac();
        s.gop = 25;
        let mut seg = Segmenter::ts(program_of(&s));
        let mut clock = Instant::now();
        feed(&mut seg, &mut s, 3.0, &mut clock);
        s.jump(90_000 * 3_600); // the server's clock jumps an hour
        feed(&mut seg, &mut s, 6.0, &mut clock);
        for d in seg.segments().iter().map(|s| secs(s.duration)) {
            assert!((1.9..2.1).contains(&d), "{d}");
        }
    }

    #[test]
    fn the_playlist_is_live_and_lists_the_newest_five() {
        let seg = run(TsStream::h264_aac(), 30.0);
        assert_eq!(seg.segments().len(), PLAYLIST_SEGMENTS);
        let first = seg.segments()[0].seq;
        assert!(first > 0, "older segments were dropped");
        let text = seg.playlist("http://stream.localhost/abc").unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "#EXTM3U");
        assert!(lines.contains(&"#EXT-X-TARGETDURATION:6"));
        assert!(lines.contains(&format!("#EXT-X-MEDIA-SEQUENCE:{first}").as_str()));
        assert!(!text.contains("#EXT-X-ENDLIST"));
        let uris: Vec<&str> = lines
            .iter()
            .copied()
            .filter(|l| !l.starts_with('#'))
            .collect();
        let expected: Vec<String> = (first..first + 5)
            .map(|q| format!("http://stream.localhost/abc/{}", q + 1))
            .collect();
        assert_eq!(uris, expected);
        assert_eq!(text.matches("#EXTINF:2.000,").count(), 5);
        assert_eq!(seg.segment(first).unwrap(), seg.segments()[0].bytes);
        assert!(seg.segment(first - 1).is_none());
        assert!(seg.segment(first + 5).is_none());
        // Nothing to list before the first cut.
        assert_eq!(run(TsStream::h264_aac(), 1.0).playlist("p"), None);
    }

    #[test]
    fn held_bytes_stay_within_five_finished_and_one_filling_segment() {
        let mut s = TsStream::h264_aac();
        s.frame_bytes = 60_000; // 12 Mbit/s
        let mut seg = Segmenter::ts(program_of(&s));
        let mut clock = Instant::now();
        let mut most = 0;
        for _ in 0..30 {
            feed(&mut seg, &mut s, 2.0, &mut clock);
            let finished: usize = seg.segments().iter().map(|s| s.bytes.len()).sum();
            assert!(seg.segments().len() <= PLAYLIST_SEGMENTS);
            // Besides the kept segments, only the one being filled.
            assert!(seg.held_bytes() - finished <= SEGMENT_MAX_BYTES);
            most = most.max(seg.held_bytes());
        }
        assert!(most <= (PLAYLIST_SEGMENTS + 1) * SEGMENT_MAX_BYTES);
    }

    #[test]
    fn only_the_kept_streams_reach_the_segments() {
        // F3 (research.md R6): H.264 + AC-3 + AAC keeps H.264 and AAC; the PMT says so.
        let s = TsStream::new(vec![
            Es::new(st::H264, VIDEO_PID),
            Es::new(st::AC3, AUDIO_PID),
            Es::new(st::AAC_ADTS, AUDIO2_PID),
        ]);
        let program = program_of(&s);
        assert_eq!(program.keep, vec![VIDEO_PID, AUDIO2_PID]);
        let seg = run(s, 5.0);
        for s in seg.segments() {
            let all = pids(&s.bytes);
            assert!(!all.contains(&AUDIO_PID), "no AC-3 packets");
            assert!(all.contains(&AUDIO2_PID));
            let pmt = parse_packet(&s.bytes[PACKET_LEN..2 * PACKET_LEN]).unwrap();
            let len = 3 + (((pmt.payload[2] as usize) & 0x0F) << 8 | pmt.payload[3] as usize);
            let section = &pmt.payload[1..1 + len];
            assert_eq!(ts::crc32(section), 0);
            let streams: Vec<u16> = parse_pmt(section)
                .unwrap()
                .streams
                .iter()
                .map(|e| e.pid)
                .collect();
            assert_eq!(streams, vec![VIDEO_PID, AUDIO2_PID]);
        }
    }

    // ---------- 010 T030: plain audio streams (research.md R5) ----------

    use crate::playback::audio::{self, AudioFormat};

    /// The frames of a segment after its ID3 tag.
    fn frames_of(bytes: &[u8], format: AudioFormat) -> Vec<audio::Frame> {
        let tag = crate::validation::sniff::id3_len(bytes).expect("starts with an ID3 tag");
        let mut at = tag;
        let mut out = Vec::new();
        while at < bytes.len() {
            let f = audio::frame(&bytes[at..], format).expect("whole frames only");
            out.push(f);
            at += f.len;
        }
        assert_eq!(at, bytes.len(), "ends at a frame boundary");
        out
    }

    fn audio_run(frame: &[u8], format: AudioFormat, frames: usize, chunk: usize) -> Segmenter {
        let stream = frame.repeat(frames);
        let mut seg = Segmenter::audio(format);
        for c in stream.chunks(chunk) {
            assert!(seg.push(c, Instant::now()));
        }
        seg
    }

    #[test]
    fn audio_cuts_at_frame_boundaries_every_two_seconds_by_samples() {
        // MP3: 1152 samples at 44.1 kHz; AAC: 1024 at 48 kHz. Odd chunk sizes split frames.
        for (frame, format, rate, per) in [
            (
                tsgen::mpeg_audio_frame(3),
                AudioFormat::Mpeg,
                44_100.0,
                1152.0,
            ),
            (tsgen::adts_frame(370), AudioFormat::Adts, 48_000.0, 1024.0),
        ] {
            let seg = audio_run(&frame, format, 1_000, 1_000);
            assert!(seg.segments().len() >= 5);
            let needed: f64 = (2.0_f64 * rate / per).ceil();
            for s in seg.segments() {
                let frames = frames_of(&s.bytes, format);
                assert_eq!(frames.len() as f64, needed, "{format:?}");
                let expected = needed * per / rate;
                assert!(
                    (secs(s.duration) - expected).abs() < 1e-6,
                    "{}",
                    secs(s.duration)
                );
            }
            assert_eq!(seg.content_type(), format.content_type());
        }
    }

    #[test]
    fn each_audio_segment_starts_with_a_rising_timestamp() {
        let seg = audio_run(&tsgen::adts_frame(370), AudioFormat::Adts, 1_000, 4_096);
        let times: Vec<u64> = seg
            .segments()
            .iter()
            .map(|s| audio::tag_timestamp(&s.bytes).unwrap())
            .collect();
        for pair in times.windows(2) {
            // Each step is the previous segment's length on the 90 kHz clock.
            let step = pair[1] - pair[0];
            assert_eq!(step, 94 * 1024 * 90_000 / 48_000, "{times:?}");
        }
    }

    #[test]
    fn junk_and_tags_between_audio_frames_are_skipped() {
        let frame = tsgen::mpeg_audio_frame(3);
        let mut stream = tsgen::id3_tag(200);
        for i in 0..600 {
            stream.extend(&frame);
            if i % 50 == 10 {
                stream.extend(tsgen::junk(333));
            }
            if i % 70 == 20 {
                stream.extend(tsgen::id3_tag(40));
            }
        }
        let mut seg = Segmenter::audio(AudioFormat::Mpeg);
        assert!(seg.push(&stream, Instant::now()));
        assert!(seg.segments().len() >= 4);
        for s in seg.segments() {
            frames_of(&s.bytes, AudioFormat::Mpeg); // only whole frames
        }
        // Lost for good: a megabyte of junk ends it.
        assert!(!seg.push(&tsgen::junk(1_100_000), Instant::now()));
    }

    #[test]
    fn audio_held_bytes_stay_bounded() {
        let frame = tsgen::mpeg_audio_frame(3);
        let mut seg = Segmenter::audio(AudioFormat::Mpeg);
        let mut most = 0;
        for _ in 0..200 {
            assert!(seg.push(&frame.repeat(50), Instant::now()));
            most = most.max(seg.held_bytes());
        }
        assert_eq!(seg.segments().len(), PLAYLIST_SEGMENTS);
        // 128 kbit/s: about 32 KB a segment; six segments' worth at most.
        assert!(most < 6 * 40_000, "{most}");
        assert!(seg.playlist("p").unwrap().contains("#EXTINF:2.0"));
    }
}
