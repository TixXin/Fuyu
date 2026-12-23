import { useCallback } from "react";
import { widgetIdOf } from "../../features/desktop-widgets/layout";
import { starterDesktopWidgetsFromManifest } from "../../features/desktop-widgets/manifestCatalog";
import type { DesktopWidgetItem } from "../../features/desktop-widgets/types";
import { usePluginNames } from "../../features/plugin-kernel/pluginNames";
import { localizedTitle, packageLabel } from "../../features/plugin-kernel/slotTitle";
import { useLocale, useTranslation } from "../../i18n";
import { builtinWidgetLabel } from "../island/slots/widgetBuiltins";

const STARTERS = new Map(starterDesktopWidgetsFromManifest().map((entry) => [entry.id, entry]));

export function useMissingWidgetName(): (item: DesktopWidgetItem) => string {
  const { locale } = useLocale();
  const t = useTranslation();
  const pluginNames = usePluginNames();
  return useCallback(
    (item) => {
      const id = widgetIdOf(item);
      const plugin = item.pluginId?.startsWith("@") ? item.pluginId : null;
      const starter = STARTERS.get(id);
      const starterLabel = starter && (!plugin || starter.owner === plugin) ? t.desktopWidgets.starters[starter.textKey].label : null;
      if (plugin) return localizedTitle(pluginNames.get(plugin), locale) ?? starterLabel ?? packageLabel(plugin);
      return builtinWidgetLabel(id, t) ?? starterLabel ?? packageLabel(id);
    },
    [locale, pluginNames, t],
  );
}
