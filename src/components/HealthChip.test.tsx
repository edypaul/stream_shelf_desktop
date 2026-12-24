// 003 T021 — health display (contracts/ui.md "Health display", FR-024)
import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { HealthStatus } from "../lib/tauri";
import { HealthChip, HealthSummary } from "./HealthChip";

const LABELS: [HealthStatus, string][] = [
  ["unknown", "Not checked yet"],
  ["checking", "Checking…"],
  ["healthy", "Working"],
  ["degraded", "Unstable"],
  ["unavailable", "Not working"],
];

describe("HealthChip", () => {
  it.each(LABELS)("shows %s as a text label with an icon, never colour alone", (status, label) => {
    const { container } = render(<HealthChip status={status} />);
    const chip = screen.getByText(label);
    expect(chip).toBeVisible();
    // The icon is decorative; the label carries the meaning.
    const icon = container.querySelector("svg");
    expect(icon).not.toBeNull();
    expect(icon).toHaveAttribute("aria-hidden", "true");
  });

  it("never uses the words guaranteed, live or online", () => {
    for (const [status] of LABELS) {
      const { container, unmount } = render(<HealthChip status={status} />);
      expect(container.textContent).not.toMatch(/guaranteed|live|online/i);
      unmount();
    }
  });

  it("only spins the checking icon when motion is allowed", () => {
    const { container } = render(<HealthChip status="checking" />);
    expect(container.querySelector("svg")?.getAttribute("class")).toContain(
      "motion-safe:animate-spin",
    );
  });
});

describe("HealthSummary", () => {
  const minutesAgo = (m: number) => new Date(Date.now() - m * 60_000).toISOString();

  it("adds the reason and May be temporary for a temporary failure", () => {
    render(
      <HealthSummary
        status="unavailable"
        reason="timeout"
        failureKind="temporary"
        lastCheckedAt={minutesAgo(12)}
      />,
    );
    expect(screen.getByText("Not working")).toBeVisible();
    expect(screen.getByText("Timed out · May be temporary")).toBeVisible();
    const checked = screen.getByText("Checked 12 minutes ago");
    expect(checked).toHaveAttribute("title");
    expect(checked.tagName).toBe("TIME");
  });

  it("shows a confirmed failure without May be temporary", () => {
    render(<HealthSummary status="unavailable" reason="not_found" failureKind="confirmed" />);
    expect(screen.getByText("Stream not found")).toBeVisible();
    expect(screen.queryByText(/may be temporary/i)).not.toBeInTheDocument();
  });

  it("explains Unstable", () => {
    render(<HealthSummary status="degraded" reason="recently_unreachable" />);
    expect(screen.getByText("Unstable")).toBeVisible();
    expect(screen.getByText("Recently unreachable")).toBeVisible();
  });

  it("shows no reason for Working or unchecked channels", () => {
    render(<HealthSummary status="healthy" lastCheckedAt={minutesAgo(0)} />);
    expect(screen.getByText("Working")).toBeVisible();
    expect(screen.getByText("Checked just now")).toBeVisible();
    render(<HealthSummary status="unknown" />);
    expect(screen.queryByText(/checked .* ago/i)).not.toBeInTheDocument();
  });
});

// 010 T025: "Can't be played here" (specs/010 contracts/ui.md "Health label").
describe("HealthChip that can't be played here", () => {
  it("adds the text, its own icon and a dashed border for Working and Unstable", () => {
    for (const [status, label] of [
      ["healthy", "Working · Can't be played here"],
      ["degraded", "Unstable · Can't be played here"],
    ] as const) {
      const { container, unmount } = render(<HealthChip status={status} cannotPlay="video_hevc" />);
      const chip = screen.getByText(label);
      expect(chip).toHaveClass("border-dashed");
      expect(chip.textContent).toBe(label);
      expect(container.querySelector("svg")).toHaveAttribute("aria-hidden", "true");
      unmount();
    }
  });

  it("is a plain label for other states, and without a code", () => {
    render(<HealthChip status="unavailable" cannotPlay="dash" />);
    expect(screen.getByText("Not working")).not.toHaveClass("border-dashed");
    render(<HealthChip status="healthy" cannotPlay={null} />);
    expect(screen.getByText("Working")).not.toHaveClass("border-dashed");
  });

  it("the summary carries it too", () => {
    render(<HealthSummary status="healthy" cannotPlay="flv" />);
    expect(screen.getByText("Working · Can't be played here")).toBeVisible();
  });
});
