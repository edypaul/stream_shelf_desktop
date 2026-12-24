// 009 T021 — Now/Next (specs/009-tv-guide contracts/ui.md "Channel details", "Player",
// "Home hero", "Accessibility").
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { NowNext, Programme } from "../lib/tauri";
import { useGuidesStore } from "../stores/guidesStore";
import { NextLine, NowCompact, NowHero, NowNextDetails, clockTime } from "./NowNext";

const AT = Date.parse("2026-06-01T20:35:00Z");

const NEWS: Programme = {
  title: "News at Eight",
  description: null,
  startAt: "2026-06-01T20:00:00Z",
  endAt: "2026-06-01T21:00:00Z",
};
const FILM: Programme = {
  title: "Late Film",
  description: null,
  startAt: "2026-06-01T21:00:00Z",
  endAt: "2026-06-01T23:00:00Z",
};

function nowNext(over: Partial<NowNext> = {}): NowNext {
  return { match: "id", guideName: "Sample guide", now: NEWS, next: FILM, ...over };
}

/** Answers `get_now_next` with each value in turn (the last one repeats). */
function backend(...answers: (NowNext | Error)[]) {
  const calls: string[] = [];
  mockIPC((cmd, args) => {
    if (cmd !== "get_now_next") return null;
    calls.push((args as { channelId: string }).channelId);
    const a = answers[Math.min(calls.length - 1, answers.length - 1)];
    return a instanceof Error ? Promise.reject(a) : a;
  });
  return calls;
}

/** Let the fetch resolve and React render. */
const settle = () => act(async () => vi.advanceTimersByTimeAsync(0));

const span = (p: Programme) => `${clockTime(p.startAt)}–${clockTime(p.endAt as string)}`;

describe("NowNext", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"] });
    vi.setSystemTime(AT);
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("full form: Now with its span, progress and time left, then Next and the guide", async () => {
    backend(nowNext());
    render(<NowNextDetails channelId="ch_1" />);
    await settle();
    expect(screen.getByText("News at Eight")).toHaveAttribute("dir", "auto");
    expect(screen.getByText(span(NEWS))).toBeInTheDocument();
    const bar = screen.getByRole("progressbar", { name: "Programme progress" });
    expect(bar).toHaveAttribute("aria-valuetext", "25 minutes left");
    expect(bar).toHaveAttribute("aria-valuenow", "58");
    expect(screen.getByText("25 min left")).toBeInTheDocument();
    expect(
      screen.getByRole("group", {
        name: `Now: News at Eight, ${clockTime(NEWS.startAt)} to ${clockTime(
          NEWS.endAt as string,
        )}, 25 minutes left`,
      }),
    ).toBeInTheDocument();
    expect(screen.getByText("Late Film")).toBeInTheDocument();
    expect(screen.getByText(clockTime(FILM.startAt))).toBeInTheDocument();
    expect(screen.getByText("Guide: Sample guide")).toBeInTheDocument();
    expect(screen.queryByText("Matched by channel name")).toBeNull();
  });

  it("shows times in local time, across a daylight-saving change", () => {
    // London leaves summer time at 01:00 UTC on 25 October 2026.
    expect(clockTime("2026-10-24T23:30:00Z", "Europe/London")).toBe(
      clockTime("2026-10-25T00:30:00Z", "UTC"),
    );
    expect(clockTime("2026-10-25T01:30:00Z", "Europe/London")).toBe(
      clockTime("2026-10-25T01:30:00Z", "UTC"),
    );
  });

  it("has no bar and no time left when the end is unknown", async () => {
    backend(nowNext({ now: { ...NEWS, endAt: null }, next: null }));
    render(<NowNextDetails channelId="ch_1" />);
    await settle();
    expect(screen.getByText("News at Eight")).toBeInTheDocument();
    expect(screen.getByText(clockTime(NEWS.startAt))).toBeInTheDocument();
    expect(screen.queryByRole("progressbar")).toBeNull();
    expect(screen.queryByText(/min left/)).toBeNull();
  });

  it("shows a description with More and Less", async () => {
    backend(nowNext({ now: { ...NEWS, description: "The day's stories." } }));
    render(<NowNextDetails channelId="ch_1" />);
    await settle();
    vi.useRealTimers();
    const user = userEvent.setup();
    expect(screen.getByText("The day's stories.")).toHaveClass("line-clamp-3");
    const more = screen.getByRole("button", { name: "More" });
    expect(more).toHaveAttribute("aria-expanded", "false");
    await user.click(more);
    expect(screen.getByRole("button", { name: "Less" })).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByText("The day's stories.")).not.toHaveClass("line-clamp-3");
  });

  it("says when the guide has nothing right now", async () => {
    backend(nowNext({ now: null, next: null }));
    render(<NowNextDetails channelId="ch_1" />);
    await settle();
    expect(screen.getByText("No guide information right now")).toBeInTheDocument();
  });

  it("says when the match is by channel name", async () => {
    backend(nowNext({ match: "name" }));
    render(<NowNextDetails channelId="ch_1" />);
    await settle();
    expect(screen.getByText("Matched by channel name")).toBeInTheDocument();
  });

  it("shows nothing for an unmatched channel or a failed read", async () => {
    backend(nowNext({ match: "none", guideName: null, now: null, next: null }));
    const a = render(<NowNextDetails channelId="ch_1" />);
    await settle();
    expect(a.container).toBeEmptyDOMElement();
    a.unmount();
    backend(new Error("boom"));
    const b = render(<NowNextDetails channelId="ch_1" />);
    await settle();
    expect(b.container).toBeEmptyDOMElement();
  });

  it("compact forms: player Now and Next, and the Home hero's Now", async () => {
    backend(nowNext());
    render(
      <>
        <NowCompact channelId="ch_1" />
        <NextLine channelId="ch_1" />
        <NowHero channelId="ch_1" />
      </>,
    );
    await settle();
    const now = screen.getByText("Now: News at Eight · 25 min left");
    expect(now).toHaveAttribute("title", "Now: News at Eight · 25 min left");
    expect(now).toHaveAccessibleName("Now: News at Eight, 25 minutes left");
    expect(now).toHaveClass("truncate");
    expect(screen.getByText(`Next: Late Film · ${clockTime(FILM.startAt)}`)).toBeInTheDocument();
    expect(screen.getByText(`Now: News at Eight · ${span(NEWS)}`)).toBeInTheDocument();
  });

  it("reads again when the programme ends", async () => {
    vi.setSystemTime(Date.parse("2026-06-01T20:59:30Z"));
    const calls = backend(nowNext(), nowNext({ now: FILM, next: null }));
    render(<NowNextDetails channelId="ch_1" />);
    await settle();
    expect(screen.getByText("News at Eight")).toBeInTheDocument();
    await act(async () => vi.advanceTimersByTimeAsync(29_000));
    expect(calls).toHaveLength(1);
    await act(async () => vi.advanceTimersByTimeAsync(1_000));
    expect(calls).toHaveLength(2);
    expect(screen.getByText("Late Film")).toBeInTheDocument();
    expect(screen.queryByText("News at Eight")).toBeNull();
  });

  it("reads again every minute and when the guides change", async () => {
    const calls = backend(nowNext(), nowNext({ match: "none", now: null, next: null }));
    const { container } = render(<NowNextDetails channelId="ch_1" />);
    await settle();
    await act(async () => vi.advanceTimersByTimeAsync(60_000));
    expect(calls).toHaveLength(2);
    expect(container).toBeEmptyDOMElement();

    backend(nowNext());
    act(() => useGuidesStore.setState((s) => ({ version: s.version + 1 })));
    await settle();
    expect(screen.getByText("News at Eight")).toBeInTheDocument();
  });
});
