import { Globe } from "lucide-react";
import { BrowsePage } from "../browse/BrowsePage";

/** `#/countries` (specs/004-discovery-experience contracts/ui.md "Browse pages"). */
export function CountriesPage() {
  return <BrowsePage kind="country" heading="Countries" icon={Globe} />;
}
