import { Languages } from "lucide-react";
import { BrowsePage } from "../browse/BrowsePage";

/** `#/languages` (specs/004-discovery-experience contracts/ui.md "Browse pages"). */
export function LanguagesPage() {
  return <BrowsePage kind="language" heading="Languages" icon={Languages} />;
}
