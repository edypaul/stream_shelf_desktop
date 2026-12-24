// One Discover card (contracts/ui.md "Channel card"): logo or initials, the name (two lines,
// `dir="auto"`), country with quality, and the health chip. One button per card.
import { ChannelLogo } from "../../components/ChannelLogo";
import { CheckedAgo, HealthChip } from "../../components/HealthChip";
import { healthLabel } from "../../lib/health";
import type { ChannelCard as Card } from "../../lib/tauri";
import { relativeTime } from "../../lib/time";

export const MISSING_TEXT = "This channel is no longer in your sources";

/** "Euronews, HD, France, Working, checked 5 minutes ago". */
export function cardLabel(card: Card): string {
  const parts = [card.name];
  if (card.quality) parts.push(card.quality);
  parts.push(
    card.countryName ?? "Unknown country",
    healthLabel(card.healthStatus, card.cannotPlay),
  );
  if (card.lastCheckedAt && card.healthStatus !== "checking") {
    parts.push(`checked ${relativeTime(card.lastCheckedAt)}`);
  }
  return parts.join(", ");
}

type ChannelCardProps = {
  card: Card;
  index: number;
  /** Removed from the sources since it was listed (FR-017). */
  missing: boolean;
  tabbable: boolean;
  onOpen: () => void;
  onFocus: () => void;
};

export function ChannelCard({ card, index, missing, tabbable, onOpen, onFocus }: ChannelCardProps) {
  return (
    <button
      type="button"
      data-index={index}
      tabIndex={tabbable ? 0 : -1}
      aria-label={missing ? `${card.name}, ${MISSING_TEXT}` : cardLabel(card)}
      onClick={onOpen}
      onFocus={onFocus}
      className={`flex h-full w-full flex-col items-center rounded-xl border border-border bg-surface p-3 text-left hover:bg-surface-2 motion-safe:transition-transform motion-safe:hover:-translate-y-0.5 motion-safe:focus-visible:-translate-y-0.5 ${
        missing ? "opacity-60" : ""
      }`}
    >
      <ChannelLogo name={card.name} channelId={card.id} hasLogo={card.hasLogo} />
      <span
        dir="auto"
        title={card.name}
        className="mt-2 line-clamp-2 w-full break-words text-sm font-semibold text-text"
      >
        {card.name}
      </span>
      {missing ? (
        <span className="mt-1 w-full text-xs text-muted">{MISSING_TEXT}</span>
      ) : (
        <>
          <span className="mt-1 flex w-full min-w-0 items-center gap-1.5 text-xs text-muted">
            <span className="truncate">{card.countryName ?? "Unknown country"}</span>
            {card.quality && (
              <span className="shrink-0 rounded border border-text/60 px-1 leading-tight text-text">
                {card.quality}
              </span>
            )}
          </span>
          <span className="mt-auto flex w-full flex-col items-start gap-0.5 pt-1.5 text-xs text-muted">
            <HealthChip status={card.healthStatus} cannotPlay={card.cannotPlay} />
            {card.lastCheckedAt && card.healthStatus !== "checking" && (
              <CheckedAgo at={card.lastCheckedAt} />
            )}
          </span>
        </>
      )}
    </button>
  );
}
