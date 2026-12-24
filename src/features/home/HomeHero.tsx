// Home's hero (specs/008-home-screen contracts/ui.md "Hero"): Continue watching or Featured,
// with the channel's health and last check, Play and Details. Never promises a stream works
// (constitution Principle III).
import { Play, Info } from "lucide-react";
import { ChannelLogo } from "../../components/ChannelLogo";
import { CheckedAgo, HealthChip } from "../../components/HealthChip";
import { NowHero } from "../../components/NowNext";
import type { ChannelCard, HomeHero as Hero } from "../../lib/tauri";
import { relativeTime } from "../../lib/time";
import { useScanStore } from "../../stores/scanStore";
import { usePlayerStore } from "../player/playerStore";
import { liveCannotPlay } from "../../lib/health";

const button =
  "inline-flex items-center gap-2 rounded-md px-4 py-2 text-sm font-semibold motion-safe:transition-colors";
const primary = `${button} bg-accent-button text-on-accent hover:bg-accent-button-hover`;
const secondary = `${button} border border-border bg-surface-2 text-text hover:bg-border`;

type ChannelHero = Extract<Hero, { card: ChannelCard }>;

export function HomeHero({
  hero,
  onDetails,
}: {
  hero: ChannelHero;
  /** Open the detail panel; `opener` gets focus back when it closes. */
  onDetails: (channelId: string, opener: HTMLElement) => void;
}) {
  const { card } = hero;
  const live = useScanStore((s) => s.live.get(card.id));
  const health = live?.health ?? card.healthStatus;
  const checkedAt = live?.lastCheckedAt ?? card.lastCheckedAt;
  const cannotPlay = liveCannotPlay(live, card.cannotPlay);
  const label = hero.kind === "continue_watching" ? "Continue watching" : "Featured";
  const titleId = `home-hero-${card.id}`;

  return (
    <section
      aria-labelledby={titleId}
      className="relative overflow-hidden rounded-2xl border border-border bg-gradient-to-br from-surface-2 via-surface to-bg px-8 py-8 forced-colors:bg-none"
    >
      <div
        aria-hidden="true"
        className="pointer-events-none absolute -right-24 -top-24 h-72 w-72 rounded-full bg-accent/15 blur-3xl forced-colors:hidden"
      />
      <div className="relative flex flex-wrap items-center gap-6">
        <ChannelLogo
          name={card.name}
          channelId={card.id}
          hasLogo={card.hasLogo}
          className="h-24 w-24 text-2xl"
        />
        <div className="min-w-0 flex-1 basis-64">
          <p className="text-sm font-semibold uppercase tracking-wide text-muted">{label}</p>
          <h2
            id={titleId}
            dir="auto"
            className="font-display mt-1 break-words text-3xl font-bold tracking-tight"
          >
            {card.name}
          </h2>
          <p className="mt-2 flex flex-wrap items-center gap-x-3 gap-y-1 text-sm text-muted">
            <span>{card.countryName ?? "Unknown country"}</span>
            <HealthChip status={health} cannotPlay={cannotPlay} />
            {checkedAt && health !== "checking" && <CheckedAgo at={checkedAt} />}
            {hero.kind === "continue_watching" && <span>Played {relativeTime(hero.playedAt)}</span>}
          </p>
          <div className="mt-1">
            <NowHero channelId={card.id} />
          </div>
          <div className="mt-5 flex flex-wrap gap-3">
            <button
              type="button"
              className={primary}
              aria-label={`Play ${card.name}`}
              onClick={(e) =>
                void usePlayerStore
                  .getState()
                  .play({ id: card.id, name: card.name }, e.currentTarget)
              }
            >
              <Play aria-hidden="true" className="h-4 w-4" />
              Play
            </button>
            <button
              type="button"
              className={secondary}
              aria-label={`Details for ${card.name}`}
              onClick={(e) => onDetails(card.id, e.currentTarget)}
            >
              <Info aria-hidden="true" className="h-4 w-4" />
              Details
            </button>
          </div>
        </div>
      </div>
    </section>
  );
}
