// Channel logo area (contracts/ui.md "Channel card"). For now only the placeholder: initials on a
// neutral tile. The cached logo image arrives with "Show channel logos" (tasks.md T047).
import { initials, tileShade } from "../lib/initials";

type ChannelLogoProps = {
  name: string;
  /** Tailwind size classes for the square tile. */
  className?: string;
};

/** Decorative: the channel name is always given in text next to it. */
export function ChannelLogo({ name, className = "h-28 w-28 text-3xl" }: ChannelLogoProps) {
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
