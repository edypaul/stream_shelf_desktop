//! MPEG transport streams (010 research.md R4): finding packet sync, reading the PAT and PMT,
//! deciding which formats the web engine can play, PES timestamps and random-access points.
//!
//! Everything here is bounded parsing over byte slices: no I/O, no Tauri types (constitution
//! Principle V). Malformed or truncated data is refused, never a panic.

use std::time::Duration;

/// Size of one transport-stream packet. 192- and 204-byte packets are not accepted (R4).
pub const PACKET_LEN: usize = 188;

/// First byte of every transport-stream packet.
pub const SYNC_BYTE: u8 = 0x47;

/// data-model.md `PMT_READ_CAP`: the most bytes read at start, or in a check, to find the PAT
/// and the PMT (R4, R8). No PMT within this many bytes → generic `unsupported`.
pub const PMT_READ_CAP: usize = 2 * 1024 * 1024;

/// The 90 kHz clock of PES timestamps, as a duration per tick count.
pub fn pts_duration(ticks: u64) -> Duration {
    Duration::from_micros(ticks.saturating_mul(1_000_000) / 90_000)
}

/// How far into the data (after an optional ID3 tag) packet sync is looked for (R4).
pub const SYNC_SEARCH: usize = 8 * 1024;

/// Packets in a row, 188 bytes apart, that prove sync (R4).
pub const SYNC_PACKETS: usize = 3;

/// Whether MPEG audio (MP2/MP3, stream types 0x03/0x04) counts as playable. R4's risk:
/// T021 checks it on Windows; if the web engine can't decode it, this becomes false.
pub const MPEG_AUDIO_PLAYABLE: bool = true;

/// Most programs of a PAT whose PMTs are waited for.
pub const MAX_PROGRAMS: usize = 16;

/// Longest PSI section (ISO/IEC 13818-1: `section_length` ≤ 1021).
const MAX_SECTION: usize = 3 + 1021;

/// The result of looking for packet sync at the start of a stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncSearch {
    /// Packets start at this offset.
    Found(usize),
    /// Not enough data yet to decide.
    NeedMore,
    /// Not a transport stream of 188-byte packets.
    NotTs,
}

/// Looks for [`SYNC_PACKETS`] sync bytes 188 bytes apart within the first [`SYNC_SEARCH`]
/// bytes after an optional ID3 tag, so junk or a cut packet before them is skipped.
pub fn find_sync(bytes: &[u8]) -> SyncSearch {
    if bytes.len() < 10 && bytes.starts_with(&b"ID3"[..bytes.len().min(3)]) && !bytes.is_empty() {
        return SyncSearch::NeedMore;
    }
    let start = crate::validation::sniff::id3_len(bytes).unwrap_or(0);
    if start > PMT_READ_CAP {
        return SyncSearch::NotTs;
    }
    let span = (SYNC_PACKETS - 1) * PACKET_LEN;
    let limit = start + SYNC_SEARCH;
    let last = bytes.len().saturating_sub(span).min(limit);
    for o in start..last {
        if (0..SYNC_PACKETS).all(|k| bytes[o + k * PACKET_LEN] == SYNC_BYTE) {
            return SyncSearch::Found(o);
        }
    }
    if bytes.len() >= limit + span {
        SyncSearch::NotTs
    } else {
        SyncSearch::NeedMore
    }
}

/// One 188-byte packet's header fields and payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Packet<'a> {
    pub pid: u16,
    /// Payload unit start: a PES packet or a PSI section begins here.
    pub start: bool,
    /// Transport scrambling bits set.
    pub scrambled: bool,
    /// Adaptation field's random-access flag.
    pub random_access: bool,
    pub continuity: u8,
    pub payload: &'a [u8],
}

/// Parses one packet; `None` if it is not 188 bytes, lacks the sync byte, or its
/// adaptation field is malformed.
pub fn parse_packet(p: &[u8]) -> Option<Packet<'_>> {
    if p.len() != PACKET_LEN || p[0] != SYNC_BYTE {
        return None;
    }
    let afc = (p[3] >> 4) & 0x03;
    if afc == 0 {
        return None;
    }
    let (random_access, payload_at) = if afc & 0x02 != 0 {
        let len = p[4] as usize;
        let max = if afc == 0x03 { 182 } else { 183 };
        if len > max {
            return None;
        }
        (len > 0 && p[5] & 0x40 != 0, 5 + len)
    } else {
        (false, 4)
    };
    let payload: &[u8] = if afc & 0x01 != 0 {
        &p[payload_at..]
    } else {
        &[]
    };
    Some(Packet {
        pid: ((p[1] as u16 & 0x1F) << 8) | p[2] as u16,
        start: p[1] & 0x40 != 0,
        scrambled: p[3] & 0xC0 != 0,
        random_access,
        continuity: p[3] & 0x0F,
        payload,
    })
}

/// Turns arbitrary chunks into aligned 188-byte packets, finding sync first and again if it
/// is lost. Holds at most one partial packet (plus the sync search window while searching).
#[derive(Debug, Default)]
pub struct PacketReader {
    buf: Vec<u8>,
    synced: bool,
    /// Bytes thrown away while looking for sync.
    pub skipped: u64,
}

impl PacketReader {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds `chunk`; calls `each` for every complete packet. Returns false when sync can't
    /// be found within the search window (not a transport stream).
    pub fn push(&mut self, chunk: &[u8], mut each: impl FnMut(&[u8])) -> bool {
        self.buf.extend_from_slice(chunk);
        let mut pos = 0;
        loop {
            if !self.synced {
                match find_sync(&self.buf[pos..]) {
                    SyncSearch::Found(o) => {
                        pos += o;
                        self.skipped += o as u64;
                        self.synced = true;
                    }
                    SyncSearch::NeedMore => break,
                    SyncSearch::NotTs => {
                        self.buf.clear();
                        return false;
                    }
                }
            }
            while self.buf.len() - pos >= PACKET_LEN {
                if self.buf[pos] != SYNC_BYTE {
                    self.synced = false;
                    break;
                }
                each(&self.buf[pos..pos + PACKET_LEN]);
                pos += PACKET_LEN;
            }
            if self.synced {
                break;
            }
        }
        self.buf.drain(..pos);
        true
    }
}

/// Video formats by PMT stream type (R4's table).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoCodec {
    H264,
    Hevc,
    Mpeg2,
    Mpeg4,
    Other(u8),
}

/// Audio formats by PMT stream type and descriptors (R4's table).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioCodec {
    Aac,
    MpegAudio,
    Ac3,
    Eac3,
    Latm,
}

impl VideoCodec {
    pub fn playable(self) -> bool {
        self == Self::H264
    }

    /// Plain name for messages (R7).
    pub fn name(self) -> &'static str {
        match self {
            Self::H264 => "H.264 video",
            Self::Hevc => "H.265 (HEVC) video",
            Self::Mpeg2 => "MPEG-2 video",
            Self::Mpeg4 => "MPEG-4 video",
            Self::Other(_) => "an unusual video format",
        }
    }
}

impl AudioCodec {
    pub fn playable(self) -> bool {
        match self {
            Self::Aac => true,
            Self::MpegAudio => MPEG_AUDIO_PLAYABLE,
            Self::Ac3 | Self::Eac3 | Self::Latm => false,
        }
    }

    /// Plain name for the sound note (R6).
    pub fn name(self) -> &'static str {
        match self {
            Self::Aac => "AAC audio",
            Self::MpegAudio => "MP2 audio",
            Self::Ac3 => "AC-3 (Dolby Digital) audio",
            Self::Eac3 => "E-AC-3 (Dolby Digital Plus) audio",
            Self::Latm => "AAC-LATM audio",
        }
    }
}

/// One elementary stream listed in a PMT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EsInfo {
    pub stream_type: u8,
    pub pid: u16,
    pub descriptors: Vec<u8>,
}

/// What an elementary stream is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EsKind {
    Video(VideoCodec),
    Audio(AudioCodec),
    /// Subtitles, teletext, metadata, cues: not offered to the player.
    Ignored,
}

/// `(tag, body)` of each well-formed descriptor in `d`.
fn descriptors(d: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    let mut rest = d;
    std::iter::from_fn(move || {
        if rest.len() < 2 || rest.len() < 2 + rest[1] as usize {
            return None;
        }
        let (tag, len) = (rest[0], rest[1] as usize);
        let body = &rest[2..2 + len];
        rest = &rest[2 + len..];
        Some((tag, body))
    })
}

impl EsInfo {
    /// R4's decision table.
    pub fn kind(&self) -> EsKind {
        use AudioCodec as A;
        use VideoCodec as V;
        match self.stream_type {
            0x1B => EsKind::Video(V::H264),
            0x24 => EsKind::Video(V::Hevc),
            0x01 | 0x02 => EsKind::Video(V::Mpeg2),
            0x10 => EsKind::Video(V::Mpeg4),
            // MVC, SVC, JPEG 2000, VVC, AVS, Dirac, VC-1 and other picture formats.
            t @ (0x1E | 0x1F | 0x20 | 0x21 | 0x23 | 0x33 | 0x42 | 0xD1 | 0xEA) => {
                EsKind::Video(V::Other(t))
            }
            0x0F => EsKind::Audio(A::Aac),
            0x03 | 0x04 => EsKind::Audio(A::MpegAudio),
            0x81 => EsKind::Audio(A::Ac3),
            0x87 => EsKind::Audio(A::Eac3),
            0x11 => EsKind::Audio(A::Latm),
            0x06 => descriptors(&self.descriptors)
                .find_map(|(tag, body)| match (tag, body) {
                    (0x6A, _) | (0x05, b"AC-3") => Some(EsKind::Audio(A::Ac3)),
                    (0x7A, _) | (0x05, b"EAC3") => Some(EsKind::Audio(A::Eac3)),
                    _ => None,
                })
                .unwrap_or(EsKind::Ignored),
            _ => EsKind::Ignored,
        }
    }
}

/// A parsed program map table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pmt {
    pub program: u16,
    pub version: u8,
    pub pcr_pid: u16,
    pub streams: Vec<EsInfo>,
}

/// CRC-32/MPEG-2 of PSI sections (over a whole section with its CRC it gives 0).
pub fn crc32(data: &[u8]) -> u32 {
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

/// Checks a long-form section of `table_id` and returns `(id_ext, version, body)`.
fn section_body(section: &[u8], table_id: u8) -> Option<(u16, u8, &[u8])> {
    if section.len() < 3 || section[0] != table_id || section[1] & 0x80 == 0 {
        return None;
    }
    let total = 3 + (((section[1] as usize) & 0x0F) << 8 | section[2] as usize);
    if !(3 + 9..=MAX_SECTION).contains(&total) || section.len() < total {
        return None;
    }
    let s = &section[..total];
    if crc32(s) != 0 || s[5] & 0x01 == 0 {
        return None;
    }
    Some((
        u16::from_be_bytes([s[3], s[4]]),
        (s[5] >> 1) & 0x1F,
        &s[8..total - 4],
    ))
}

/// Parses a complete PAT section (with its CRC) into `(program_number, pmt_pid)`, leaving
/// out program 0 (the network table).
pub fn parse_pat(section: &[u8]) -> Option<Vec<(u16, u16)>> {
    let (_, _, body) = section_body(section, 0x00)?;
    if body.len() % 4 != 0 {
        return None;
    }
    Some(
        body.chunks(4)
            .map(|e| {
                (
                    u16::from_be_bytes([e[0], e[1]]),
                    u16::from_be_bytes([e[2], e[3]]) & 0x1FFF,
                )
            })
            .filter(|&(n, _)| n != 0)
            .collect(),
    )
}

/// Parses a complete PMT section (with its CRC).
pub fn parse_pmt(section: &[u8]) -> Option<Pmt> {
    let (program, version, body) = section_body(section, 0x02)?;
    if body.len() < 4 {
        return None;
    }
    let pcr_pid = u16::from_be_bytes([body[0], body[1]]) & 0x1FFF;
    let info_len = (u16::from_be_bytes([body[2], body[3]]) & 0x0FFF) as usize;
    let mut i = 4 + info_len;
    if i > body.len() {
        return None;
    }
    let mut streams = Vec::new();
    while i < body.len() {
        if i + 5 > body.len() {
            return None;
        }
        let es_len = (u16::from_be_bytes([body[i + 3], body[i + 4]]) & 0x0FFF) as usize;
        if i + 5 + es_len > body.len() {
            return None;
        }
        streams.push(EsInfo {
            stream_type: body[i],
            pid: u16::from_be_bytes([body[i + 1], body[i + 2]]) & 0x1FFF,
            descriptors: body[i + 5..i + 5 + es_len].to_vec(),
        });
        i += 5 + es_len;
    }
    Some(Pmt {
        program,
        version,
        pcr_pid,
        streams,
    })
}

fn build_section(table_id: u8, id_ext: u16, version: u8, body: &[u8]) -> Vec<u8> {
    let section_length = 5 + body.len() + 4;
    let mut s = Vec::with_capacity(3 + section_length);
    s.push(table_id);
    s.push(0xB0 | ((section_length >> 8) as u8 & 0x0F));
    s.push(section_length as u8);
    s.extend_from_slice(&id_ext.to_be_bytes());
    s.push(0xC1 | ((version & 0x1F) << 1));
    s.extend_from_slice(&[0x00, 0x00]);
    s.extend_from_slice(body);
    let crc = crc32(&s);
    s.extend_from_slice(&crc.to_be_bytes());
    s
}

/// A PAT section naming only `program` at `pmt_pid` (segments carry it, R6).
pub fn pat_section(program: u16, pmt_pid: u16) -> Vec<u8> {
    let mut body = program.to_be_bytes().to_vec();
    body.extend_from_slice(&(0xE000 | pmt_pid).to_be_bytes());
    build_section(0x00, 1, 0, &body)
}

/// `pmt` written again with only the streams whose PID is in `keep` (R6: the engine is
/// offered only playable tracks), CRC recomputed.
pub fn pmt_section(pmt: &Pmt, keep: &[u16]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(&(0xE000 | pmt.pcr_pid).to_be_bytes());
    body.extend_from_slice(&0xF000u16.to_be_bytes());
    for es in pmt.streams.iter().filter(|e| keep.contains(&e.pid)) {
        body.push(es.stream_type);
        body.extend_from_slice(&(0xE000 | es.pid).to_be_bytes());
        body.extend_from_slice(&(0xF000 | es.descriptors.len() as u16).to_be_bytes());
        body.extend_from_slice(&es.descriptors);
    }
    build_section(0x02, pmt.program, pmt.version, &body)
}

/// One PSI section in packets on `pid` (pointer field 0, stuffing 0xFF); `continuity`
/// gives and advances the counter.
pub fn psi_packets(pid: u16, section: &[u8], continuity: &mut u8) -> Vec<u8> {
    let mut payload = Vec::with_capacity(section.len() + 1);
    payload.push(0x00);
    payload.extend_from_slice(section);
    let mut out = Vec::new();
    for (i, part) in payload.chunks(PACKET_LEN - 4).enumerate() {
        out.push(SYNC_BYTE);
        out.push((((i == 0) as u8) << 6) | ((pid >> 8) as u8 & 0x1F));
        out.push(pid as u8);
        out.push(0x10 | (*continuity & 0x0F));
        *continuity = (*continuity + 1) & 0x0F;
        out.extend_from_slice(part);
        out.resize(out.len() + (PACKET_LEN - 4 - part.len()), 0xFF);
    }
    out
}

/// The PTS of a PES packet starting at `payload`, if it has one.
pub fn pes_pts(payload: &[u8]) -> Option<u64> {
    if payload.len() < 14 || payload[..3] != [0, 0, 1] {
        return None;
    }
    // Stream IDs without the optional PES header.
    if matches!(
        payload[3],
        0xBC | 0xBE | 0xBF | 0xF0 | 0xF1 | 0xF2 | 0xF8 | 0xFF
    ) {
        return None;
    }
    if payload[6] & 0xC0 != 0x80 || payload[7] & 0x80 == 0 || payload[8] < 5 {
        return None;
    }
    let b = &payload[9..14];
    if !matches!(b[0] >> 4, 0x2 | 0x3) || b[0] & 1 == 0 || b[2] & 1 == 0 || b[4] & 1 == 0 {
        return None;
    }
    Some(
        (((b[0] as u64 >> 1) & 0x07) << 30)
            | ((b[1] as u64) << 22)
            | (((b[2] as u64) >> 1) << 15)
            | ((b[3] as u64) << 7)
            | ((b[4] as u64) >> 1),
    )
}

/// Ticks from `from` to `to` on the 33-bit PTS clock (wrapping).
pub fn pts_diff(from: u64, to: u64) -> u64 {
    to.wrapping_sub(from) & 0x1_FFFF_FFFF
}

/// Whether `packet` begins a random-access picture: the adaptation flag, or for H.264 an IDR
/// slice or SPS among the NAL units at the start of the picture's data (R2).
pub fn is_random_access(packet: &Packet<'_>, codec: VideoCodec) -> bool {
    if packet.random_access {
        return true;
    }
    if !packet.start || codec != VideoCodec::H264 {
        return false;
    }
    let p = packet.payload;
    if p.len() < 9 || p[..3] != [0, 0, 1] {
        return false;
    }
    let data = &p[(9 + p[8] as usize).min(p.len())..];
    data.windows(4)
        .any(|w| w[..3] == [0, 0, 1] && matches!(w[3] & 0x1F, 5 | 7))
}

/// The formats of the chosen program (data-model.md "Internal": `StreamFormats`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamFormats {
    pub program: u16,
    pub pmt_pid: u16,
    pub pmt: Pmt,
    /// The program's first video stream.
    pub video: Option<(u16, VideoCodec)>,
    /// Every audio stream, playable or not, in PMT order.
    pub audio: Vec<(u16, AudioCodec)>,
    /// Scrambling bits seen on the chosen video or audio.
    pub scrambled: bool,
}

/// What playback does with a transport stream (R4, R6, R7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Plays. `keep` lists the PIDs offered to the engine (video, then playable audio);
    /// `sound_note` names the sound format when the picture plays without sound.
    Play {
        video: bool,
        keep: Vec<u16>,
        sound_note: Option<&'static str>,
    },
    /// The picture can't be played; the name is the format's.
    UnsupportedVideo(&'static str),
    Protected,
    /// Nothing playable (for example sound only, in AC-3).
    Unsupported,
}

impl StreamFormats {
    fn from_pmt(pmt_pid: u16, pmt: &Pmt) -> Self {
        let mut video = None;
        let mut audio = Vec::new();
        for es in &pmt.streams {
            match es.kind() {
                EsKind::Video(c) if video.is_none() => video = Some((es.pid, c)),
                EsKind::Audio(c) => audio.push((es.pid, c)),
                _ => {}
            }
        }
        Self {
            program: pmt.program,
            pmt_pid,
            pmt: pmt.clone(),
            video,
            audio,
            scrambled: false,
        }
    }

    fn playable_video(&self) -> bool {
        self.video.is_some_and(|(_, c)| c.playable())
    }

    fn playable_audio(&self) -> Vec<u16> {
        self.audio
            .iter()
            .filter(|(_, c)| c.playable())
            .map(|&(pid, _)| pid)
            .collect()
    }

    /// The PID whose packets show whether the program is scrambled and has started.
    fn main_pid(&self) -> Option<u16> {
        self.video
            .map(|(pid, _)| pid)
            .or_else(|| self.playable_audio().first().copied())
            .or_else(|| self.audio.first().map(|&(pid, _)| pid))
    }

    pub fn decide(&self) -> Decision {
        if self.scrambled {
            return Decision::Protected;
        }
        let audio = self.playable_audio();
        match self.video {
            Some((pid, codec)) if codec.playable() => Decision::Play {
                video: true,
                sound_note: if audio.is_empty() {
                    self.audio.first().map(|(_, c)| c.name())
                } else {
                    None
                },
                keep: std::iter::once(pid).chain(audio).collect(),
            },
            Some((_, codec)) => Decision::UnsupportedVideo(codec.name()),
            None if !audio.is_empty() => Decision::Play {
                video: false,
                keep: audio,
                sound_note: None,
            },
            None => Decision::Unsupported,
        }
    }
}

/// 010 research.md R8: the PAT and PMTs in `bytes` read so far, or `None` when they don't
/// hold packet sync. Used by checks, which see the whole body at once.
pub fn psi_in(bytes: &[u8]) -> Option<PsiReader> {
    let SyncSearch::Found(at) = find_sync(bytes) else {
        return None;
    };
    let mut psi = PsiReader::new();
    PacketReader::new().push(&bytes[at..], |p| psi.push_packet(p));
    Some(psi)
}

/// Reads PAT and PMTs from packets until the program can be chosen (R4).
#[derive(Debug, Default)]
pub struct PsiReader {
    programs: Option<Vec<(u16, u16)>>,
    pmts: Vec<(u16, Pmt)>,
    sections: std::collections::HashMap<u16, Vec<u8>>,
    scrambled: std::collections::HashSet<u16>,
    seen: std::collections::HashSet<u16>,
}

impl PsiReader {
    pub fn new() -> Self {
        Self::default()
    }

    fn pmt_pids(&self) -> impl Iterator<Item = (u16, u16)> + '_ {
        self.programs.iter().flatten().take(MAX_PROGRAMS).copied()
    }

    /// The newest PMT read on `pmt_pid`.
    pub fn pmt(&self, pmt_pid: u16) -> Option<&Pmt> {
        self.pmts
            .iter()
            .find(|(p, _)| *p == pmt_pid)
            .map(|(_, pmt)| pmt)
    }

    /// Feeds one aligned packet.
    pub fn push_packet(&mut self, packet: &[u8]) {
        let Some(p) = parse_packet(packet) else {
            return;
        };
        self.seen.insert(p.pid);
        if p.scrambled {
            self.scrambled.insert(p.pid);
            return;
        }
        let is_psi = p.pid == 0 || self.pmt_pids().any(|(_, pid)| pid == p.pid);
        if !is_psi {
            return;
        }
        if p.start {
            let Some(&pointer) = p.payload.first() else {
                return;
            };
            let Some(rest) = p.payload.get(1 + pointer as usize..) else {
                return;
            };
            self.sections.insert(p.pid, rest.to_vec());
        } else if let Some(buf) = self.sections.get_mut(&p.pid) {
            if buf.len() > MAX_SECTION {
                self.sections.remove(&p.pid);
                return;
            }
            buf.extend_from_slice(p.payload);
        } else {
            return;
        }
        let Some(buf) = self.sections.get(&p.pid) else {
            return;
        };
        if buf.len() < 3 || buf[0] == 0xFF {
            if buf.first() == Some(&0xFF) {
                self.sections.remove(&p.pid);
            }
            return;
        }
        let total = 3 + (((buf[1] as usize) & 0x0F) << 8 | buf[2] as usize);
        if buf.len() < total {
            return;
        }
        let Some(buf) = self.sections.remove(&p.pid) else {
            return;
        };
        let section = &buf[..total];
        if p.pid == 0 {
            if let Some(programs) = parse_pat(section) {
                self.pmts
                    .retain(|(pid, _)| programs.iter().any(|&(_, p)| p == *pid));
                self.programs = Some(programs);
            }
        } else if let Some(pmt) = parse_pmt(section) {
            self.pmts.retain(|(pid, _)| *pid != p.pid);
            self.pmts.push((p.pid, pmt));
        }
    }

    /// The chosen program's formats once the PAT, the PMTs it lists (at most
    /// [`MAX_PROGRAMS`]) and a packet of the chosen video or audio have been seen.
    pub fn formats(&self) -> Option<StreamFormats> {
        let all_read = self.programs.is_some()
            && self
                .pmt_pids()
                .all(|(_, pid)| self.pmts.iter().any(|(p, _)| *p == pid));
        if !all_read {
            return None;
        }
        let f = self.formats_so_far()?;
        match f.main_pid() {
            Some(pid) if !self.seen.contains(&pid) => None,
            _ => Some(f),
        }
    }

    /// The choice from what has been read so far, even if some PMTs are missing (used at
    /// the read cap). `None` if no PMT was read. Choice (R4): the first program with
    /// playable video; else the first sound-only program with playable sound; else the
    /// first with video (its message names the format); else the first.
    pub fn formats_so_far(&self) -> Option<StreamFormats> {
        let candidates: Vec<StreamFormats> = self
            .pmt_pids()
            .filter_map(|(_, pid)| {
                self.pmts
                    .iter()
                    .find(|(p, _)| *p == pid)
                    .map(|(p, pmt)| StreamFormats::from_pmt(*p, pmt))
            })
            .collect();
        let pick = candidates
            .iter()
            .position(|f| f.playable_video())
            .or_else(|| {
                candidates
                    .iter()
                    .position(|f| f.video.is_none() && !f.playable_audio().is_empty())
            })
            .or_else(|| candidates.iter().position(|f| f.video.is_some()))
            .or(if candidates.is_empty() { None } else { Some(0) })?;
        let mut f = candidates.into_iter().nth(pick)?;
        f.scrambled = f
            .video
            .map(|(pid, _)| pid)
            .into_iter()
            .chain(f.audio.iter().map(|&(pid, _)| pid))
            .any(|pid| self.scrambled.contains(&pid));
        Some(f)
    }
}

/// Checks of the T002 test builder itself, so the parser tests (T004) start from streams
/// known to be well formed.
#[cfg(test)]
mod builder_checks {
    use super::*;
    use crate::playback::tsgen::{self, Es, TsStream, st};

    fn pid(p: &[u8]) -> u16 {
        ((p[1] as u16 & 0x1F) << 8) | p[2] as u16
    }

    #[test]
    fn crc32_matches_the_mpeg2_check_value() {
        assert_eq!(tsgen::crc32_mpeg(b"123456789"), 0x0376_E6E7);
    }

    #[test]
    fn sections_carry_a_valid_crc() {
        let pat = tsgen::pat_section(&[(1, tsgen::PMT_PID)]);
        let pmt = tsgen::pmt_section(
            1,
            0,
            &[
                Es::new(st::H264, tsgen::VIDEO_PID),
                Es::new(st::PRIVATE_PES, tsgen::AUDIO_PID).with_descriptor(tsgen::desc::AC3, &[0]),
            ],
        );
        // Over a whole section including its CRC, CRC-32/MPEG-2 leaves zero.
        assert_eq!(tsgen::crc32_mpeg(&pat), 0);
        assert_eq!(tsgen::crc32_mpeg(&pmt), 0);
        let len = (((pmt[1] as usize) & 0x0F) << 8) | pmt[2] as usize;
        assert_eq!(len + 3, pmt.len());
    }

    #[test]
    fn streams_are_aligned_packets_with_rising_counters() {
        let mut s = TsStream::h264_aac();
        s.frame_bytes = 1_500;
        let ts = s.seconds(4.0);
        assert_eq!(ts.len() % PACKET_LEN, 0);
        let mut last = std::collections::HashMap::new();
        for p in ts.chunks(PACKET_LEN) {
            assert_eq!(p[0], SYNC_BYTE);
            let cc = p[3] & 0x0F;
            if let Some(prev) = last.insert(pid(p), cc) {
                assert_eq!(cc, (prev + 1) & 0x0F, "continuity on PID {:#x}", pid(p));
            }
        }
        // Two IDR pictures in 4 s at the default 2 s GOP, each with the random-access flag.
        let ra = tsgen::packets_of(&ts, tsgen::VIDEO_PID)
            .filter(|p| p[3] & 0x20 != 0 && p[4] > 0 && p[5] & 0x40 != 0)
            .count();
        assert_eq!(ra, 2);
        assert_eq!(tsgen::packets_of(&ts, tsgen::PMT_PID).count(), 2);
        assert!(tsgen::packets_of(&ts, tsgen::AUDIO_PID).count() > 100);
    }

    #[test]
    fn pts_round_trips_through_the_pes_form() {
        for pts in [0u64, 900_000, 0x1_FFFF_FFFF, 0x1_2345_6789] {
            let b = tsgen::encode_pts(pts);
            let back = (((b[0] as u64 >> 1) & 0x07) << 30)
                | ((b[1] as u64) << 22)
                | (((b[2] as u64) >> 1) << 15)
                | ((b[3] as u64) << 7)
                | ((b[4] as u64) >> 1);
            assert_eq!(back, pts);
        }
    }

    #[test]
    fn variants_have_the_promised_shapes() {
        let ts = TsStream::h264_aac().seconds(0.5);
        let n = ts.len() / PACKET_LEN;
        assert_eq!(tsgen::to_192(&ts).len(), n * 192);
        assert_eq!(tsgen::to_204(&ts).len(), n * 204);
        assert!(!tsgen::junk(5_000).contains(&SYNC_BYTE));
        assert_eq!(&tsgen::id3_tag(10)[..3], b"ID3");
        let mut scrambled = TsStream::h264_aac();
        scrambled.scrambled = true;
        let ts = scrambled.seconds(0.5);
        assert!(tsgen::packets_of(&ts, tsgen::VIDEO_PID).all(|p| p[3] & 0xC0 == 0x80));
        assert!(tsgen::packets_of(&ts, tsgen::PMT_PID).all(|p| p[3] & 0xC0 == 0));
        let radio = TsStream::audio_only(st::AAC_ADTS).seconds(3.0);
        assert!(tsgen::packets_of(&radio, tsgen::PMT_PID).count() >= 1);
        assert_eq!(tsgen::packets_of(&radio, tsgen::VIDEO_PID).count(), 0);
        assert_eq!(pts_duration(90_000), Duration::from_secs(1));
    }
}

/// 010 T004: the parser and the format decision (research.md R2, R4), on generated streams.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::playback::tsgen::{
        self, AUDIO_PID, AUDIO2_PID, Es, PMT_PID, TsStream, VIDEO_PID, desc, st,
    };

    fn packets(ts: &[u8]) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        let mut reader = PacketReader::new();
        assert!(reader.push(ts, |p| out.push(p.to_vec())));
        out
    }

    fn read(ts: &[u8]) -> PsiReader {
        let mut psi = PsiReader::new();
        for p in packets(ts) {
            psi.push_packet(&p);
        }
        psi
    }

    fn decide(stream: TsStream) -> Decision {
        let mut stream = stream;
        read(&stream.seconds(0.5))
            .formats()
            .expect("formats")
            .decide()
    }

    fn es(stream_type: u8) -> EsInfo {
        EsInfo {
            stream_type,
            pid: 0x100,
            descriptors: Vec::new(),
        }
    }

    fn es_with(stream_type: u8, tag: u8, body: &[u8]) -> EsInfo {
        let mut d = vec![tag, body.len() as u8];
        d.extend_from_slice(body);
        EsInfo {
            stream_type,
            pid: 0x100,
            descriptors: d,
        }
    }

    // ---- sync ----

    #[test]
    fn sync_is_found_at_the_start_after_id3_after_junk_and_after_a_cut_packet() {
        let ts = TsStream::h264_aac().seconds(0.2);
        assert_eq!(find_sync(&ts), SyncSearch::Found(0));

        let mut tagged = tsgen::id3_tag(300);
        tagged.extend_from_slice(&ts);
        assert_eq!(find_sync(&tagged), SyncSearch::Found(310));

        let mut junked = tsgen::junk(1_000);
        junked.extend_from_slice(&ts);
        assert_eq!(find_sync(&junked), SyncSearch::Found(1_000));

        let cut = &ts[100..];
        assert_eq!(find_sync(cut), SyncSearch::Found(88));
    }

    #[test]
    fn no_sync_within_the_window_is_not_a_transport_stream() {
        let mut junked = tsgen::junk(SYNC_SEARCH + 10);
        junked.extend_from_slice(&TsStream::h264_aac().seconds(0.2));
        assert_eq!(find_sync(&junked), SyncSearch::NotTs);
        assert_eq!(
            find_sync(b"<html><body>not media</body></html>"),
            SyncSearch::NeedMore
        );
        assert_eq!(
            find_sync(&tsgen::junk(SYNC_SEARCH + 400)),
            SyncSearch::NotTs
        );
        // Only two packets so far: wait for the third.
        let ts = TsStream::h264_aac().seconds(0.2);
        assert_eq!(find_sync(&ts[..PACKET_LEN * 2]), SyncSearch::NeedMore);
    }

    #[test]
    fn packets_of_192_or_204_bytes_are_refused() {
        let ts = TsStream::h264_aac().seconds(0.5);
        assert_eq!(find_sync(&tsgen::to_192(&ts)), SyncSearch::NotTs);
        assert_eq!(find_sync(&tsgen::to_204(&ts)), SyncSearch::NotTs);
    }

    // ---- packets ----

    #[test]
    fn packet_headers_and_adaptation_fields_are_read() {
        let ts = TsStream::h264_aac().seconds(0.2);
        let all = packets(&ts);
        let pat = parse_packet(&all[0]).unwrap();
        assert_eq!(pat.pid, 0);
        assert!(pat.start);
        assert_eq!(pat.payload[0], 0, "pointer field");
        let first_video = all
            .iter()
            .map(|p| parse_packet(p).unwrap())
            .find(|p| p.pid == VIDEO_PID)
            .unwrap();
        assert!(first_video.start && first_video.random_access && !first_video.scrambled);
        assert_eq!(&first_video.payload[..3], &[0, 0, 1]);

        assert_eq!(parse_packet(&all[0][..187]), None);
        let mut bad_sync = all[0].clone();
        bad_sync[0] = 0x48;
        assert_eq!(parse_packet(&bad_sync), None);
        let mut bad_af = all[0].clone();
        bad_af[3] = 0x30;
        bad_af[4] = 184;
        assert_eq!(parse_packet(&bad_af), None);
        let mut reserved = all[0].clone();
        reserved[3] &= 0xCF;
        assert_eq!(parse_packet(&reserved), None);
    }

    #[test]
    fn the_reader_aligns_chunks_of_any_size_and_skips_junk() {
        let ts = TsStream::h264_aac().seconds(1.0);
        let whole = packets(&ts);
        let mut input = tsgen::junk(777);
        input.extend_from_slice(&ts);
        let mut reader = PacketReader::new();
        let mut got = Vec::new();
        for chunk in input.chunks(97) {
            assert!(reader.push(chunk, |p| got.push(p.to_vec())));
        }
        assert_eq!(got, whole);
        assert_eq!(reader.skipped, 777);
    }

    #[test]
    fn the_reader_finds_sync_again_after_garbage_mid_stream() {
        let mut s = TsStream::h264_aac();
        let a = s.seconds(0.5);
        let b = s.seconds(0.5);
        let mut input = a.clone();
        input.extend_from_slice(&tsgen::junk(50));
        input.extend_from_slice(&b);
        let mut got = 0;
        let mut reader = PacketReader::new();
        assert!(reader.push(&input, |p| {
            assert_eq!(p[0], SYNC_BYTE);
            got += 1;
        }));
        // Every packet of both parts except at most the ones overlapped by the search.
        let expected = (a.len() + b.len()) / PACKET_LEN;
        assert!(
            got >= expected - 2 && got <= expected,
            "{got} of {expected}"
        );
    }

    #[test]
    fn the_reader_gives_up_on_data_that_is_not_a_transport_stream() {
        let mut reader = PacketReader::new();
        let noise = tsgen::junk(SYNC_SEARCH + 1_000);
        assert!(!reader.push(&noise, |_| panic!("no packets")));
    }

    // ---- PSI ----

    #[test]
    fn pat_leads_to_the_pmt_and_its_streams() {
        let pat = tsgen::pat_section(&[(0, 0x10), (1, PMT_PID)]);
        assert_eq!(parse_pat(&pat), Some(vec![(1, PMT_PID)]));
        let pmt = tsgen::pmt_section(
            1,
            3,
            &[
                Es::new(st::H264, VIDEO_PID),
                Es::new(st::PRIVATE_PES, AUDIO_PID).with_descriptor(desc::AC3, &[0]),
            ],
        );
        let parsed = parse_pmt(&pmt).unwrap();
        assert_eq!(parsed.program, 1);
        assert_eq!(parsed.version, 3);
        assert_eq!(parsed.pcr_pid, VIDEO_PID);
        assert_eq!(parsed.streams.len(), 2);
        assert_eq!(parsed.streams[1].stream_type, st::PRIVATE_PES);
        assert_eq!(parsed.streams[1].descriptors, vec![desc::AC3, 1, 0]);
        assert_eq!(crc32(b"123456789"), 0x0376_E6E7);
    }

    #[test]
    fn damaged_sections_are_refused() {
        let pmt = tsgen::pmt_section(1, 0, &[Es::new(st::H264, VIDEO_PID)]);
        let mut bad_crc = pmt.clone();
        let last = bad_crc.len() - 1;
        bad_crc[last] ^= 1;
        assert_eq!(parse_pmt(&bad_crc), None);
        for n in 0..pmt.len() {
            assert_eq!(parse_pmt(&pmt[..n]), None, "truncated at {n}");
        }
        // A PAT is not a PMT and the other way round.
        let pat = tsgen::pat_section(&[(1, PMT_PID)]);
        assert_eq!(parse_pmt(&pat), None);
        assert_eq!(parse_pat(&pmt), None);
        // An ES entry whose descriptor length runs past the section.
        let body = [0xE1, 0x00, 0xF0, 0x00, st::H264, 0xE1, 0x00, 0xF0, 0x40];
        assert_eq!(parse_pmt(&tsgen::section(0x02, 1, 0, &body)), None);
    }

    #[test]
    fn random_bytes_never_panic() {
        let mut seed: u32 = 12345;
        let mut next = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as u8
        };
        for _ in 0..2_000 {
            let len = (next() as usize) * 2;
            let bytes: Vec<u8> = (0..len).map(|_| next()).collect();
            let _ = parse_pat(&bytes);
            let _ = parse_pmt(&bytes);
            let _ = pes_pts(&bytes);
            let mut p = bytes.clone();
            p.resize(PACKET_LEN, 0);
            p[0] = SYNC_BYTE;
            let _ = parse_packet(&p);
            let mut psi = PsiReader::new();
            psi.push_packet(&p);
            let _ = psi.formats_so_far();
        }
    }

    // ---- the decision table ----

    #[test]
    fn stream_types_follow_the_decision_table() {
        use AudioCodec as A;
        use VideoCodec as V;
        assert_eq!(es(st::H264).kind(), EsKind::Video(V::H264));
        assert_eq!(es(st::HEVC).kind(), EsKind::Video(V::Hevc));
        assert_eq!(es(st::MPEG1_VIDEO).kind(), EsKind::Video(V::Mpeg2));
        assert_eq!(es(st::MPEG2_VIDEO).kind(), EsKind::Video(V::Mpeg2));
        assert_eq!(es(st::MPEG4_VIDEO).kind(), EsKind::Video(V::Mpeg4));
        assert_eq!(es(0xEA).kind(), EsKind::Video(V::Other(0xEA)));
        assert_eq!(es(st::AAC_ADTS).kind(), EsKind::Audio(A::Aac));
        assert_eq!(es(st::MPEG1_AUDIO).kind(), EsKind::Audio(A::MpegAudio));
        assert_eq!(es(st::MPEG2_AUDIO).kind(), EsKind::Audio(A::MpegAudio));
        assert_eq!(es(st::AC3).kind(), EsKind::Audio(A::Ac3));
        assert_eq!(
            es_with(st::PRIVATE_PES, desc::AC3, &[0]).kind(),
            EsKind::Audio(A::Ac3)
        );
        assert_eq!(
            es_with(st::PRIVATE_PES, 0x05, b"AC-3").kind(),
            EsKind::Audio(A::Ac3)
        );
        assert_eq!(es(st::EAC3).kind(), EsKind::Audio(A::Eac3));
        assert_eq!(
            es_with(st::PRIVATE_PES, desc::EAC3, &[0]).kind(),
            EsKind::Audio(A::Eac3)
        );
        assert_eq!(
            es_with(st::PRIVATE_PES, 0x05, b"EAC3").kind(),
            EsKind::Audio(A::Eac3)
        );
        assert_eq!(es(st::AAC_LATM).kind(), EsKind::Audio(A::Latm));
        assert_eq!(es(st::METADATA).kind(), EsKind::Ignored);
        assert_eq!(es(0x86).kind(), EsKind::Ignored);
        assert_eq!(
            es_with(st::PRIVATE_PES, desc::SUBTITLING, &[0; 8]).kind(),
            EsKind::Ignored
        );
        assert_eq!(es(st::PRIVATE_PES).kind(), EsKind::Ignored);

        assert!(V::H264.playable());
        assert!(!V::Hevc.playable() && !V::Mpeg2.playable() && !V::Mpeg4.playable());
        assert_eq!(V::Hevc.name(), "H.265 (HEVC) video");
        assert_eq!(V::Mpeg2.name(), "MPEG-2 video");
        assert_eq!(V::Mpeg4.name(), "MPEG-4 video");
        assert_eq!(V::Other(0xEA).name(), "an unusual video format");
        assert!(A::Aac.playable());
        assert_eq!(A::MpegAudio.playable(), MPEG_AUDIO_PLAYABLE);
        assert!(!A::Ac3.playable() && !A::Eac3.playable() && !A::Latm.playable());
        assert_eq!(A::Ac3.name(), "AC-3 (Dolby Digital) audio");
        assert_eq!(A::Eac3.name(), "E-AC-3 (Dolby Digital Plus) audio");
        assert_eq!(A::Latm.name(), "AAC-LATM audio");
    }

    #[test]
    fn h264_with_aac_or_mpeg_audio_plays() {
        assert_eq!(
            decide(TsStream::h264_aac()),
            Decision::Play {
                video: true,
                keep: vec![VIDEO_PID, AUDIO_PID],
                sound_note: None
            }
        );
        let mp2 = TsStream::new(vec![
            Es::new(st::H264, VIDEO_PID),
            Es::new(st::MPEG2_AUDIO, AUDIO_PID),
        ]);
        assert_eq!(
            decide(mp2),
            Decision::Play {
                video: true,
                keep: vec![VIDEO_PID, AUDIO_PID],
                sound_note: None
            }
        );
    }

    #[test]
    fn unplayable_video_is_named() {
        for (t, name) in [
            (st::HEVC, "H.265 (HEVC) video"),
            (st::MPEG2_VIDEO, "MPEG-2 video"),
            (st::MPEG1_VIDEO, "MPEG-2 video"),
            (st::MPEG4_VIDEO, "MPEG-4 video"),
        ] {
            assert_eq!(
                decide(TsStream::video_aac(t)),
                Decision::UnsupportedVideo(name)
            );
        }
    }

    #[test]
    fn unplayable_sound_plays_the_picture_with_a_note() {
        let ac3_only = TsStream::new(vec![
            Es::new(st::H264, VIDEO_PID),
            Es::new(st::PRIVATE_PES, AUDIO_PID).with_descriptor(desc::AC3, &[0]),
        ]);
        assert_eq!(
            decide(ac3_only),
            Decision::Play {
                video: true,
                keep: vec![VIDEO_PID],
                sound_note: Some("AC-3 (Dolby Digital) audio")
            }
        );
        let both = TsStream::new(vec![
            Es::new(st::H264, VIDEO_PID),
            Es::new(st::AC3, AUDIO_PID),
            Es::new(st::AAC_ADTS, AUDIO2_PID),
        ]);
        assert_eq!(
            decide(both),
            Decision::Play {
                video: true,
                keep: vec![VIDEO_PID, AUDIO2_PID],
                sound_note: None
            }
        );
    }

    #[test]
    fn sound_only_streams_play_without_video_or_are_unsupported() {
        assert_eq!(
            decide(TsStream::audio_only(st::AAC_ADTS)),
            Decision::Play {
                video: false,
                keep: vec![AUDIO_PID],
                sound_note: None
            }
        );
        assert_eq!(decide(TsStream::audio_only(st::AC3)), Decision::Unsupported);
    }

    #[test]
    fn scrambled_streams_are_protected() {
        let mut s = TsStream::h264_aac();
        s.scrambled = true;
        assert_eq!(decide(s), Decision::Protected);
    }

    #[test]
    fn the_first_program_with_playable_video_is_chosen() {
        // Program 1: HEVC + AAC; program 2: H.264 + AAC; program 3: AAC only.
        let mut pk = tsgen::Packetizer::new();
        let mut ts = pk.psi(
            0,
            &tsgen::pat_section(&[(1, 0x1000), (2, 0x1001), (3, 0x1002)]),
        );
        let progs = [
            (
                1u16,
                0x1000u16,
                vec![Es::new(st::HEVC, 0x200), Es::new(st::AAC_ADTS, 0x201)],
            ),
            (
                2,
                0x1001,
                vec![Es::new(st::H264, 0x300), Es::new(st::AAC_ADTS, 0x301)],
            ),
            (3, 0x1002, vec![Es::new(st::AAC_ADTS, 0x401)]),
        ];
        for (n, pid, streams) in &progs {
            ts.extend(pk.psi(*pid, &tsgen::pmt_section(*n, 0, streams)));
        }
        for pid in [0x200, 0x201, 0x300, 0x301, 0x401] {
            ts.extend(pk.packets(
                pid,
                &tsgen::pes(0xE0, Some(900_000), &[1; 50]),
                false,
                false,
            ));
        }
        let f = read(&ts).formats().unwrap();
        assert_eq!((f.program, f.pmt_pid), (2, 0x1001));
        assert_eq!(
            f.decide(),
            Decision::Play {
                video: true,
                keep: vec![0x300, 0x301],
                sound_note: None
            }
        );

        // Without program 2: the sound-only program 3 plays, not HEVC.
        let without: Vec<u8> = packets(&ts)
            .into_iter()
            .filter(|p| {
                let pid = parse_packet(p).unwrap().pid;
                pid != 0x1001 && pid != 0x300 && pid != 0x301
            })
            .flatten()
            .collect();
        let mut psi = PsiReader::new();
        for p in packets(&without) {
            psi.push_packet(&p);
        }
        // Program 2's PMT never arrives, so only the so-far choice is available.
        assert_eq!(psi.formats(), None);
        let f = psi.formats_so_far().unwrap();
        assert_eq!(f.program, 3);
        assert_eq!(
            f.decide(),
            Decision::Play {
                video: false,
                keep: vec![0x401],
                sound_note: None
            }
        );
    }

    #[test]
    fn formats_wait_for_a_packet_of_the_chosen_stream() {
        let mut s = TsStream::h264_aac();
        let psi_only = s.psi();
        // Two packets are too few for the sync search, so feed them directly.
        let mut reader = PsiReader::new();
        for p in psi_only.chunks(PACKET_LEN) {
            reader.push_packet(p);
        }
        assert_eq!(reader.formats(), None);
        assert!(reader.formats_so_far().is_some());
        for p in packets(&s.next_unit()) {
            reader.push_packet(&p);
        }
        assert!(reader.formats().is_some());
        assert_eq!(PsiReader::new().formats_so_far(), None);
    }

    #[test]
    fn pmt_sections_spanning_packets_are_assembled() {
        // Enough streams that the PMT needs two packets.
        let streams: Vec<Es> = (0..40).map(|i| Es::new(st::AAC_ADTS, 0x500 + i)).collect();
        let pmt = tsgen::pmt_section(1, 0, &streams);
        assert!(pmt.len() > 184);
        let mut pk = tsgen::Packetizer::new();
        let mut ts = pk.psi(0, &tsgen::pat_section(&[(1, PMT_PID)]));
        ts.extend(pk.psi(PMT_PID, &pmt));
        ts.extend(pk.packets(0x500, &tsgen::pes(0xC0, Some(1), &[1; 10]), false, false));
        let f = read(&ts).formats().unwrap();
        assert_eq!(f.audio.len(), 40);
    }

    // ---- rewriting ----

    #[test]
    fn rewritten_tables_keep_only_the_chosen_streams() {
        let pmt = parse_pmt(&tsgen::pmt_section(
            7,
            2,
            &[
                Es::new(st::H264, VIDEO_PID),
                Es::new(st::AC3, AUDIO_PID),
                Es::new(st::AAC_ADTS, AUDIO2_PID),
            ],
        ))
        .unwrap();
        let section = pmt_section(&pmt, &[VIDEO_PID, AUDIO2_PID]);
        assert_eq!(crc32(&section), 0);
        let back = parse_pmt(&section).unwrap();
        assert_eq!(back.program, 7);
        assert_eq!(back.version, 2);
        assert_eq!(
            back.streams.iter().map(|e| e.pid).collect::<Vec<_>>(),
            vec![VIDEO_PID, AUDIO2_PID]
        );
        let pat = pat_section(7, PMT_PID);
        assert_eq!(parse_pat(&pat), Some(vec![(7, PMT_PID)]));

        let mut cc = 14;
        let pk = psi_packets(PMT_PID, &section, &mut cc);
        assert_eq!(pk.len(), PACKET_LEN);
        assert_eq!(cc, 15);
        let p = parse_packet(&pk).unwrap();
        assert!(p.start && p.pid == PMT_PID && p.continuity == 14);
        assert_eq!(parse_pmt(&p.payload[1..1 + section.len()]), Some(back));
    }

    // ---- timestamps and random access ----

    #[test]
    fn pes_timestamps_are_read_and_wrap() {
        assert_eq!(
            pes_pts(&tsgen::pes(0xE0, Some(900_000), &[1, 2])),
            Some(900_000)
        );
        assert_eq!(
            pes_pts(&tsgen::pes(0xE0, Some(0x1_FFFF_FFFF), &[])),
            Some(0x1_FFFF_FFFF)
        );
        assert_eq!(pes_pts(&tsgen::pes(0xE0, None, &[1, 2])), None);
        assert_eq!(pes_pts(&[0, 0, 1]), None);
        assert_eq!(pes_pts(&[0x47; 20]), None);
        assert_eq!(pts_diff(100, 400), 300);
        assert_eq!(pts_diff(0x1_FFFF_FF00, 0x100), 0x200);
        // Through a stream that wraps.
        let mut s = TsStream::h264_aac().starting_at(0x1_FFFF_FFFF - 3_600 * 5);
        let ts = s.seconds(1.0);
        let ptss: Vec<u64> = packets(&ts)
            .iter()
            .filter_map(|p| parse_packet(p))
            .filter(|p| p.pid == VIDEO_PID && p.start)
            .filter_map(|p| pes_pts(p.payload))
            .collect();
        assert_eq!(ptss.len(), 25);
        assert!(
            ptss.windows(2)
                .all(|w| pts_diff(w[0], w[1]) == tsgen::FRAME_TICKS)
        );
        assert!(ptss.last().unwrap() < &900_000, "wrapped");
    }

    #[test]
    fn random_access_comes_from_the_flag_or_an_h264_idr() {
        let starts = |s: &mut TsStream| -> Vec<bool> {
            packets(&s.seconds(4.0))
                .iter()
                .filter_map(|p| parse_packet(p))
                .filter(|p| p.pid == VIDEO_PID && p.start)
                .map(|p| is_random_access(&p, VideoCodec::H264))
                .collect()
        };
        let flagged = starts(&mut TsStream::h264_aac());
        assert_eq!(flagged.len(), 100);
        assert_eq!(flagged.iter().filter(|&&r| r).count(), 2);
        assert!(flagged[0] && flagged[50]);

        let mut unflagged = TsStream::h264_aac();
        unflagged.flag_random_access = false;
        assert_eq!(
            starts(&mut unflagged),
            flagged,
            "found from the IDR NAL unit"
        );

        // Without the flag, other codecs are not guessed from their data.
        let mut hevc = TsStream::video_aac(st::HEVC);
        hevc.flag_random_access = false;
        let none = packets(&hevc.seconds(2.0))
            .iter()
            .filter_map(|p| parse_packet(p))
            .filter(|p| p.pid == VIDEO_PID && p.start)
            .any(|p| is_random_access(&p, VideoCodec::Hevc));
        assert!(!none);
    }
}
