import { Suspense, useMemo } from "react";
import { ChangedRowsContext } from "../../components/settings/changedRowsContext";
import { SettingsWhatsNewContext, type SettingsWhatsNewContextValue } from "../../components/settings/whatsNewContext";
import { switchBuiltinPlugin } from "../../features/plugin-kernel/builtinSwitches";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import { useTranslation } from "../../i18n";
import { featureOf, pluginOf, type SettingsCategory } from "./categories";
import { ChangedSettingsContext, type ChangedSettingsValue } from "./changed/changedContext";
import { FeatureOffPage } from "./FeatureOffPage";
import { categorySlot, type SettingsPageProps } from "./slots/categorySlot";

const NOTHING_NEW: SettingsWhatsNewContextValue = { isNew: () => false };

export function SettingsPageBody({ page, current, pageProps, hiddenPages, pluginEnabled, changed, currentRows, onOpenOverview }: {
  page: SettingsCategory;
  current: boolean;
  pageProps: SettingsPageProps;
  hiddenPages: ReadonlySet<SettingsCategory>;
  pluginEnabled: (plugin: string) => boolean;
  changed: ChangedSettingsValue;
  currentRows: ReadonlySet<string>;
  onOpenOverview: () => void;
}) {
  const s = useTranslation().settings;
  const plugin = pluginOf(page);
  const offPlugin = plugin && !pluginEnabled(plugin) ? plugin : undefined;
  const offFeature = hiddenPages.has(page) ? featureOf(page) : undefined;
  const shown = offFeature || offPlugin ? null : page;
  const rows = useMemo(
    () => (current ? currentRows : new Set(changed.fields.filter((item) => item.page === page).map((item) => item.title(s)))),
    [changed.fields, current, currentRows, page, s],
  );
  const body = (
    <>
      {offFeature ? (
        <FeatureOffPage feature={offFeature} onEnable={() => pageProps.features[offFeature].set(true)} onOpenOverview={onOpenOverview} />
      ) : offPlugin && page === "generalSync" ? (
        <FeatureOffPage
          feature="generalSync"
          onEnable={() => void switchBuiltinPlugin(offPlugin, true).catch((error: unknown) => console.error(`Could not switch the ${offPlugin} plugin`, error))}
          onOpenOverview={onOpenOverview}
        />
      ) : null}
      <Suspense fallback={null}>
        <SlotView slot={categorySlot} props={pageProps} select={(items) => items.filter((item) => item.id === shown)} />
      </Suspense>
    </>
  );
  return (
    <ChangedSettingsContext.Provider value={changed}>
      <ChangedRowsContext.Provider value={rows}>
        {current ? body : <SettingsWhatsNewContext.Provider value={NOTHING_NEW}>{body}</SettingsWhatsNewContext.Provider>}
      </ChangedRowsContext.Provider>
    </ChangedSettingsContext.Provider>
  );
}
