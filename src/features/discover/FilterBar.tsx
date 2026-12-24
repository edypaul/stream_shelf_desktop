// Discover filters (specs/004-discovery-experience contracts/ui.md "Discover"): a popover list
// per filter with counts, the health choice, the sort, one chip per chosen value and Clear all.
import {
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { Check, ChevronDown, X } from "lucide-react";
import type {
  DiscoverFacets,
  DiscoverQuery,
  DiscoverSort,
  FacetValue,
  Genre,
  HealthFilter,
} from "../../lib/tauri";
import { GENRE_LABEL } from "../../lib/genres";
import { DEFAULT_QUERY, useDiscoverStore } from "../../stores/discoverStore";

/** Same wording as the Phase 3 channel list; contract order. */
export const HEALTH_CHOICES: readonly { value: HealthFilter; label: string }[] = [
  { value: "all", label: "All" },
  { value: "playable", label: "Working & unstable" },
  { value: "unavailable", label: "Not working" },
  { value: "unknown", label: "Not checked yet" },
  // 010 (specs/010 contracts/ui.md "Health filter").
  { value: "cannot_play", label: "Can't be played here" },
];

/** The facet count for a health choice (counts are keyed in camelCase). */
const healthCount = (counts: DiscoverFacets["health"], value: HealthFilter): number =>
  value === "cannot_play" ? counts.cannotPlay : counts[value];

export const SORTS: readonly { value: DiscoverSort; label: string }[] = [
  { value: "name", label: "Name" },
  { value: "country", label: "Country" },
  { value: "recently_added", label: "Recently added" },
  { value: "reliability", label: "Reliability" },
];

/** More values than this get a filter box (contracts/ui.md). */
export const FILTER_BOX_ABOVE = 12;

type ListKey = "countries" | "languages" | "genres" | "sources";

const LISTS: readonly { key: ListKey; label: string; plural: string }[] = [
  { key: "countries", label: "Country", plural: "countries" },
  { key: "languages", label: "Language", plural: "languages" },
  { key: "genres", label: "Genre", plural: "genres" },
  { key: "sources", label: "Source", plural: "sources" },
];

/** Lower case without accents, for the filter box. */
const loose = (s: string) => s.normalize("NFKD").replace(/\p{M}/gu, "").toLocaleLowerCase();

const chosenOf = (query: DiscoverQuery, key: ListKey): string[] => query[key];

function labelOf(facets: DiscoverFacets | null, key: ListKey, value: string): string {
  const found = facets?.[key].find((v) => v.value === value);
  if (found) return found.label;
  if (value === "unknown") return "Unknown";
  if (key === "genres") return GENRE_LABEL[value as Genre] ?? value;
  return value;
}

const triggerClass = (active: boolean) =>
  `inline-flex items-center gap-1.5 rounded-md border px-3 py-1.5 text-sm hover:bg-surface-2 ${
    active ? "border-text/70 font-semibold text-text" : "border-border text-text"
  }`;

/** A button that opens a panel below it; Escape, Tab away or a click outside closes it. */
function Popover({
  label,
  text,
  active,
  open,
  onOpenChange,
  children,
}: {
  label: string;
  text: ReactNode;
  active: boolean;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  children: ReactNode;
}) {
  const panelId = useId();
  const rootRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!open) return;
    function onDown(e: MouseEvent) {
      if (!rootRef.current?.contains(e.target as Node)) onOpenChange(false);
    }
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  }, [open, onOpenChange]);

  // Focus the filter box, else the first chosen option, else the first option.
  useEffect(() => {
    if (!open) return;
    const panel = document.getElementById(panelId);
    const target =
      panel?.querySelector<HTMLElement>("input") ??
      panel?.querySelector<HTMLElement>('[role="option"][tabindex="0"]');
    target?.focus();
  }, [open, panelId]);

  return (
    // Not itself interactive: catches Escape and focus leaving from the trigger and the panel.
    // eslint-disable-next-line jsx-a11y/no-static-element-interactions
    <div
      ref={rootRef}
      className="relative"
      onKeyDown={(e) => {
        if (e.key === "Escape" && open) {
          e.preventDefault();
          e.stopPropagation();
          onOpenChange(false);
          triggerRef.current?.focus();
        }
      }}
      onBlur={(e) => {
        if (open && !rootRef.current?.contains(e.relatedTarget as Node | null)) {
          onOpenChange(false);
        }
      }}
    >
      <button
        ref={triggerRef}
        type="button"
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={open ? panelId : undefined}
        aria-label={label}
        onClick={() => onOpenChange(!open)}
        className={triggerClass(active)}
      >
        {text}
        <ChevronDown aria-hidden="true" className="h-4 w-4 text-muted" />
      </button>
      {open && (
        <div
          id={panelId}
          className="absolute left-0 top-full z-20 mt-1 w-72 rounded-lg border border-border bg-surface p-2 shadow-2xl"
        >
          {children}
        </div>
      )}
    </div>
  );
}

/** Options with roving focus; arrows, Home/End move, Space/Enter choose. */
function Options({
  label,
  multi,
  options,
  onChoose,
}: {
  label: string;
  multi: boolean;
  options: { value: string; label: string; count: number | null; selected: boolean }[];
  onChoose: (value: string) => void;
}) {
  const refs = useRef<(HTMLLIElement | null)[]>([]);
  const firstSelected = options.findIndex((o) => o.selected);
  const [active, setActive] = useState(Math.max(0, firstSelected));
  const current = Math.min(active, Math.max(0, options.length - 1));

  function move(next: number) {
    const i = Math.max(0, Math.min(options.length - 1, next));
    setActive(i);
    refs.current[i]?.focus();
  }

  function onKeyDown(e: KeyboardEvent<HTMLUListElement>) {
    const moves: Record<string, number> = {
      ArrowDown: current + 1,
      ArrowUp: current - 1,
      Home: 0,
      End: options.length - 1,
    };
    if (e.key in moves) {
      e.preventDefault();
      move(moves[e.key]);
    } else if (e.key === " " || e.key === "Enter") {
      e.preventDefault();
      const option = options[current];
      if (option) onChoose(option.value);
    }
  }

  if (options.length === 0) {
    return <p className="px-2 py-1.5 text-sm text-muted">No values</p>;
  }
  return (
    <ul
      role="listbox"
      aria-label={label}
      aria-multiselectable={multi}
      onKeyDown={onKeyDown}
      className="max-h-72 overflow-y-auto"
    >
      {options.map((o, i) => (
        // Keys are handled by the listbox (roving focus), clicks here.
        // eslint-disable-next-line jsx-a11y/click-events-have-key-events
        <li
          key={o.value}
          ref={(el) => {
            refs.current[i] = el;
          }}
          role="option"
          aria-label={o.count === null ? o.label : `${o.label} ${o.count.toLocaleString()}`}
          aria-selected={o.selected}
          tabIndex={i === current ? 0 : -1}
          onClick={() => {
            setActive(i);
            onChoose(o.value);
          }}
          onFocus={() => setActive(i)}
          className="flex cursor-pointer items-center gap-2 rounded px-2 py-1.5 text-sm text-text hover:bg-surface-2 focus-visible:-outline-offset-2"
        >
          <span
            aria-hidden="true"
            className={`flex h-4 w-4 shrink-0 items-center justify-center border ${
              multi ? "rounded" : "rounded-full"
            } ${o.selected ? "border-text bg-text text-bg" : "border-muted"}`}
          >
            {o.selected && <Check className="h-3 w-3" />}
          </span>
          <span dir="auto" className="min-w-0 flex-1 truncate">
            {o.label}
          </span>
          {o.count !== null && <span className="text-muted">{o.count.toLocaleString()}</span>}
        </li>
      ))}
    </ul>
  );
}

function ValueList({
  label,
  plural,
  values,
  chosen,
  onToggle,
}: {
  label: string;
  plural: string;
  values: FacetValue[] | null;
  chosen: string[];
  onToggle: (value: string) => void;
}) {
  const [filter, setFilter] = useState("");
  const shown = useMemo(() => {
    const words = loose(filter).split(/\s+/).filter(Boolean);
    return (values ?? []).filter((v) => words.every((w) => loose(v.label).includes(w)));
  }, [values, filter]);

  if (values === null) return <p className="px-2 py-1.5 text-sm text-muted">Loading…</p>;
  return (
    <>
      {values.length > FILTER_BOX_ABOVE && (
        <input
          type="search"
          aria-label={`Filter ${plural}`}
          placeholder={`Filter ${plural}…`}
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              e.currentTarget.parentElement
                ?.querySelector<HTMLElement>('[role="option"][tabindex="0"]')
                ?.focus();
            }
          }}
          className="mb-2 w-full rounded-md border border-border bg-bg px-2 py-1.5 text-sm text-text placeholder:text-muted"
        />
      )}
      <Options
        label={label}
        multi
        options={shown.map((v) => ({ ...v, selected: chosen.includes(v.value) }))}
        onChoose={onToggle}
      />
    </>
  );
}

export function FilterBar() {
  const query = useDiscoverStore((s) => s.query);
  const facets = useDiscoverStore((s) => s.facets);
  const setQuery = useDiscoverStore((s) => s.setQuery);
  const [open, setOpen] = useState<string | null>(null);
  const sortId = useId();

  const toggle = (key: ListKey, value: string) => {
    const chosen = chosenOf(query, key);
    const next = chosen.includes(value) ? chosen.filter((v) => v !== value) : [...chosen, value];
    setQuery({ [key]: next } as Partial<DiscoverQuery>);
  };

  const chips = LISTS.flatMap(({ key }) =>
    chosenOf(query, key).map((value) => ({ key, value, label: labelOf(facets, key, value) })),
  );
  const healthLabel = HEALTH_CHOICES.find((h) => h.value === query.health)?.label ?? "";
  const anything =
    chips.length > 0 || query.text.trim() !== "" || query.health !== DEFAULT_QUERY.health;

  return (
    <div className="mt-3">
      <div className="flex flex-wrap items-center gap-2">
        {LISTS.map(({ key, label, plural }) => {
          const chosen = chosenOf(query, key);
          return (
            <Popover
              key={key}
              label={chosen.length > 0 ? `${label}, ${chosen.length} chosen` : label}
              text={
                <>
                  {label}
                  {chosen.length > 0 && (
                    <span className="rounded bg-surface-2 px-1.5 text-xs">{chosen.length}</span>
                  )}
                </>
              }
              active={chosen.length > 0}
              open={open === key}
              onOpenChange={(o) => setOpen(o ? key : null)}
            >
              <ValueList
                label={label}
                plural={plural}
                values={facets?.[key] ?? null}
                chosen={chosen}
                onToggle={(value) => toggle(key, value)}
              />
            </Popover>
          );
        })}
        <Popover
          label={`Health: ${healthLabel}`}
          text={`Health: ${healthLabel}`}
          active={query.health !== DEFAULT_QUERY.health}
          open={open === "health"}
          onOpenChange={(o) => setOpen(o ? "health" : null)}
        >
          <Options
            label="Health"
            multi={false}
            options={HEALTH_CHOICES.map((h) => ({
              ...h,
              count: facets ? healthCount(facets.health, h.value) : null,
              selected: h.value === query.health,
            }))}
            onChoose={(value) => {
              setOpen(null);
              setQuery({ health: value as HealthFilter });
            }}
          />
        </Popover>

        <span className="ml-auto inline-flex items-center gap-2 text-sm">
          <label htmlFor={sortId} className="text-muted">
            Sort by
          </label>
          <select
            id={sortId}
            value={query.sort}
            onChange={(e) => setQuery({ sort: e.target.value as DiscoverSort })}
            className="rounded-md border border-border bg-surface px-2 py-1.5 text-text"
          >
            {SORTS.map((s) => (
              <option key={s.value} value={s.value}>
                {s.label}
              </option>
            ))}
          </select>
        </span>
      </div>

      {anything && (
        <div className="mt-2 flex flex-wrap items-center gap-2">
          {chips.map((chip) => (
            <button
              key={`${chip.key}:${chip.value}`}
              type="button"
              aria-label={`Remove filter: ${chip.label}`}
              onClick={() => toggle(chip.key, chip.value)}
              className="inline-flex items-center gap-1 rounded-full border border-border bg-surface px-3 py-1 text-sm text-text hover:bg-surface-2"
            >
              <span dir="auto">{chip.label}</span>
              <X aria-hidden="true" className="h-3.5 w-3.5 text-muted" />
            </button>
          ))}
          <button
            type="button"
            onClick={() =>
              setQuery({
                text: "",
                countries: [],
                languages: [],
                genres: [],
                sources: [],
                health: DEFAULT_QUERY.health,
              })
            }
            className="text-sm text-text underline underline-offset-2 hover:text-accent"
          >
            Clear all
          </button>
        </div>
      )}
    </div>
  );
}
