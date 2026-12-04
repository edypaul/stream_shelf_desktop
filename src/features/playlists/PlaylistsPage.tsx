import { ListVideo } from "lucide-react";
import { PlaceholderPage } from "../../components/EmptyState";

export function PlaylistsPage() {
  return (
    <PlaceholderPage
      heading="My Playlists"
      icon={ListVideo}
      title="No playlists yet"
      message="Creating your own playlists of favorite channels arrives in a future update."
    />
  );
}
