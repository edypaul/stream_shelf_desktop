import { Clapperboard } from "lucide-react";
import { BrowsePage } from "../browse/BrowsePage";

/** `#/genres` (specs/004-discovery-experience contracts/ui.md "Browse pages"). */
export function GenresPage() {
  return <BrowsePage kind="genre" heading="Genres" icon={Clapperboard} />;
}
