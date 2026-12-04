// Relative-time helpers shared by the Sources and health UI (moved from SourceRow in 003).

const RELATIVE = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });

const STEPS: [Intl.RelativeTimeFormatUnit, number][] = [
  ["year", 31_536_000],
  ["month", 2_592_000],
  ["day", 86_400],
  ["hour", 3_600],
  ["minute", 60],
];

/** "5 minutes ago" / "in 3 hours" style text for an ISO timestamp. */
export function relativeTime(iso: string, now = Date.now()): string {
  const seconds = Math.round((new Date(iso).getTime() - now) / 1000);
  for (const [unit, size] of STEPS) {
    if (Math.abs(seconds) >= size) return RELATIVE.format(Math.round(seconds / size), unit);
  }
  return "just now";
}

/** "Next check in about 3 hours", or "Next check: due now" when the time has passed. */
export function nextCheckText(iso: string, now = Date.now()): string {
  if (new Date(iso).getTime() - now < 60_000) return "Next check: due now";
  return `Next check ${relativeTime(iso, now).replace(/^in /, "in about ")}`;
}

/** Locale date and time, for `title` attributes next to relative times. */
export const absoluteTime = (iso: string) => new Date(iso).toLocaleString();
