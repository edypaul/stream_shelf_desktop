// Mirrors the backend's settings ranges for instant inline feedback (research.md R7).
// The backend (src-tauri/src/models/settings.rs) remains authoritative.
import type { SettingKey } from "../../lib/tauri";

type BaseField = {
  key: SettingKey;
  label: string;
  description: string;
  /** Shows FUTURE_HINT: the setting has no effect yet. */
  future?: boolean;
};

export type BoolField = BaseField & { kind: "bool" };

export type IntField = BaseField & {
  kind: "int";
  unit: string;
  min: number;
  max: number;
  rangeMessage: string;
};

export type SettingField = BoolField | IntField;

export const FUTURE_HINT = "Takes effect in a future update";

export const SETTING_FIELDS: readonly SettingField[] = [
  {
    key: "scanOnStartup",
    kind: "bool",
    label: "Scan on startup",
    description: "Check channel sources in the background each time StreamShelf starts.",
  },
  {
    key: "cacheTtlHours",
    kind: "int",
    label: "Check freshness",
    unit: "hours",
    min: 1,
    max: 168,
    rangeMessage: "Check freshness must be between 1 and 168 hours.",
    description: "How long a stream check result is trusted before it is checked again.",
  },
  {
    key: "maxConcurrentChecks",
    kind: "int",
    label: "Maximum concurrent checks",
    unit: "checks",
    min: 1,
    max: 32,
    rangeMessage: "Maximum concurrent checks must be between 1 and 32.",
    description: "How many streams may be checked at the same time.",
  },
  {
    key: "networkTimeoutSecs",
    kind: "int",
    label: "Network timeout",
    unit: "seconds",
    min: 2,
    max: 60,
    rangeMessage: "Network timeout must be between 2 and 60 seconds.",
    description: "How long to wait for a stream to respond before giving up.",
  },
  {
    key: "keepPlaybackHistory",
    kind: "bool",
    label: "Keep playback history",
    description: "Remember the channels you play on this device, for Recently Played.",
  },
  {
    key: "showChannelLogos",
    kind: "bool",
    label: "Show channel logos",
    description:
      "Logos are downloaded from the servers listed in your catalogs. Those servers can see your IP address. Turning this off deletes downloaded logos.",
  },
];

/** Returns an error message, or null if `raw` is a whole number within range. */
export function validateIntInput(field: IntField, raw: string): string | null {
  const trimmed = raw.trim();
  if (!/^-?\d+$/.test(trimmed)) {
    return `${field.label} must be a whole number. ${field.rangeMessage}`;
  }
  const value = Number(trimmed);
  return value >= field.min && value <= field.max ? null : field.rangeMessage;
}
