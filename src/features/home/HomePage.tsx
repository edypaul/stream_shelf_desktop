import { Info, Tv } from "lucide-react";

/** Home: hero placeholder + scan status line (spec FR-006). */
export function HomePage() {
  return (
    <div className="px-10 py-8">
      <section
        aria-labelledby="home-hero-title"
        className="relative overflow-hidden rounded-2xl border border-border bg-gradient-to-br from-surface-2 via-surface to-bg px-10 py-16"
      >
        <div
          aria-hidden="true"
          className="pointer-events-none absolute -right-24 -top-24 h-80 w-80 rounded-full bg-accent/15 blur-3xl"
        />
        <Tv aria-hidden="true" className="mb-6 h-12 w-12 text-accent" />
        <h1
          id="home-hero-title"
          className="font-display max-w-2xl text-4xl font-bold tracking-tight lg:text-5xl"
        >
          Welcome to StreamShelf
        </h1>
        <p className="mt-4 max-w-xl text-lg text-muted">
          Free live TV from public catalogs — checked, organized, and ready to play.
        </p>
      </section>

      <p className="mt-6 flex items-center gap-2 text-sm text-muted">
        <Info aria-hidden="true" className="h-4 w-4" />
        <span>No channel sources loaded yet</span>
        <span aria-hidden="true">·</span>
        <span>Channel discovery arrives in a future update.</span>
      </p>
    </div>
  );
}
