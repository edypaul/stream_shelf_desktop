import { Globe } from "lucide-react";
import { PlaceholderPage } from "../../components/EmptyState";

export function CountriesPage() {
  return (
    <PlaceholderPage
      heading="Countries"
      icon={Globe}
      title="No countries yet"
      message="Channels grouped by country will appear here once channel sources are available."
    />
  );
}
