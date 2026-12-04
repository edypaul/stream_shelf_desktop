import type { SkipReason } from "../../../lib/tauri";

/** contracts/ui.md → "Skip reason wording". */
export const SKIP_REASON_TEXT: Record<SkipReason, string> = {
  missing_stream_url: "Missing stream URL",
  unsupported_scheme: "Not an http/https link",
  invalid_url: "Invalid link",
  url_has_credentials: "Link contains a username or password",
  field_too_long: "Text too long",
};

/** Source names: 1–80 characters after trimming (data-model.md `Source.displayName`). */
export const MAX_SOURCE_NAME = 80;

export function sourceNameError(raw: string): string | null {
  const length = [...raw.trim()].length;
  return length === 0 || length > MAX_SOURCE_NAME ? "Source name must be 1–80 characters." : null;
}
