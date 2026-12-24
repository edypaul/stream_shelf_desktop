// Now/Next from the TV guide (specs/009-tv-guide contracts/ui.md "Channel details", "Player",
// "Home hero", "Accessibility"). Guide trouble never shows here as an error: a channel without
// guide data simply shows nothing (spec FR-012).
import { useEffect, useState } from "react";
import { getNowNext, type NowNext, type Programme } from "../lib/tauri";
import { useGuidesStore } from "../stores/guidesStore";

/** Longest wait between reads while shown (contracts/ui.md: updates by itself). */
export const NOW_NEXT_REFRESH_MS = 60_000;

/** "20:00" in the computer's local time and format; `timeZone` is for tests. */
export function clockTime(iso: string, timeZone?: string): string {
  return new Intl.DateTimeFormat(undefined, {
    hour: "2-digit",
    minute: "2-digit",
    timeZone,
  }).format(new Date(iso));
}

function minutesLeft(p: Programme, now: number): number | null {
  if (!p.endAt) return null;
  return Math.max(1, Math.ceil((Date.parse(p.endAt) - now) / 60_000));
}

/** "25 min left" / "1 h 5 min left". */
export function leftText(mins: number): string {
  if (mins < 60) return `${mins} min left`;
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  return m === 0 ? `${h} h left` : `${h} h ${m} min left`;
}

/** "25 minutes left" for screen readers. */
export function leftSpoken(mins: number): string {
  const plural = (n: number, w: string) => `${n} ${w}${n === 1 ? "" : "s"}`;
  if (mins < 60) return `${plural(mins, "minute")} left`;
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  return m === 0 ? `${plural(h, "hour")} left` : `${plural(h, "hour")} ${plural(m, "minute")} left`;
}

function span(p: Programme, timeZone?: string): string {
  return p.endAt
    ? `${clockTime(p.startAt, timeZone)}–${clockTime(p.endAt, timeZone)}`
    : clockTime(p.startAt, timeZone);
}

function spokenSpan(p: Programme, timeZone?: string): string {
  return p.endAt
    ? `${clockTime(p.startAt, timeZone)} to ${clockTime(p.endAt, timeZone)}`
    : `from ${clockTime(p.startAt, timeZone)}`;
}

/**
 * Reads Now/Next for a channel while shown: again at the Now programme's end (or every 60 s,
 * whichever is sooner), at once when the guides change, and not while the window is hidden.
 */
export function useNowNext(channelId: string | null): { data: NowNext | null; now: number } {
  const version = useGuidesStore((s) => s.version);
  const [data, setData] = useState<NowNext | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const [tick, setTick] = useState(0);

  useEffect(() => {
    if (!channelId) {
      setData(null);
      return;
    }
    let live = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const again = () => setTick((t) => t + 1);
    const onVisible = () => {
      if (document.visibilityState === "visible") again();
    };
    document.addEventListener("visibilitychange", onVisible);
    if (document.visibilityState !== "hidden") {
      getNowNext(channelId)
        .then((d) => {
          if (!live) return;
          if (!d) {
            setData(null);
            return;
          }
          const t = Date.now();
          setData(d);
          setNow(t);
          const end = d.now?.endAt ? Date.parse(d.now.endAt) - t : Infinity;
          const nextStart = !d.now && d.next ? Date.parse(d.next.startAt) - t : Infinity;
          const wait = Math.max(1_000, Math.min(NOW_NEXT_REFRESH_MS, end, nextStart));
          timer = setTimeout(again, wait);
        })
        .catch(() => {
          if (live) setData(null);
        });
    }
    return () => {
      live = false;
      if (timer) clearTimeout(timer);
      document.removeEventListener("visibilitychange", onVisible);
    };
  }, [channelId, version, tick]);

  return { data: data && data.match !== "none" ? data : null, now };
}

function Progress({ p, now, mins }: { p: Programme; now: number; mins: number }) {
  const start = Date.parse(p.startAt);
  const end = Date.parse(p.endAt as string);
  const pct = Math.min(100, Math.max(0, ((now - start) / Math.max(end - start, 1)) * 100));
  return (
    <div
      role="progressbar"
      aria-label="Programme progress"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(pct)}
      aria-valuetext={leftSpoken(mins)}
      className="mt-1 h-1.5 w-full overflow-hidden rounded-full bg-surface-2 forced-colors:border forced-colors:border-[CanvasText]"
    >
      <div
        className="h-full rounded-full bg-accent forced-colors:bg-[Highlight]"
        style={{ width: `${pct}%` }}
      />
    </div>
  );
}

function Description({ text }: { text: string }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="mt-1">
      <p dir="auto" className={`text-muted ${open ? "" : "line-clamp-3"} break-words`}>
        {text}
      </p>
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
        className="mt-0.5 rounded text-sm text-accent underline-offset-2 hover:underline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent"
      >
        {open ? "Less" : "More"}
      </button>
    </div>
  );
}

type FullProps = { channelId: string; timeZone?: string; className?: string };

/** Channel details: Now with progress and description, Next, the guide's name. */
export function NowNextDetails({ channelId, timeZone }: FullProps) {
  const { data, now } = useNowNext(channelId);
  if (!data) return null;
  const cur = data.now;
  const mins = cur ? minutesLeft(cur, now) : null;
  return (
    <section aria-labelledby="now-next-heading" className="mt-5 text-sm">
      <h3
        id="now-next-heading"
        className="text-xs font-semibold uppercase tracking-wide text-muted"
      >
        TV guide
      </h3>
      {!cur && !data.next ? (
        <p className="mt-1 text-muted">No guide information right now</p>
      ) : (
        <div className="mt-1 space-y-3">
          {cur && (
            <div
              aria-label={`Now: ${cur.title}, ${spokenSpan(cur, timeZone)}${
                mins !== null ? `, ${leftSpoken(mins)}` : ""
              }`}
              role="group"
            >
              <p className="flex flex-wrap gap-x-2">
                <span className="font-semibold text-text">Now</span>
                <span dir="auto" className="break-words text-text">
                  {cur.title}
                </span>
                <span className="text-muted">{span(cur, timeZone)}</span>
              </p>
              {mins !== null && (
                <>
                  <Progress p={cur} now={now} mins={mins} />
                  <p className="mt-0.5 text-muted">{leftText(mins)}</p>
                </>
              )}
              {cur.description && <Description text={cur.description} />}
            </div>
          )}
          {data.next && (
            <p className="flex flex-wrap gap-x-2">
              <span className="font-semibold text-text">Next</span>
              <span dir="auto" className="break-words text-text">
                {data.next.title}
              </span>
              <span className="text-muted">{clockTime(data.next.startAt, timeZone)}</span>
            </p>
          )}
        </div>
      )}
      <p className="mt-2 text-xs text-muted">
        {data.guideName && <span dir="auto">Guide: {data.guideName}</span>}
        {data.match === "name" && <span className="block">Matched by channel name</span>}
      </p>
    </section>
  );
}

/** Player top bar: "Now: <title> · 25 min left", one line, full text in name and tooltip. */
export function NowCompact({ channelId, className = "text-muted" }: FullProps) {
  const { data, now } = useNowNext(channelId);
  const cur = data?.now;
  if (!cur) return null;
  const mins = minutesLeft(cur, now);
  const text = `Now: ${cur.title}${mins !== null ? ` · ${leftText(mins)}` : ""}`;
  const spoken = `Now: ${cur.title}${mins !== null ? `, ${leftSpoken(mins)}` : ""}`;
  return (
    <span
      role="note"
      aria-label={spoken}
      title={text}
      dir="auto"
      className={`min-w-0 max-w-[24rem] truncate text-sm ${className}`}
    >
      {text}
    </span>
  );
}

/** Player info area: "Next: <title> · 21:00". */
export function NextLine({ channelId, timeZone, className = "text-muted" }: FullProps) {
  const { data } = useNowNext(channelId);
  const next = data?.next;
  if (!next) return null;
  return (
    <p dir="auto" className={`min-w-0 truncate text-sm ${className}`} title={`Next: ${next.title}`}>
      Next: {next.title} · {clockTime(next.startAt, timeZone)}
    </p>
  );
}

/** Home hero: "Now: <title> · 20:00–21:00". */
export function NowHero({ channelId, timeZone }: FullProps) {
  const { data } = useNowNext(channelId);
  const cur = data?.now;
  if (!cur) return null;
  return (
    <p dir="auto" className="break-words text-sm text-muted">
      Now: {cur.title} · {span(cur, timeZone)}
    </p>
  );
}
