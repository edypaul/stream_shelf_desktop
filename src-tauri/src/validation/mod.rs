//! What a check does (FR-001..FR-010, research.md R3, R4). Tauri-free and database-free:
//! the caller supplies the client, the timeout and a cancellation token, and stores the
//! outcome.

pub mod classify;
pub mod dash;
pub mod hls;
pub mod schedule;
pub mod sniff;

use std::time::Duration;

use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::discovery::stream_url;
use crate::models::channel::HealthStatus;
use crate::models::health::{CannotPlay, CheckStage, FailureKind, HealthReason};
use crate::net::Net;
use crate::net::address::{self, AddressError};
use crate::net::fetch::{FetchError, FetchOptions, FetchResponse, fetch_bounded};
use crate::playback::ts;

/// Most bytes read of a playlist or manifest (FR-003).
pub const MANIFEST_CAP: usize = 2 * 1024 * 1024;
/// Most bytes read of a media sample (FR-003).
pub const SAMPLE_CAP: usize = 1024 * 1024;
/// Wait before retrying a temporary failure (research.md R4).
pub const RETRY_DELAY: Duration = Duration::from_secs(2);

/// Everything a check needs besides the address.
pub struct CheckContext<'a> {
    pub net: &'a Net,
    /// The Network timeout setting. One check never takes longer than twice this.
    pub timeout: Duration,
    pub cancel: &'a CancellationToken,
    pub retry_delay: Duration,
}

/// The result of one check, before the history rule (data-model.md `CheckOutcome`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckOutcome {
    /// `Healthy`, `Degraded` or `Unavailable`.
    pub status: HealthStatus,
    /// Failing stage; `None` on a pass.
    pub stage: Option<CheckStage>,
    pub reason: Option<HealthReason>,
    pub failure_kind: Option<FailureKind>,
    pub duration_ms: u32,
    /// Start of the check (after waiting for a check slot on the server) to the first byte
    /// of media data.
    pub time_to_media_ms: Option<u32>,
    /// 010 research.md R8: why a passing stream can't be played in the built-in player.
    /// Always `None` for a failed check; health above is computed as before (FR-012).
    pub cannot_play: Option<CannotPlay>,
}

/// The check was stopped; there is no result to store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cancelled;

enum Attempt {
    Pass {
        time_to_media: Duration,
        cannot_play: Option<CannotPlay>,
    },
    Fail(CheckStage, HealthReason),
    Cancelled,
}

/// Stop reading a sample once it is recognized media (a transport stream once its program
/// table is read), or there are enough bytes to decide either way.
fn sample_done(bytes: &[u8]) -> bool {
    if sniff::is_media(bytes) {
        return media_done(bytes);
    }
    sniff::enough_to_decide(bytes)
}

/// 010 research.md R8: what a passing media body says about playing it here. A transport
/// stream is judged by R4's table when its program table was read; without one it counts as
/// playable (nothing is guessed).
pub fn cannot_play_media(body: &[u8]) -> Option<CannotPlay> {
    if sniff::is_flv(body) {
        return Some(CannotPlay::Flv);
    }
    let psi = ts::psi_in(body)?;
    let formats = psi.formats().or_else(|| psi.formats_so_far())?;
    match formats.decide() {
        ts::Decision::Protected => Some(CannotPlay::Protected),
        ts::Decision::UnsupportedVideo(_) => formats.video.map(|(_, codec)| video_code(codec)),
        // Playable picture with unplayable sound plays with a note (R6); sound-only streams
        // with nothing playable have no code of their own.
        ts::Decision::Play { .. } | ts::Decision::Unsupported => None,
    }
}

fn video_code(codec: ts::VideoCodec) -> CannotPlay {
    match codec {
        ts::VideoCodec::Hevc => CannotPlay::VideoHevc,
        ts::VideoCodec::Mpeg2 => CannotPlay::VideoMpeg2,
        ts::VideoCodec::Mpeg4 => CannotPlay::VideoMpeg4,
        ts::VideoCodec::H264 | ts::VideoCodec::Other(_) => CannotPlay::VideoOther,
    }
}

fn millis(d: Duration) -> u32 {
    u32::try_from(d.as_millis()).unwrap_or(u32::MAX)
}

/// 010 research.md R8: a transport stream reads on until its program table can be judged
/// (still within the size cap and the deadline); other media stops at once.
fn media_done(bytes: &[u8]) -> bool {
    if !sniff::is_ts(bytes) {
        return true;
    }
    match ts::find_sync(bytes) {
        ts::SyncSearch::NotTs => true,
        ts::SyncSearch::NeedMore => false,
        ts::SyncSearch::Found(_) => ts::psi_in(bytes).is_some_and(|psi| psi.formats().is_some()),
    }
}

/// Stop reading a first response once it is recognized media (a transport stream once its
/// program table is read), or once it is clearly binary data that is not a playlist or
/// manifest.
fn first_response_done(bytes: &[u8]) -> bool {
    if sniff::is_media(bytes) {
        return media_done(bytes);
    }
    bytes.len() >= sniff::SNIFF_BYTES && {
        let start = sniff::text_start(bytes);
        !(start.starts_with(b"#") || start.starts_with(b"<"))
    }
}

struct Run<'a, 'c> {
    ctx: &'a CheckContext<'c>,
    start: Instant,
    deadline: Instant,
}

impl Run<'_, '_> {
    async fn get(
        &self,
        url: &Url,
        cap: usize,
        stage: CheckStage,
        stop: fn(&[u8]) -> bool,
    ) -> Result<FetchResponse, Attempt> {
        let opts = FetchOptions {
            stop_when: Some(stop),
            keep_on_timeout: Some(sniff::is_media),
            deadline: Some(self.deadline),
            ..FetchOptions::new(cap, self.ctx.timeout)
        };
        match fetch_bounded(self.ctx.net, url, &opts, self.ctx.cancel).await {
            Ok(resp) if (200..300).contains(&resp.status) => Ok(resp),
            Ok(resp) => Err(Attempt::Fail(stage, classify::from_status(resp.status))),
            Err(FetchError::Cancelled) => Err(Attempt::Cancelled),
            Err(FetchError::Blocked) => Err(Attempt::Fail(
                CheckStage::Safety,
                HealthReason::BlockedAddress,
            )),
            Err(err) => Err(Attempt::Fail(
                stage,
                classify::from_fetch_error(err).unwrap_or(HealthReason::ConnectionFailed),
            )),
        }
    }

    fn passed_at(&self, resp: &FetchResponse, cannot_play: Option<CannotPlay>) -> Attempt {
        let at = resp.first_byte_at.unwrap_or_else(Instant::now);
        Attempt::Pass {
            time_to_media: at.saturating_duration_since(self.start),
            cannot_play,
        }
    }

    /// Stage 5: fetch a segment and recognize its bytes.
    async fn sample(&self, url: &Url, encrypted: bool) -> Attempt {
        let resp = match self
            .get(url, SAMPLE_CAP, CheckStage::Sample, sample_done)
            .await
        {
            Ok(resp) => resp,
            Err(attempt) => return attempt,
        };
        if resp.body.is_empty() {
            return Attempt::Fail(CheckStage::Sample, HealthReason::NotMedia);
        }
        // AES-128 segments cannot be sniffed; a non-empty success passes (research.md R3).
        if encrypted {
            self.passed_at(&resp, None)
        } else if sniff::is_media(&resp.body) {
            self.passed_at(&resp, cannot_play_media(&resp.body))
        } else {
            Attempt::Fail(CheckStage::Sample, HealthReason::NotMedia)
        }
    }

    async fn attempt(&self, raw: &str) -> Attempt {
        // Stage 1: address.
        let Ok(valid) = stream_url::validate_stream_url(raw) else {
            return Attempt::Fail(CheckStage::Address, HealthReason::InvalidAddress);
        };
        let Ok(url) = Url::parse(&valid.original) else {
            return Attempt::Fail(CheckStage::Address, HealthReason::InvalidAddress);
        };
        // Stage 2: safety (IP literals and local names; names are checked again on connect).
        match address::check_url(&url, self.ctx.net.policy()) {
            Ok(()) => {}
            Err(AddressError::Invalid) => {
                return Attempt::Fail(CheckStage::Address, HealthReason::InvalidAddress);
            }
            Err(AddressError::Blocked) => {
                return Attempt::Fail(CheckStage::Safety, HealthReason::BlockedAddress);
            }
        }
        // Stage 3: response.
        let resp = match self
            .get(
                &url,
                MANIFEST_CAP,
                CheckStage::Response,
                first_response_done,
            )
            .await
        {
            Ok(resp) => resp,
            Err(attempt) => return attempt,
        };
        // Stage 4: media.
        if sniff::is_media(&resp.body) {
            return self.passed_at(&resp, cannot_play_media(&resp.body));
        }
        if hls::is_hls(&resp.body) {
            // 010 research.md R8: a master offering only H.265 video can't play here.
            let only_hevc = hls::only_hevc(&resp.body);
            let mut playlist = hls::parse(&resp.body, &resp.final_url);
            if let Ok(hls::Hls::Master { variant }) = &playlist {
                let variant_resp = match self
                    .get(variant, MANIFEST_CAP, CheckStage::Media, |_| false)
                    .await
                {
                    Ok(r) => r,
                    Err(attempt) => return attempt,
                };
                if !hls::is_hls(&variant_resp.body) {
                    return Attempt::Fail(CheckStage::Media, HealthReason::NotMedia);
                }
                playlist = hls::parse(&variant_resp.body, &variant_resp.final_url);
            }
            return match playlist {
                Ok(hls::Hls::Media { target, encrypted }) => {
                    with_code(self.sample(&target, encrypted).await, |code| {
                        if only_hevc {
                            Some(CannotPlay::VideoHevc)
                        } else {
                            code
                        }
                    })
                }
                Ok(hls::Hls::Master { .. }) | Err(hls::HlsError::Unsupported) => {
                    Attempt::Fail(CheckStage::Media, HealthReason::UnsupportedFormat)
                }
                Err(hls::HlsError::Protected) => {
                    Attempt::Fail(CheckStage::Media, HealthReason::Protected)
                }
            };
        }
        if dash::is_mpd(&resp.body) {
            return match dash::sample_url(&resp.body, &resp.final_url) {
                Ok(url) => with_code(self.sample(&url, false).await, |_| Some(CannotPlay::Dash)),
                Err(dash::DashError::Protected) => {
                    Attempt::Fail(CheckStage::Media, HealthReason::Protected)
                }
                Err(dash::DashError::Unsupported) => {
                    Attempt::Fail(CheckStage::Media, HealthReason::UnsupportedFormat)
                }
            };
        }
        Attempt::Fail(CheckStage::Media, HealthReason::NotMedia)
    }

    async fn with_retry(&self, raw: &str) -> Attempt {
        let first = self.attempt(raw).await;
        let Attempt::Fail(_, reason) = &first else {
            return first;
        };
        if reason.kind() != Some(FailureKind::Temporary) {
            return first;
        }
        tokio::select! {
            biased;
            () = self.ctx.cancel.cancelled() => return Attempt::Cancelled,
            () = tokio::time::sleep(self.ctx.retry_delay) => {}
        }
        self.attempt(raw).await
    }
}

/// A pass's playability code, changed by `f`; failures are unchanged.
fn with_code(
    attempt: Attempt,
    f: impl FnOnce(Option<CannotPlay>) -> Option<CannotPlay>,
) -> Attempt {
    match attempt {
        Attempt::Pass {
            time_to_media,
            cannot_play,
        } => Attempt::Pass {
            time_to_media,
            cannot_play: f(cannot_play),
        },
        other => other,
    }
}

/// Check one stream address through all five stages, retrying one temporary failure.
/// Never takes longer than twice `ctx.timeout`; running out gives `timeout`.
///
/// The clock starts once the check has a slot on its server: waiting behind other checks of
/// the same server is not the stream being slow (004 validation M1).
pub async fn check_stream(raw: &str, ctx: &CheckContext<'_>) -> Result<CheckOutcome, Cancelled> {
    let _slot = match stream_url::host_of(raw) {
        Some(host) => Some(tokio::select! {
            biased;
            () = ctx.cancel.cancelled() => return Err(Cancelled),
            slot = ctx.net.gates().check_slot(&host) => slot,
        }),
        None => None,
    };
    let start = Instant::now();
    let run = Run {
        ctx,
        start,
        deadline: start + ctx.timeout * 2,
    };
    let attempt = tokio::time::timeout_at(run.deadline, run.with_retry(raw))
        .await
        .unwrap_or(Attempt::Fail(CheckStage::Response, HealthReason::Timeout));
    let duration_ms = millis(start.elapsed());
    Ok(match attempt {
        Attempt::Cancelled => return Err(Cancelled),
        Attempt::Pass {
            time_to_media,
            cannot_play,
        } => {
            let slow = time_to_media > ctx.timeout / 2;
            CheckOutcome {
                status: if slow {
                    HealthStatus::Degraded
                } else {
                    HealthStatus::Healthy
                },
                stage: None,
                reason: slow.then_some(HealthReason::Slow),
                failure_kind: None,
                duration_ms,
                time_to_media_ms: Some(millis(time_to_media)),
                cannot_play,
            }
        }
        Attempt::Fail(stage, reason) => CheckOutcome {
            status: HealthStatus::Unavailable,
            stage: Some(stage),
            reason: Some(reason),
            failure_kind: reason.kind(),
            duration_ms,
            time_to_media_ms: None,
            cannot_play: None,
        },
    })
}

/// The Unstable history rule (research.md R4): a pass is Unstable ("Recently
/// unreachable") when one of the previous 2 stored checks failed temporarily.
/// `previous` holds the failure kinds of the stored checks, newest first.
pub fn apply_recent_history(outcome: &mut CheckOutcome, previous: &[Option<FailureKind>]) {
    let recent_temporary = previous
        .iter()
        .take(2)
        .any(|k| *k == Some(FailureKind::Temporary));
    if outcome.status == HealthStatus::Healthy && recent_temporary {
        outcome.status = HealthStatus::Degraded;
        outcome.reason = Some(HealthReason::RecentlyUnreachable);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pass() -> CheckOutcome {
        CheckOutcome {
            status: HealthStatus::Healthy,
            stage: None,
            reason: None,
            failure_kind: None,
            duration_ms: 10,
            time_to_media_ms: Some(5),
            cannot_play: None,
        }
    }

    #[test]
    fn a_recent_temporary_failure_makes_a_pass_unstable() {
        let mut o = pass();
        apply_recent_history(&mut o, &[None, Some(FailureKind::Temporary)]);
        assert_eq!(o.status, HealthStatus::Degraded);
        assert_eq!(o.reason, Some(HealthReason::RecentlyUnreachable));

        let mut older = pass();
        apply_recent_history(&mut older, &[None, None, Some(FailureKind::Temporary)]);
        assert_eq!(
            older.status,
            HealthStatus::Healthy,
            "only the previous 2 count"
        );

        let mut confirmed = pass();
        apply_recent_history(&mut confirmed, &[Some(FailureKind::Confirmed)]);
        assert_eq!(confirmed.status, HealthStatus::Healthy);
    }

    #[test]
    fn first_response_stops_on_media_or_clear_binary() {
        assert!(!first_response_done(b"#EXTM3U\n"));
        assert!(!first_response_done(&[b'#'; 5000]));
        assert!(first_response_done(&[0x01; 5000]));
    }

    /// 010 T022: a transport stream reads past two packets until its program table.
    #[test]
    fn a_transport_stream_reads_on_until_its_program_table() {
        use crate::playback::tsgen::{self, TsStream};
        // Video packets first, then the PAT and PMT.
        let mut s = TsStream::h264_aac();
        let mut pk = tsgen::Packetizer::new();
        let pes = tsgen::pes(0xE0, Some(90_000), &vec![1u8; 20 * 1024]);
        let mut bytes = pk.packets(tsgen::VIDEO_PID, &pes, false, false);
        assert!(sniff::is_media(&bytes));
        assert!(
            !first_response_done(&bytes),
            "two packets are not enough any more"
        );
        bytes.extend(s.seconds(1.0));
        assert!(
            first_response_done(&bytes),
            "done once the PMT and a picture are read"
        );
        assert_eq!(cannot_play_media(&bytes), None);

        for (stream_type, code) in [
            (tsgen::st::HEVC, CannotPlay::VideoHevc),
            (tsgen::st::MPEG2_VIDEO, CannotPlay::VideoMpeg2),
            (tsgen::st::MPEG4_VIDEO, CannotPlay::VideoMpeg4),
        ] {
            let bytes = TsStream::video_aac(stream_type).seconds(1.0);
            assert_eq!(cannot_play_media(&bytes), Some(code));
        }
        let mut scrambled = TsStream::h264_aac();
        scrambled.scrambled = true;
        assert_eq!(
            cannot_play_media(&scrambled.seconds(1.0)),
            Some(CannotPlay::Protected)
        );
        let mut dolby = TsStream::new(vec![
            tsgen::Es::new(tsgen::st::H264, tsgen::VIDEO_PID),
            tsgen::Es::new(tsgen::st::AC3, tsgen::AUDIO_PID),
        ]);
        assert_eq!(
            cannot_play_media(&dolby.seconds(1.0)),
            None,
            "plays with a note"
        );

        // Other media stops at once, as before.
        assert!(first_response_done(&[
            0xFF, 0xF1, 0x50, 0x80, 0x02, 0x1F, 0xFC
        ]));
        assert_eq!(
            cannot_play_media(b"FLV\x01\x05\x00\x00\x00\x09"),
            Some(CannotPlay::Flv)
        );
        assert_eq!(cannot_play_media(&[0xFF, 0xFB, 0x90, 0x64]), None);
    }
}
