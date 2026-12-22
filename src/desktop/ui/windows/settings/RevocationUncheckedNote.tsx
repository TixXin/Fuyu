import { Info } from "lucide-react";
import { useTranslation } from "../../i18n";
import { usePluginMarketCatalog } from "./usePluginMarketCatalog";

export function RevocationUncheckedNote({ sourceId }: { sourceId?: string }) {
  const text = useTranslation().settings.pluginHost.marketPage.confirm;
  const { snapshot } = usePluginMarketCatalog(true);
  const warning = sourceId ? snapshot?.sources?.find((source) => source.id === sourceId)?.revocationWarning : snapshot?.revocationWarning;
  if (!warning) return null;
  return (
    <p className="plugin-callout" data-callout="revocations-unchecked">
      <Info size={15} strokeWidth={2.2} aria-hidden="true" />
      <span>{text.revocationsUnchecked}</span>
    </p>
  );
}
