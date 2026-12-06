// 006 T006 — confirmation toasts (research.md R13).
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "./Toaster";
import { MAX_TOASTS, TOAST_MS, resetToasts, showToast } from "./toastStore";

describe("Toaster", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    resetToasts();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("shows confirmations politely and errors as alerts", () => {
    render(<Toaster />);
    act(() => {
      showToast({ message: "Added to Morning News" });
      showToast({ message: "The file could not be saved: disk full.", tone: "error" });
    });
    const polite = screen.getByTestId("toasts-polite");
    expect(polite).toHaveAttribute("aria-live", "polite");
    expect(within(polite).getByText("Added to Morning News")).toBeVisible();
    const urgent = screen.getByTestId("toasts-urgent");
    expect(urgent).toHaveAttribute("aria-live", "assertive");
    expect(within(urgent).getByText("The file could not be saved: disk full.")).toBeVisible();
  });

  it("keeps at most three, dropping the oldest", () => {
    render(<Toaster />);
    act(() => {
      for (let i = 1; i <= MAX_TOASTS + 1; i++) showToast({ message: `Toast ${i}` });
    });
    expect(screen.queryByText("Toast 1")).toBeNull();
    expect(screen.getByText("Toast 4")).toBeVisible();
    expect(screen.getAllByText(/^Toast \d$/)).toHaveLength(MAX_TOASTS);
  });

  it("closes after 8 seconds", () => {
    render(<Toaster />);
    act(() => void showToast({ message: "Removed Euronews" }));
    act(() => vi.advanceTimersByTime(TOAST_MS - 1));
    expect(screen.getByText("Removed Euronews")).toBeVisible();
    act(() => vi.advanceTimersByTime(1));
    expect(screen.queryByText("Removed Euronews")).toBeNull();
  });

  it("waits while hovered or focused (WCAG 2.2.1)", () => {
    render(<Toaster />);
    const undo = vi.fn();
    act(
      () => void showToast({ message: "Removed Euronews", action: { label: "Undo", run: undo } }),
    );
    const toast = screen.getByText("Removed Euronews").closest("li") as HTMLLIElement;

    fireEvent.mouseEnter(toast);
    act(() => vi.advanceTimersByTime(TOAST_MS * 3));
    expect(screen.getByText("Removed Euronews")).toBeVisible();
    fireEvent.mouseLeave(toast);

    act(() => screen.getByRole("button", { name: "Undo" }).focus());
    act(() => vi.advanceTimersByTime(TOAST_MS * 3));
    expect(screen.getByText("Removed Euronews")).toBeVisible();
    act(() => screen.getByRole("button", { name: "Undo" }).blur());

    act(() => vi.advanceTimersByTime(TOAST_MS));
    expect(screen.queryByText("Removed Euronews")).toBeNull();
    expect(undo).not.toHaveBeenCalled();
  });

  it("runs the action and closes", () => {
    render(<Toaster />);
    const undo = vi.fn();
    act(
      () => void showToast({ message: "Removed Euronews", action: { label: "Undo", run: undo } }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Undo" }));
    expect(undo).toHaveBeenCalledTimes(1);
    expect(screen.queryByText("Removed Euronews")).toBeNull();
  });

  it("closes with the keyboard", async () => {
    vi.useRealTimers();
    const user = userEvent.setup();
    render(<Toaster />);
    act(() => void showToast({ message: "Saved list.streamshelf.json" }));
    const close = screen.getByRole("button", { name: "Dismiss: Saved list.streamshelf.json" });
    act(() => close.focus());
    await user.keyboard("{Enter}");
    expect(screen.queryByText("Saved list.streamshelf.json")).toBeNull();
  });
});
