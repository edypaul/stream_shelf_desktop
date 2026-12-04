import { History } from "lucide-react";
import { PlaceholderPage } from "../../components/EmptyState";

export function RecentPage() {
  return (
    <PlaceholderPage
      heading="Recently Played"
      icon={History}
      title="Nothing here yet"
      message="Channels you play will be listed here once playback arrives in a future update."
    />
  );
}
