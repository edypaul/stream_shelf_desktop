import { Compass } from "lucide-react";
import { PlaceholderPage } from "../../components/EmptyState";

export function DiscoverPage() {
  return (
    <PlaceholderPage
      heading="Discover"
      icon={Compass}
      title="No channels yet"
      message="Validated channels will appear here once channel sources are available."
    />
  );
}
