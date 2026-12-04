// 004 T019 — the Discover grid: roles, roving focus and keys (contracts/ui.md "Grid keyboard").
import { useState } from "react";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";
import type { ChannelCard } from "../../lib/tauri";
import { ChannelGrid, columnsFor } from "./ChannelGrid";

// jsdom has no layout: 800 px wide (4 columns) and 640 px high (2 full rows per screen).
const saved = {
  clientHeight: Object.getOwnPropertyDescriptor(HTMLElement.prototype, "clientHeight"),
  clientWidth: Object.getOwnPropertyDescriptor(HTMLElement.prototype, "clientWidth"),
};
beforeAll(() => {
  Object.defineProperty(HTMLElement.prototype, "clientHeight", {
    configurable: true,
    get: () => 640,
  });
  Object.defineProperty(HTMLElement.prototype, "clientWidth", {
    configurable: true,
    get: () => 800,
  });
});
afterAll(() => {
  for (const [key, descriptor] of Object.entries(saved)) {
    if (descriptor) Object.defineProperty(HTMLElement.prototype, key, descriptor);
  }
});

const minutesAgo = (m: number) => new Date(Date.now() - m * 60_000).toISOString();

function card(i: number, overrides: Partial<ChannelCard> = {}): ChannelCard {
  return {
    id: `ch_${i}`,
    name: `Channel ${i}`,
    countryCode: null,
    countryName: null,
    quality: null,
    healthStatus: "unknown",
    lastCheckedAt: null,
    healthReason: null,
    failureKind: null,
    hasLogo: false,
    ...overrides,
  };
}

function Harness({
  cards,
  missing = new Set<string>(),
  onOpen = () => {},
  onNeedPage = () => {},
}: {
  cards: ChannelCard[];
  missing?: Set<string>;
  onOpen?: (c: ChannelCard) => void;
  onNeedPage?: (page: number) => void;
}) {
  const [focus, setFocus] = useState(0);
  return (
    <>
      <button type="button">Before</button>
      <ChannelGrid
        label="Channels"
        total={cards.length}
        pageSize={120}
        cardAt={(i) => cards[i]}
        isMissing={(id) => missing.has(id)}
        onNeedPage={onNeedPage}
        onOpen={onOpen}
        initialScrollTop={0}
        focusIndex={focus}
        onFocusIndex={setFocus}
        onLeave={() => {}}
      />
      <button type="button">After</button>
    </>
  );
}

const many = (n: number) => Array.from({ length: n }, (_, i) => card(i));
const focusedName = () => (document.activeElement as HTMLElement | null)?.dataset.index;

describe("ChannelGrid", () => {
  it("counts columns from the width", () => {
    expect(columnsFor(0)).toBe(1);
    expect(columnsFor(176)).toBe(1);
    expect(columnsFor(800)).toBe(4);
  });

  it("exposes grid roles with the full size", () => {
    render(<Harness cards={many(30)} />);
    const grid = screen.getByRole("grid", { name: "Channels" });
    expect(grid).toHaveAttribute("aria-rowcount", "8");
    expect(grid).toHaveAttribute("aria-colcount", "4");
    const rows = within(grid).getAllByRole("row");
    expect(rows[0]).toHaveAttribute("aria-rowindex", "1");
    const cells = within(rows[0]).getAllByRole("gridcell");
    expect(cells.map((c) => c.getAttribute("aria-colindex"))).toEqual(["1", "2", "3", "4"]);
  });

  it("has one tabbable card and Tab leaves the grid", async () => {
    const user = userEvent.setup();
    render(<Harness cards={many(30)} />);
    const tabbable = screen
      .getAllByRole("button")
      .filter((b) => b.dataset.index !== undefined && b.tabIndex === 0);
    expect(tabbable).toHaveLength(1);
    await user.click(screen.getByRole("button", { name: "Before" }));
    await user.tab();
    expect(focusedName()).toBe("0");
    await user.tab();
    expect(screen.getByRole("button", { name: "After" })).toHaveFocus();
  });

  it("moves focus with arrows, Home/End, Ctrl+Home/End and Page keys", async () => {
    const user = userEvent.setup();
    // 18 cards in 5 rows: all rendered, since jsdom cannot scroll.
    render(<Harness cards={many(18)} />);
    await user.click(screen.getByRole("button", { name: "Before" }));
    await user.tab();

    const steps: [string, string][] = [
      ["{ArrowRight}", "1"],
      ["{ArrowRight}{ArrowRight}{ArrowRight}", "4"], // wraps to the next row
      ["{ArrowLeft}", "3"],
      ["{ArrowDown}", "7"],
      ["{ArrowUp}", "3"],
      ["{ArrowUp}", "3"], // first row: stays
      ["{ArrowDown}{Home}", "4"],
      ["{End}", "7"],
      ["{PageDown}", "15"], // two rows per screen
      ["{PageUp}", "7"],
      ["{Control>}{End}{/Control}", "17"],
      ["{ArrowDown}", "17"], // last row: stays
      ["{ArrowRight}", "17"],
      ["{Control>}{Home}{/Control}", "0"],
      ["{ArrowLeft}", "0"],
    ];
    for (const [keys, expected] of steps) {
      await user.keyboard(keys);
      expect(focusedName(), keys).toBe(expected);
    }
  });

  it("goes down to the last card when the next row is shorter", async () => {
    const user = userEvent.setup();
    render(<Harness cards={many(6)} />);
    await user.click(screen.getByRole("button", { name: "Before" }));
    await user.tab();
    await user.keyboard("{End}{ArrowDown}");
    expect(focusedName()).toBe("5");
  });

  it("opens a card with Enter or Space", async () => {
    const user = userEvent.setup();
    const onOpen = vi.fn();
    render(<Harness cards={many(5)} onOpen={onOpen} />);
    await user.click(screen.getByRole("button", { name: "Before" }));
    await user.tab();
    await user.keyboard("{Enter}");
    await user.keyboard("{ArrowRight} ");
    expect(onOpen.mock.calls.map(([c]) => (c as ChannelCard).id)).toEqual(["ch_0", "ch_1"]);
  });

  it("names cards with country, quality and health", () => {
    render(
      <Harness
        cards={[
          card(1, {
            name: "Euronews",
            countryName: "France",
            quality: "HD",
            healthStatus: "healthy",
            lastCheckedAt: minutesAgo(5),
          }),
          card(2, { name: "Zulu Music" }),
        ]}
      />,
    );
    expect(
      screen.getByRole("button", { name: /^Euronews, HD, France, Working, checked / }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Zulu Music, Unknown country, Not checked yet" }),
    ).toBeInTheDocument();
  });

  it("renders right-to-left names with dir=auto and the full name in title", () => {
    render(<Harness cards={[card(1, { name: "الجزيرة" })]} />);
    const name = screen.getByTitle("الجزيرة");
    expect(name).toHaveAttribute("dir", "auto");
    expect(name).toHaveTextContent("الجزيرة");
  });

  it("marks a removed channel", () => {
    render(<Harness cards={many(3)} missing={new Set(["ch_1"])} />);
    const gone = screen.getByRole("button", { name: /^Channel 1,/ });
    expect(gone).toHaveTextContent("This channel is no longer in your sources");
    expect(screen.getByRole("button", { name: /^Channel 0,/ })).not.toHaveTextContent("no longer");
  });

  it("requests the pages of the rendered rows", () => {
    const onNeedPage = vi.fn();
    render(<Harness cards={many(30)} onNeedPage={onNeedPage} />);
    expect(onNeedPage).toHaveBeenCalledWith(0);
    expect(onNeedPage).not.toHaveBeenCalledWith(1);
  });
});
