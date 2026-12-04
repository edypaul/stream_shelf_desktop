import { Clapperboard } from "lucide-react";
import { PlaceholderPage } from "../../components/EmptyState";

export function GenresPage() {
  return (
    <PlaceholderPage
      heading="Genres"
      icon={Clapperboard}
      title="No genres yet"
      message="News, sports, movies, music, and more will appear here once channel sources are available."
    />
  );
}
