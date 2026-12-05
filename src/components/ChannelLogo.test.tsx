// 004 T043 — channel logos (contracts/ui.md "Channel card", "Settings → Show channel logos").
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { mockConvertFileSrc, mockIPC } from "@tauri-apps/api/mocks";
import { beforeEach, describe, expect, it } from "vitest";
import type { Settings } from "../lib/tauri";
import { initialSettingsState, useSettingsStore } from "../stores/settingsStore";
import { SETTINGS } from "../test/sourcesBackend";
import { ChannelLogo } from "./ChannelLogo";

const ID = "3f2a9c10-aaaa-4bbb-8ccc-0123456789ab";

function settings(showChannelLogos: boolean) {
  useSettingsStore.setState({ settings: { ...SETTINGS, showChannelLogos } });
}

const image = () => document.querySelector("img");

describe("ChannelLogo", () => {
  beforeEach(() => {
    useSettingsStore.setState(initialSettingsState);
    mockConvertFileSrc("windows");
  });

  it("shows only initials when the setting is off", () => {
    settings(false);
    render(<ChannelLogo name="Euronews English" channelId={ID} hasLogo />);
    expect(image()).toBeNull();
    expect(screen.getByTestId("logo-placeholder")).toHaveTextContent("EE");
  });

  it("shows only initials when the channel has no logo", () => {
    settings(true);
    render(<ChannelLogo name="Euronews English" channelId={ID} hasLogo={false} />);
    expect(image()).toBeNull();
    expect(screen.getByTestId("logo-placeholder")).toBeInTheDocument();
  });

  it("loads the logo lazily from the logo protocol when on", () => {
    settings(true);
    render(<ChannelLogo name="Euronews English" channelId={ID} hasLogo />);
    const img = image();
    expect(img).not.toBeNull();
    expect(img).toHaveAttribute("src", `http://logo.localhost/${ID}`);
    expect(img).toHaveAttribute("loading", "lazy");
    expect(img).toHaveAttribute("alt", "");
    expect(img).toHaveAttribute("aria-hidden", "true");
    expect(screen.queryByTestId("logo-placeholder")).toBeNull();
  });

  it("falls back to the placeholder when the logo cannot be loaded", () => {
    settings(true);
    const { rerender } = render(<ChannelLogo name="Euronews English" channelId={ID} hasLogo />);
    const img = image();
    if (!img) throw new Error("no image");
    fireEvent.error(img);
    expect(image()).toBeNull();
    expect(screen.getByTestId("logo-placeholder")).toBeInTheDocument();
    // A reused cell showing another channel tries again.
    rerender(<ChannelLogo name="Other" channelId="other-id" hasLogo />);
    expect(image()).toHaveAttribute("src", "http://logo.localhost/other-id");
  });

  it("removes every logo at once when the setting is turned off", () => {
    settings(true);
    render(
      <>
        <ChannelLogo name="One" channelId="one" hasLogo />
        <ChannelLogo name="Two" channelId="two" hasLogo />
      </>,
    );
    expect(document.querySelectorAll("img")).toHaveLength(2);
    act(() => settings(false));
    expect(document.querySelectorAll("img")).toHaveLength(0);
    expect(screen.getAllByTestId("logo-placeholder")).toHaveLength(2);
  });

  it("loads the settings once when they are not loaded yet", async () => {
    let loads = 0;
    const current: Settings = { ...SETTINGS, showChannelLogos: true };
    mockIPC((cmd) => {
      if (cmd === "get_settings") {
        loads += 1;
        return current;
      }
      return null;
    });
    render(
      <>
        <ChannelLogo name="One" channelId="one" hasLogo />
        <ChannelLogo name="Two" channelId="two" hasLogo />
      </>,
    );
    await waitFor(() => expect(document.querySelectorAll("img")).toHaveLength(2));
    expect(loads).toBe(1);
  });
});
