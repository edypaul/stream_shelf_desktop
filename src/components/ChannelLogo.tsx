// Channel logo area (contracts/ui.md "Channel card"): the cached logo when Show channel logos is
// on and the channel has one, otherwise initials on a neutral tile.
import { useEffect, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { initials, tileShade } from "../lib/initials";
import { useSettingsStore } from "../stores/settingsStore";

type ChannelLogoProps = {
  name: string;
  /** Needed for the logo image; without it only the placeholder is shown. */
  channelId?: string;
  /** The channel has a logo address (the address itself never reaches the page). */
  hasLogo?: boolean;
  /** Tailwind size classes for the square tile. */
  className?: string;
};

/**
 * The logo protocol address of a channel: `http://logo.localhost/<id>` on Windows,
 * `logo://localhost/<id>` elsewhere (contracts/commands.md "Logo protocol").
 */
export const logoSrc = (channelId: string) => convertFileSrc(channelId, "logo");

/** Decorative: the channel name is always given in text next to it. */
export function ChannelLogo({
  name,
  channelId,
  hasLogo = false,
  className = "h-28 w-28 text-3xl",
}: ChannelLogoProps) {
  const show = useSettingsStore((s) => s.settings?.showChannelLogos ?? false);
  const ensureLoaded = useSettingsStore((s) => s.ensureLoaded);
  // The channel whose logo failed to load; keyed by ID because grid cells are reused.
  const [failed, setFailed] = useState<string | null>(null);

  useEffect(() => {
    if (hasLogo) ensureLoaded();
  }, [hasLogo, ensureLoaded]);

  if (show && hasLogo && channelId && failed !== channelId) {
    return (
      <img
        src={logoSrc(channelId)}
        alt=""
        aria-hidden="true"
        loading="lazy"
        decoding="async"
        draggable={false}
        onError={() => setFailed(channelId)}
        className={`shrink-0 select-none rounded-lg bg-surface-2 object-contain p-1 ${className}`}
      />
    );
  }

  return (
    <span
      aria-hidden="true"
      data-testid="logo-placeholder"
      className={`flex shrink-0 select-none items-center justify-center rounded-lg font-display font-bold text-white/90 ${tileShade(name)} ${className}`}
    >
      {initials(name)}
    </span>
  );
}
