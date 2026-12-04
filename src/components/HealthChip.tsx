// Health chip (contracts/ui.md "Health display"): an icon and a text label for every state,
// so meaning never depends on colour alone (FR-024).
import {
  CircleCheck,
  CircleDashed,
  CircleX,
  Loader2,
  TriangleAlert,
  type LucideIcon,
} from "lucide-react";
import { HEALTH_LABEL, healthReasonText } from "../lib/health";
import type { FailureKind, HealthReason, HealthStatus } from "../lib/tauri";
import { absoluteTime, relativeTime } from "../lib/time";

const ICON: Record<HealthStatus, LucideIcon> = {
  unknown: CircleDashed,
  checking: Loader2,
  healthy: CircleCheck,
  degraded: TriangleAlert,
  unavailable: CircleX,
};

const STYLE: Record<HealthStatus, string> = {
  unknown: "border-border text-muted",
  checking: "border-border text-muted",
  healthy: "border-success/60 text-success",
  degraded: "border-text/70 text-text",
  unavailable: "border-danger/60 text-danger",
};

type HealthProps = {
  status: HealthStatus;
  reason?: HealthReason | null;
  failureKind?: FailureKind | null;
  lastCheckedAt?: string | null;
};

/** The chip alone: icon + label. */
export function HealthChip({ status }: { status: HealthStatus }) {
  const Icon = ICON[status];
  return (
    <span
      className={`inline-flex shrink-0 items-center gap-1 rounded border px-1.5 py-0.5 text-xs leading-none ${STYLE[status]}`}
      data-health={status}
    >
      <Icon
        aria-hidden="true"
        className={`h-3.5 w-3.5 ${status === "checking" ? "motion-safe:animate-spin" : ""}`}
      />
      {HEALTH_LABEL[status]}
    </span>
  );
}

/** "Checked 12 minutes ago", with the absolute time in `title`. */
export function CheckedAgo({ at }: { at: string }) {
  return (
    <time dateTime={at} title={absoluteTime(at)}>
      Checked {relativeTime(at)}
    </time>
  );
}

/** Chip, reason and checked time, as shown in list rows. */
export function HealthSummary(props: HealthProps) {
  const reason = healthReasonText(props);
  return (
    <span className="inline-flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5">
      <HealthChip status={props.status} />
      {reason && <span className="text-text">{reason}</span>}
      {props.lastCheckedAt && props.status !== "checking" && (
        <span className="text-muted">
          <CheckedAgo at={props.lastCheckedAt} />
        </span>
      )}
    </span>
  );
}
