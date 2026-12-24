// Health wording (specs/003-stream-validation-scan/contracts/ui.md "Health display",
// research.md R4). Never "guaranteed", "live" or "online" (constitution Principle III).
import type { CannotPlay } from "./bindings/CannotPlay";
import type { ChannelHealthUpdate } from "./bindings/ChannelHealthUpdate";
import type { FailureKind } from "./bindings/FailureKind";
import type { HealthStatus } from "./bindings/HealthStatus";
import type { HealthReason } from "./bindings/HealthReason";
import type { ImportRejectReason } from "./bindings/ImportRejectReason";
import type { HealthTotals } from "./bindings/HealthTotals";
import type { RefreshErrorReason } from "./bindings/RefreshErrorReason";

export const HEALTH_LABEL: Record<HealthStatus, string> = {
  unknown: "Not checked yet",
  checking: "Checking…",
  healthy: "Working",
  degraded: "Unstable",
  unavailable: "Not working",
};

/** Mirrors `HealthReason::user_text` in src-tauri/src/models/health.rs. */
export const REASON_TEXT: Record<HealthReason, string> = {
  not_found: "Stream not found",
  access_denied: "Access denied (may be region-restricted)",
  http_error: "The server refused the request",
  rate_limited: "The server is busy",
  server_error: "Server error",
  timeout: "Timed out",
  connection_failed: "Couldn't connect",
  dns_failed: "Server not found",
  blocked_address: "Blocked: local network address",
  too_many_redirects: "Too many redirects",
  invalid_address: "Invalid stream address",
  not_media: "Not a video stream",
  unsupported_format: "Unsupported stream format",
  protected: "Protected stream",
  slow: "Slow to respond",
  recently_unreachable: "Recently unreachable",
};

export const MAY_BE_TEMPORARY = "May be temporary";

/** 010 (specs/010 research.md R10): the label suffix for a channel that can't be played here. */
export const CANNOT_PLAY_LABEL = "Can't be played here";

/** Mirrors `CannotPlay::user_text` in src-tauri/src/models/health.rs. */
export const CANNOT_PLAY_TEXT: Record<CannotPlay, string> = {
  dash: "DASH stream",
  flv: "FLV stream",
  video_hevc: "Uses H.265 (HEVC) video",
  video_mpeg2: "Uses MPEG-2 video",
  video_mpeg4: "Uses MPEG-4 video",
  video_other: "Uses a video format StreamShelf can't play",
  protected: "Protected stream",
};

/** Whether the label shows "Can't be played here": only for Working and Unstable. */
export const showsCannotPlay = (
  status: HealthStatus,
  cannotPlay: CannotPlay | null | undefined,
): cannotPlay is CannotPlay => !!cannotPlay && (status === "healthy" || status === "degraded");

/** The full health label: "Working · Can't be played here" when it applies. */
export const healthLabel = (status: HealthStatus, cannotPlay?: CannotPlay | null): string =>
  showsCannotPlay(status, cannotPlay)
    ? `${HEALTH_LABEL[status]} · ${CANNOT_PLAY_LABEL}`
    : HEALTH_LABEL[status];

/** The playability code after a live health update: a "checking" marker keeps the stored one. */
export const liveCannotPlay = (
  update: ChannelHealthUpdate | undefined,
  stored: CannotPlay | null | undefined,
): CannotPlay | null =>
  update && update.health !== "checking" ? update.cannotPlay : (stored ?? null);

/** The reason line: "Timed out · May be temporary". Empty for Working and unchecked. */
export function healthReasonText(h: {
  status: HealthStatus;
  reason?: HealthReason | null;
  failureKind?: FailureKind | null;
}): string {
  if (h.status !== "degraded" && h.status !== "unavailable") return "";
  const parts = [h.reason ? REASON_TEXT[h.reason] : ""];
  if (h.status === "unavailable" && h.failureKind === "temporary") parts.push(MAY_BE_TEMPORARY);
  return parts.filter(Boolean).join(" · ");
}

const IMPORT_REASON_TEXT: Record<ImportRejectReason, string> = {
  file_too_large: "The catalog is larger than 20 MB",
  too_many_entries: "The catalog has more than 50,000 entries",
  not_a_playlist: "It is not an M3U playlist",
  no_valid_entries: "It has no valid channels",
  read_failed: "It could not be read",
  already_added: "Already added",
  blocked_address: "Blocked: local network address",
  download_failed: "Download failed",
};

/** Short text for `SourceSummary.lastRefreshError.reason`. */
export function refreshErrorText(reason: RefreshErrorReason): string {
  if (reason === "busy") return "Another import was running";
  if (reason in REASON_TEXT) return REASON_TEXT[reason as HealthReason];
  return IMPORT_REASON_TEXT[reason as ImportRejectReason] ?? "Download failed";
}

const plural = (n: number, one: string, many = one) =>
  `${n.toLocaleString()} ${n === 1 ? one : many}`;

/** "1,204 working · 31 unstable · 88 not working · 12 not checked", zeros left out. */
export function healthTotalsText(t: HealthTotals): string {
  return [
    t.healthy && plural(t.healthy, "working"),
    t.degraded && plural(t.degraded, "unstable"),
    t.unavailable && plural(t.unavailable, "not working"),
    t.unknown && plural(t.unknown, "not checked"),
  ]
    .filter(Boolean)
    .join(" · ");
}
