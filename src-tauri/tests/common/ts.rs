//! 010 T002 (research.md R12): builds MPEG transport streams for tests. PAT and PMT with
//! chosen stream types and descriptors, PES packets with PTS, tiny H.264 access units (IDR
//! with SPS/PPS, non-IDR), random-access flags, scrambling bits, ADTS and MPEG audio frames,
//! junk prefixes, ID3 tags, and 192/204-byte packet variants.
//!
//! Standard library only: the integration tests use it as `common::ts`, and the library's
//! unit tests include this same file as `playback::tsgen`. Nothing here is real video; it is
//! just enough structure for the parser, the segmenter and the checks.

#![allow(dead_code)]

use std::collections::HashMap;

pub const PACKET_LEN: usize = 188;
pub const PAT_PID: u16 = 0x0000;
pub const PMT_PID: u16 = 0x1000;
pub const VIDEO_PID: u16 = 0x0100;
pub const AUDIO_PID: u16 = 0x0101;
pub const AUDIO2_PID: u16 = 0x0102;
pub const PROGRAM: u16 = 1;

/// PMT stream types used by the tests (research.md R4's table).
pub mod st {
    pub const MPEG1_VIDEO: u8 = 0x01;
    pub const MPEG2_VIDEO: u8 = 0x02;
    pub const MPEG1_AUDIO: u8 = 0x03;
    pub const MPEG2_AUDIO: u8 = 0x04;
    pub const PRIVATE_PES: u8 = 0x06;
    pub const AAC_ADTS: u8 = 0x0F;
    pub const MPEG4_VIDEO: u8 = 0x10;
    pub const AAC_LATM: u8 = 0x11;
    pub const METADATA: u8 = 0x15;
    pub const H264: u8 = 0x1B;
    pub const HEVC: u8 = 0x24;
    pub const AC3: u8 = 0x81;
    pub const EAC3: u8 = 0x87;
}

/// Descriptor tags used with stream type 0x06 (DVB).
pub mod desc {
    pub const AC3: u8 = 0x6A;
    pub const EAC3: u8 = 0x7A;
    pub const SUBTITLING: u8 = 0x59;
}

/// 90 kHz ticks per video frame at 25 frames per second.
pub const FRAME_TICKS: u64 = 3_600;
/// 90 kHz ticks per AAC frame (1024 samples at 48 kHz).
pub const AAC_FRAME_TICKS: u64 = 1_920;
/// 90 kHz ticks per MPEG audio frame (1152 samples at 48 kHz).
pub const MPEG_AUDIO_FRAME_TICKS: u64 = 2_160;

/// CRC-32/MPEG-2 (polynomial 0x04C11DB7, no reflection, initial 0xFFFFFFFF, no final xor),
/// as used by PSI sections.
pub fn crc32_mpeg(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= (b as u32) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04C1_1DB7
            } else {
                crc << 1
            };
        }
    }
    crc
}

/// One elementary stream listed in a PMT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Es {
    pub stream_type: u8,
    pub pid: u16,
    pub descriptors: Vec<u8>,
}

impl Es {
    pub fn new(stream_type: u8, pid: u16) -> Self {
        Self {
            stream_type,
            pid,
            descriptors: Vec::new(),
        }
    }

    /// Adds a descriptor with `tag` and `body` (for example AC-3 `0x6A` on type `0x06`).
    pub fn with_descriptor(mut self, tag: u8, body: &[u8]) -> Self {
        self.descriptors.push(tag);
        self.descriptors.push(body.len() as u8);
        self.descriptors.extend_from_slice(body);
        self
    }

    fn is_video(&self) -> bool {
        matches!(
            self.stream_type,
            st::MPEG1_VIDEO | st::MPEG2_VIDEO | st::MPEG4_VIDEO | st::H264 | st::HEVC
        )
    }

    fn is_audio(&self) -> bool {
        matches!(
            self.stream_type,
            st::MPEG1_AUDIO | st::MPEG2_AUDIO | st::AAC_ADTS | st::AAC_LATM | st::AC3 | st::EAC3
        ) || (self.stream_type == st::PRIVATE_PES
            && self
                .descriptors
                .first()
                .is_some_and(|&t| t == desc::AC3 || t == desc::EAC3))
    }
}

/// A complete PSI section: header, `body`, CRC-32. `id_ext` is the transport stream ID (PAT)
/// or the program number (PMT).
pub fn section(table_id: u8, id_ext: u16, version: u8, body: &[u8]) -> Vec<u8> {
    let section_length = 5 + body.len() + 4;
    let mut s = vec![
        table_id,
        0xB0 | ((section_length >> 8) as u8 & 0x0F),
        section_length as u8,
        (id_ext >> 8) as u8,
        id_ext as u8,
        0xC1 | ((version & 0x1F) << 1),
        0x00,
        0x00,
    ];
    s.extend_from_slice(body);
    let crc = crc32_mpeg(&s);
    s.extend_from_slice(&crc.to_be_bytes());
    s
}

/// A PAT section listing `programs` as `(program_number, pmt_pid)`.
pub fn pat_section(programs: &[(u16, u16)]) -> Vec<u8> {
    let mut body = Vec::new();
    for &(number, pid) in programs {
        body.extend_from_slice(&number.to_be_bytes());
        body.extend_from_slice(&(0xE000 | pid).to_be_bytes());
    }
    section(0x00, 1, 0, &body)
}

/// A PMT section for `program` with `streams`; the PCR is on the first stream.
pub fn pmt_section(program: u16, version: u8, streams: &[Es]) -> Vec<u8> {
    let pcr_pid = streams.first().map_or(0x1FFF, |e| e.pid);
    let mut body = Vec::new();
    body.extend_from_slice(&(0xE000 | pcr_pid).to_be_bytes());
    body.extend_from_slice(&0xF000u16.to_be_bytes());
    for es in streams {
        body.push(es.stream_type);
        body.extend_from_slice(&(0xE000 | es.pid).to_be_bytes());
        body.extend_from_slice(&(0xF000 | es.descriptors.len() as u16).to_be_bytes());
        body.extend_from_slice(&es.descriptors);
    }
    section(0x02, program, version, &body)
}

/// Encodes a 33-bit PTS in the 5-byte PES form with the `0010` prefix.
pub fn encode_pts(pts: u64) -> [u8; 5] {
    let pts = pts & 0x1_FFFF_FFFF;
    [
        0x21 | (((pts >> 30) as u8 & 0x07) << 1),
        (pts >> 22) as u8,
        0x01 | (((pts >> 15) as u8) << 1),
        (pts >> 7) as u8,
        0x01 | ((pts as u8) << 1),
    ]
}

/// A PES packet: start code, `stream_id`, length (0 for video, which may exceed 65535),
/// optional PTS, then `payload`.
pub fn pes(stream_id: u8, pts: Option<u64>, payload: &[u8]) -> Vec<u8> {
    let header_len = if pts.is_some() { 5 } else { 0 };
    let length = 3 + header_len + payload.len();
    let length_field = if (0xE0..=0xEF).contains(&stream_id) || length > 0xFFFF {
        0
    } else {
        length as u16
    };
    let mut p = vec![0x00, 0x00, 0x01, stream_id];
    p.extend_from_slice(&length_field.to_be_bytes());
    p.push(0x80);
    p.push(if pts.is_some() { 0x80 } else { 0x00 });
    p.push(header_len as u8);
    if let Some(pts) = pts {
        p.extend_from_slice(&encode_pts(pts));
    }
    p.extend_from_slice(payload);
    p
}

/// Splits `payload` into 188-byte packets on `pid`, keeping one continuity counter per PID.
#[derive(Debug, Default, Clone)]
pub struct Packetizer {
    counters: HashMap<u16, u8>,
}

impl Packetizer {
    pub fn new() -> Self {
        Self::default()
    }

    fn next_cc(&mut self, pid: u16) -> u8 {
        let cc = self.counters.entry(pid).or_insert(0);
        let now = *cc;
        *cc = (*cc + 1) & 0x0F;
        now
    }

    /// Packets carrying `payload` (a PES packet, or a PSI section after a pointer field).
    /// The first packet has the payload-start flag; with `random_access` it also carries an
    /// adaptation field with the random-access flag. `scrambled` sets the scrambling bits.
    pub fn packets(
        &mut self,
        pid: u16,
        payload: &[u8],
        random_access: bool,
        scrambled: bool,
    ) -> Vec<u8> {
        let mut out = Vec::with_capacity((payload.len() / 184 + 1) * PACKET_LEN);
        let mut rest = payload;
        let mut first = true;
        loop {
            let flags = (first && random_access).then_some(0x40u8);
            // Room for payload: 184 minus the adaptation field (length byte, flags, stuffing).
            let min_af = if flags.is_some() { 2 } else { 0 };
            let take = rest.len().min(184 - min_af);
            let af_total = 184 - take; // bytes of adaptation field including its length byte
            let mut p = Vec::with_capacity(PACKET_LEN);
            let cc = self.next_cc(pid);
            let afc: u8 = if af_total > 0 { 0x30 } else { 0x10 };
            p.push(0x47);
            p.push(((first as u8) << 6) | ((pid >> 8) as u8 & 0x1F));
            p.push(pid as u8);
            p.push(((scrambled as u8) << 7) | afc | cc);
            if af_total > 0 {
                let af_len = af_total - 1;
                p.push(af_len as u8);
                if af_len > 0 {
                    p.push(flags.unwrap_or(0));
                    p.resize(p.len() + af_len - 1, 0xFF);
                }
            }
            p.extend_from_slice(&rest[..take]);
            debug_assert_eq!(p.len(), PACKET_LEN);
            out.extend_from_slice(&p);
            rest = &rest[take..];
            first = false;
            if rest.is_empty() {
                break;
            }
        }
        out
    }

    /// One PSI section in packets (pointer field 0, then the section).
    pub fn psi(&mut self, pid: u16, section: &[u8]) -> Vec<u8> {
        let mut payload = vec![0x00];
        payload.extend_from_slice(section);
        self.packets(pid, &payload, false, false)
    }
}

/// Bytes that never contain `0x00` runs or `0x47`, so they form no start code or sync byte.
fn filler(len: usize, seed: usize) -> impl Iterator<Item = u8> {
    (0..len).map(move |i| match ((i + seed) % 250 + 1) as u8 {
        0x47 => 0x48,
        b => b,
    })
}

/// A tiny H.264 access unit in Annex B form: access unit delimiter, then SPS, PPS and an IDR
/// slice (`idr`), or a non-IDR slice; padded to about `size` bytes.
pub fn h264_access_unit(idr: bool, size: usize) -> Vec<u8> {
    let mut au = vec![0, 0, 0, 1, 0x09, 0xF0];
    if idr {
        au.extend_from_slice(&[0, 0, 0, 1, 0x67, 0x42, 0xC0, 0x1E, 0xD9, 0x00, 0xF0]);
        au.extend_from_slice(&[0, 0, 0, 1, 0x68, 0xCE, 0x3C, 0x80]);
        au.extend_from_slice(&[0, 0, 0, 1, 0x65, 0x88, 0x84]);
    } else {
        au.extend_from_slice(&[0, 0, 0, 1, 0x41, 0x9A, 0x02]);
    }
    let pad = size.saturating_sub(au.len());
    au.extend(filler(pad, idr as usize));
    au
}

/// One ADTS AAC-LC frame (48 kHz, stereo) with `payload_len` bytes after the 7-byte header.
pub fn adts_frame(payload_len: usize) -> Vec<u8> {
    let len = 7 + payload_len;
    let mut f = vec![
        0xFF,
        0xF1,
        0x4C,
        0x80 | ((len >> 11) as u8 & 0x03),
        (len >> 3) as u8,
        ((len as u8 & 0x07) << 5) | 0x1F,
        0xFC,
    ];
    f.extend(filler(payload_len, 7));
    f
}

/// One MPEG-1 audio frame: layer 3 at 128 kbit/s and 44.1 kHz (417 bytes), or layer 2 at
/// 192 kbit/s and 48 kHz (576 bytes).
pub fn mpeg_audio_frame(layer: u8) -> Vec<u8> {
    let (header, len) = match layer {
        2 => ([0xFF, 0xFD, 0xA4, 0x44], 576),
        _ => ([0xFF, 0xFB, 0x90, 0x44], 417),
    };
    let mut f = header.to_vec();
    f.extend(filler(len - 4, 3));
    f
}

/// An AC-3 sync frame header followed by filler (`size` bytes in all).
pub fn ac3_frame(size: usize) -> Vec<u8> {
    let mut f = vec![0x0B, 0x77];
    f.extend(filler(size.saturating_sub(2), 11));
    f
}

/// `len` bytes of junk with no sync byte, for streams that start mid-packet.
pub fn junk(len: usize) -> Vec<u8> {
    filler(len, 0).collect()
}

/// An ID3v2 tag of `body_len` zero bytes (as some servers put before a stream).
pub fn id3_tag(body_len: usize) -> Vec<u8> {
    let mut t = b"ID3\x04\x00\x00".to_vec();
    let n = body_len as u32;
    t.extend_from_slice(&[
        (n >> 21) as u8 & 0x7F,
        (n >> 14) as u8 & 0x7F,
        (n >> 7) as u8 & 0x7F,
        n as u8 & 0x7F,
    ]);
    t.resize(t.len() + body_len, 0);
    t
}

/// The same packets as 192-byte packets (a 4-byte time code before each), as in M2TS files.
pub fn to_192(ts: &[u8]) -> Vec<u8> {
    ts.chunks(PACKET_LEN)
        .flat_map(|p| {
            [0x00, 0x00, 0x00, 0x00]
                .into_iter()
                .chain(p.iter().copied())
        })
        .collect()
}

/// The same packets as 204-byte packets (16 parity bytes after each).
pub fn to_204(ts: &[u8]) -> Vec<u8> {
    ts.chunks(PACKET_LEN)
        .flat_map(|p| p.iter().copied().chain(std::iter::repeat_n(0x00, 16)))
        .collect()
}

/// Packets of `ts` whose PID is `pid`.
pub fn packets_of(ts: &[u8], pid: u16) -> impl Iterator<Item = &[u8]> {
    ts.chunks(PACKET_LEN).filter(move |p| {
        p.len() == PACKET_LEN && (((p[1] as u16 & 0x1F) << 8) | p[2] as u16) == pid
    })
}

/// An endless-stream generator: a program with optional video and any audio tracks, at 25
/// frames per second, with PAT and PMT before every IDR picture (and every 2 s of audio for
/// sound-only streams).
#[derive(Debug, Clone)]
pub struct TsStream {
    streams: Vec<Es>,
    packetizer: Packetizer,
    /// PTS of the next video frame (90 kHz).
    pub video_pts: u64,
    /// PTS of the next audio frame of each audio track.
    audio_pts: Vec<u64>,
    /// Video frames between IDR pictures.
    pub gop: u64,
    /// Bytes per video access unit.
    pub frame_bytes: usize,
    /// Scrambling bits on elementary-stream packets.
    pub scrambled: bool,
    /// Random-access flag in the adaptation field of IDR pictures.
    pub flag_random_access: bool,
    frames: u64,
    pmt_version: u8,
}

impl TsStream {
    /// A program with `streams`, listed in this order in the PMT.
    pub fn new(streams: Vec<Es>) -> Self {
        let audio_count = streams.iter().filter(|e| e.is_audio()).count();
        let start = 900_000; // 10 s, so PTS stay positive
        Self {
            streams,
            packetizer: Packetizer::new(),
            video_pts: start,
            audio_pts: vec![start; audio_count],
            gop: 50,
            frame_bytes: 4_000,
            scrambled: false,
            flag_random_access: true,
            frames: 0,
            pmt_version: 0,
        }
    }

    /// H.264 video and AAC sound, the common case (and the user's channel in 010).
    pub fn h264_aac() -> Self {
        Self::new(vec![
            Es::new(st::H264, VIDEO_PID),
            Es::new(st::AAC_ADTS, AUDIO_PID),
        ])
    }

    /// Video of `stream_type` (the payload is the same dummy data) and AAC sound.
    pub fn video_aac(stream_type: u8) -> Self {
        Self::new(vec![
            Es::new(stream_type, VIDEO_PID),
            Es::new(st::AAC_ADTS, AUDIO_PID),
        ])
    }

    /// Sound only, of `stream_type`.
    pub fn audio_only(stream_type: u8) -> Self {
        Self::new(vec![Es::new(stream_type, AUDIO_PID)])
    }

    /// Starts the clocks at `pts` (for 33-bit wrap tests).
    pub fn starting_at(mut self, pts: u64) -> Self {
        self.video_pts = pts;
        self.audio_pts.iter_mut().for_each(|p| *p = pts);
        self
    }

    /// Moves every clock forward by `ticks`, as when a server's clock jumps.
    pub fn jump(&mut self, ticks: u64) {
        self.video_pts += ticks;
        self.audio_pts.iter_mut().for_each(|p| *p += ticks);
    }

    pub fn streams(&self) -> &[Es] {
        &self.streams
    }

    /// Replaces the PMT's streams; the next PSI carries a new PMT version (for "a later PMT
    /// changes the video type").
    pub fn change_streams(&mut self, streams: Vec<Es>) {
        self.streams = streams;
        self.pmt_version = (self.pmt_version + 1) & 0x1F;
        let audio_count = self.streams.iter().filter(|e| e.is_audio()).count();
        let pts = self.video_pts;
        self.audio_pts.resize(audio_count, pts);
    }

    /// PAT and PMT packets.
    pub fn psi(&mut self) -> Vec<u8> {
        let mut out = self
            .packetizer
            .psi(PAT_PID, &pat_section(&[(PROGRAM, PMT_PID)]));
        let pmt = pmt_section(PROGRAM, self.pmt_version, &self.streams);
        out.extend(self.packetizer.psi(PMT_PID, &pmt));
        out
    }

    fn audio_frame(es: &Es) -> (u8, Vec<u8>, u64) {
        match es.stream_type {
            st::MPEG1_AUDIO | st::MPEG2_AUDIO => {
                (0xC0, mpeg_audio_frame(2), MPEG_AUDIO_FRAME_TICKS)
            }
            st::AAC_ADTS => (0xC0, adts_frame(370), AAC_FRAME_TICKS),
            st::AAC_LATM => (
                0xC0,
                vec![0x56, 0xE0, 0x00]
                    .into_iter()
                    .chain(filler(370, 5))
                    .collect(),
                AAC_FRAME_TICKS,
            ),
            _ => (0xBD, ac3_frame(768), 2_880),
        }
    }

    /// The next unit: for video streams one picture (PSI first if it is an IDR) followed by
    /// the audio frames that fall before the next picture; for sound-only streams one frame
    /// of each audio track.
    pub fn next_unit(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        let video = self.streams.iter().find(|e| e.is_video()).cloned();
        let audio: Vec<Es> = self
            .streams
            .iter()
            .filter(|e| e.is_audio())
            .cloned()
            .collect();
        let scrambled = self.scrambled;
        match video {
            Some(v) => {
                let idr = self.frames.is_multiple_of(self.gop.max(1));
                if idr {
                    out.extend(self.psi());
                }
                let au = h264_access_unit(idr, self.frame_bytes);
                let packet = pes(0xE0, Some(self.video_pts), &au);
                let ra = idr && self.flag_random_access;
                out.extend(self.packetizer.packets(v.pid, &packet, ra, scrambled));
                self.video_pts += FRAME_TICKS;
                for (i, es) in audio.iter().enumerate() {
                    while self.audio_pts[i] < self.video_pts {
                        let (sid, frame, ticks) = Self::audio_frame(es);
                        let packet = pes(sid, Some(self.audio_pts[i]), &frame);
                        out.extend(self.packetizer.packets(es.pid, &packet, false, scrambled));
                        self.audio_pts[i] += ticks;
                    }
                }
            }
            None => {
                // PSI about every 2 s of sound.
                let first_pts = self.audio_pts.first().copied().unwrap_or(0);
                if self.frames.is_multiple_of(100) {
                    out.extend(self.psi());
                }
                for (i, es) in audio.iter().enumerate() {
                    let (sid, frame, ticks) = Self::audio_frame(es);
                    let packet = pes(sid, Some(self.audio_pts[i]), &frame);
                    out.extend(self.packetizer.packets(es.pid, &packet, false, scrambled));
                    self.audio_pts[i] += ticks;
                }
                self.video_pts = self.audio_pts.first().copied().unwrap_or(first_pts);
            }
        }
        self.frames += 1;
        out
    }

    /// About `seconds` of stream.
    pub fn seconds(&mut self, seconds: f64) -> Vec<u8> {
        let end = self.video_pts + (seconds * 90_000.0) as u64;
        let mut out = Vec::new();
        while self.video_pts < end {
            out.extend(self.next_unit());
        }
        out
    }
}

/// An endless plain audio stream (internet radio, research.md R5): MP3 or ADTS-AAC frames.
#[derive(Debug, Clone)]
pub struct AudioStream {
    pub mp3: bool,
}

impl AudioStream {
    /// About `seconds` of frames.
    pub fn seconds(&self, seconds: f64) -> Vec<u8> {
        let (frame, ticks) = if self.mp3 {
            (mpeg_audio_frame(3), 2_351.0) // 1152 samples at 44.1 kHz
        } else {
            (adts_frame(370), AAC_FRAME_TICKS as f64)
        };
        let n = ((seconds * 90_000.0) / ticks).ceil() as usize;
        frame.repeat(n)
    }
}
