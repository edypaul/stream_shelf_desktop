// A guide read's report (specs/009-tv-guide data-model.md "GuideReport").
import type { GuideReport, GuideSkipReason } from "../../../lib/tauri";

const SKIP_TEXT: Record<GuideSkipReason, string> = {
  invalid_time: "Invalid time",
  ends_before_start: "Ends before it starts",
  unknown_channel: "For a channel the guide doesn't list",
  duplicate: "Duplicate",
};

const n = (v: number) => v.toLocaleString();

export function GuideReportView({ report }: { report: GuideReport }) {
  return (
    <dl className="grid grid-cols-[auto_1fr] gap-x-6 gap-y-1 text-sm">
      <dt className="text-muted">Guide channels</dt>
      <dd>{n(report.guideChannels)}</dd>
      <dt className="text-muted">Programmes kept</dt>
      <dd>{n(report.programmesKept)}</dd>
      <dt className="text-muted">Outside the 3-day window</dt>
      <dd>{n(report.outsideWindow)}</dd>
      <dt className="text-muted">Your channels matched when read</dt>
      <dd>{n(report.matchedChannels)}</dd>
      {report.withoutOffset > 0 && (
        <>
          <dt className="text-muted">Times without a time zone (read as UTC)</dt>
          <dd>{n(report.withoutOffset)}</dd>
        </>
      )}
      {report.skipped.map((s) => (
        <div key={s.reason} className="contents">
          <dt className="text-muted">Skipped: {SKIP_TEXT[s.reason]}</dt>
          <dd>{n(s.count)}</dd>
        </div>
      ))}
    </dl>
  );
}
