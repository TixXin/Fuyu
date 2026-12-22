import { Info } from "lucide-react";
import { useTranslation } from "../../i18n";
import { revocationsUnchecked } from "./pluginMarketModel";
import { usePluginMarketCatalog } from "./usePluginMarketCatalog";

export function RevocationUncheckedNote({ names }: { names: readonly string[] }) {
  const text = useTranslation().settings.pluginHost.marketPage.confirm;
  const { snapshot } = usePluginMarketCatalog(true);
  const unchecked = revocationsUnchecked(snapshot, names);
  if (!unchecked) return null;
  return (
    <p className="plugin-callout" data-callout="revocations-unchecked">
      <Info size={15} strokeWidth={2.2} aria-hidden="true" />
      <span>{unchecked === "many" ? text.revocationsUncheckedMany : text.revocationsUnchecked}</span>
    </p>
  );
}
