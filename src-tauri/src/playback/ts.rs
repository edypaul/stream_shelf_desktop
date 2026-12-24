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
