import { Languages } from "lucide-react";
import { PlaceholderPage } from "../../components/EmptyState";

export function LanguagesPage() {
  return (
    <PlaceholderPage
      heading="Languages"
      icon={Languages}
      title="No languages yet"
      message="Channels grouped by language will appear here once channel sources are available."
    />
  );
}
