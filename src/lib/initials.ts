// Logo placeholder (specs/004-discovery-experience research.md R11): initials on a neutral tile
// whose shade comes from a hash of the name. Decorative only; it never carries meaning.

/** Neutral tile shades, picked by name hash. Text stays readable on all of them. */
export const TILE_SHADES = [
  "bg-slate-700",
  "bg-zinc-700",
  "bg-stone-700",
  "bg-neutral-700",
  "bg-slate-600",
  "bg-zinc-600",
] as const;

/** First letters of up to two words, upper-cased; "TV" when the name has no letters or digits. */
export function initials(name: string): string {
  const words = name
    .split(/[\s\-_/.:|]+/u)
    .map((w) => w.match(/[\p{L}\p{N}]/u)?.[0])
    .filter((c): c is string => c !== undefined);
  if (words.length === 0) return "TV";
  return words.slice(0, 2).join("").toLocaleUpperCase();
}

/** A stable 32-bit FNV-1a hash of the name. */
export function nameHash(name: string): number {
  let h = 0x811c9dc5;
  for (const ch of name) {
    h ^= ch.codePointAt(0) ?? 0;
    h = Math.imul(h, 0x01000193);
  }
  return h >>> 0;
}

/** The tile shade for a name: always the same for the same name. */
export const tileShade = (name: string) => TILE_SHADES[nameHash(name) % TILE_SHADES.length];
