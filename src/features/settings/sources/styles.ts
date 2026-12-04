// Shared button styles for the Sources UI (Phase 1 theme tokens, contrast-checked).
const base =
  "inline-flex items-center justify-center gap-2 rounded-md px-4 py-2 text-sm font-semibold motion-safe:transition-colors disabled:cursor-not-allowed disabled:opacity-50";

export const buttonPrimary = `${base} bg-accent-button text-on-accent hover:bg-accent-button-hover`;
export const buttonSecondary = `${base} border border-border bg-surface-2 text-text hover:bg-border`;
export const buttonDanger = `${base} border border-danger/60 bg-surface-2 text-danger hover:bg-danger/10`;
export const buttonSmall =
  "inline-flex items-center gap-1.5 rounded-md border border-border bg-surface-2 px-3 py-1.5 text-sm text-text motion-safe:transition-colors hover:bg-border disabled:cursor-not-allowed disabled:opacity-50";

/** Outlined pill: text plus border, never colour alone (contracts/ui.md "Visual rules"). */
export const pill = "inline-flex items-center rounded border px-1.5 py-0.5 text-xs leading-none";
