import { Suspense, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { DEFAULT_SETTINGS_CATEGORY, featureOf, isCategoryAvailable, pluginOf, settingsCategoryFor, type SettingsCategory } from "./categories";
import { ChangedSettingsButton } from "./changed/ChangedSettingsButton";
import { ChangedSettingsContext } from "./changed/changedContext";
import { useChangedSettings, useRecentSettings } from "./changed/useChangedSettings";
import { DevBar } from "./DevBar";
import { FeatureOffPage } from "./FeatureOffPage";
import { isMacOS, useUnsupportedFeatures } from "../../lib/platform";
import { useSettingsWindowKeys } from "./useSettingsWindowKeys";
import { useFileDropGuard } from "./useFileDropGuard";
import { useFeatureSwitches } from "./useFeatureSwitches";
import { ISLAND_HOME } from "./island-first/groups";
import { LayoutSwitch } from "./island-first/LayoutSwitch";
import { loadSettingsLayout } from "./island-first/storage";
import "./slots/categories";
import { ensureSettingsBuiltins } from "./slots/featureSettings";
import "./slots/layouts";
import "./slots/runners";
import { BuiltinSettingsLayoutContext } from "./slots/builtinLayoutContext";
import { SETTINGS_FOCUS_STORAGE_KEY, aboutTabPage, rememberAboutPage, takeFocusRequest } from "./storage";
import { listenSettingsWindowReopened } from "./api";
import { DEFAULT_SETTINGS, withLayoutFrom, withThemeFrom } from "../../lib/settings/settings";
import { useIslandSettings } from "../../lib/settings/useIslandSettings";
import type { IslandSettings } from "../../lib/settings/types";
import { useWindowAccent } from "../../lib/theme/useWindowAccent";
import { useWindowSkin } from "../../lib/theme/useWindowSkin";
import { ResetAppearanceButton } from "./sections/ResetAppearanceButton";
import { useSettingPresets } from "../../lib/settings/useSettingPresets";
import { isBuiltinEnabled, switchBuiltinPlugin } from "../../features/plugin-kernel/builtinSwitches";
import { useBuiltinPlugins } from "../../features/plugin-kernel/useBuiltinPlugins";
import { useSettingsWithBuiltinSwitches } from "../../features/plugin-kernel/useLegacySwitches";
import { useLocale, useTranslation } from "../../i18n";
import { activeTone } from "../../lib/theme/themeMode";
import { useReducedMotion } from "../../lib/theme/useReducedMotion";
import { useSystemDark } from "../../lib/theme/useResolvedTheme";
import { IconButtonTooltip } from "../../components/IconButtonTooltip";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import { useSlotEntries } from "../../features/plugin-kernel/useSlotEntries";
import { categorySlot } from "./slots/categorySlot";
import { settingsRunners } from "../../features/plugin-kernel/settingsSlots";
import { focusSection } from "../../lib/settings/sectionFocus";
import { PluginMarketHeaderActions } from "./PluginMarketHeaderActions";
import { PluginPageActions } from "./PluginPageActions";
import { ProfileApplyHost } from "./profile/ProfileApplyHost";
import { RecentCrashBanner } from "./RecentCrashBanner";
import { requestMarketView, requestPluginDetail } from "./pluginPageHandoff";
import { onOpenIslandLayout } from "./island-layout/islandLayoutFocus";
import { JellyfishStyleContext } from "../../components/jellyfish/jellyfishStyleContext";
import { ChangedRowsContext } from "../../components/settings/changedRowsContext";
import { SettingsWhatsNewContext } from "../../components/settings/whatsNewContext";
import { useSettingsWhatsNew } from "./useSettingsWhatsNew";
import { useSettingsPowerMode } from "../../lib/refresh-scheduler/usePowerMode";
import { SettingsLayoutBoundary } from "./SettingsLayoutBoundary";
import { SettingsLayoutGuardBanner } from "./SettingsLayoutGuardBanner";
import { useActiveSettingsLayout } from "./useActiveSettingsLayout";
import { useFoundRow, type FoundRow } from "./useFoundRow";
import { useSettingsLayoutProps } from "./useSettingsLayoutProps";
import { WindowControls } from "./WindowControls";
import "./SettingsWindow.css";
import "./SettingsOnyx.css";

const SETTINGS_DARK_FILL = "#131417";
const SETTINGS_LIGHT_FILL = "#eceef2";

export function SettingsWindow() {
  const t = useTranslation();
  const { locale, setLocale } = useLocale();
  const [storedSettings, storeSettings, reloadSettings] = useIslandSettings({ coalesceInputFrames: true });
  const [recentSettings, setSettings] = useRecentSettings(storeSettings);
  const settings = useSettingsWithBuiltinSwitches(storedSettings);
  useWindowAccent(settings);
  useWindowSkin(settings);
  useSettingsPowerMode(settings.powerMode);
  const systemDark = useSystemDark();
  const presets = useSettingPresets(settings, setSettings);
  const reducedMotion = useReducedMotion();
  const stageRef = useRef<HTMLElement>(null);
  const hasExplicitFocusRef = useRef(false);
  const [chosenCategory, setCategory] = useState<SettingsCategory>(() => (loadSettingsLayout() === "island" ? ISLAND_HOME : DEFAULT_SETTINGS_CATEGORY));
  const [found, setFound] = useState<FoundRow | null>(null);
  const unsupported = useUnsupportedFeatures();
  useSlotEntries(categorySlot);
  useFileDropGuard();
  const available = useCallback((page: SettingsCategory) => isCategoryAvailable(page, unsupported, isMacOS), [unsupported]);
  const category = available(chosenCategory) ? chosenCategory : DEFAULT_SETTINGS_CATEGORY;
  const features = useFeatureSwitches(settings, setSettings);
  const builtinPlugins = useBuiltinPlugins();
  const categoryPlugin = pluginOf(category);
  const offPlugin = categoryPlugin && !isBuiltinEnabled(builtinPlugins, categoryPlugin) ? categoryPlugin : undefined;
  const offFeature = features.hiddenPages.has(category) ? featureOf(category) : undefined;
  const page = offFeature || offPlugin ? null : category;
  const whatsNew = useSettingsWhatsNew(page, features.hiddenPages, unsupported, isMacOS);
  const resetWhatsNewSession = whatsNew.resetSession;
  const changed = useChangedSettings({ settings, recent: recentSettings, page, hidden: features.hiddenPages, available });
  useEffect(() => { void ensureSettingsBuiltins(); }, []);
  useEffect(() => {
    rememberAboutPage(category);
  }, [category]);
  useEffect(() => onOpenIslandLayout(() => setCategory("islandLayout")), []);

  const applyInitialCategory = useCallback((initial: string) => {
    if (hasExplicitFocusRef.current) return;
    const target = settingsCategoryFor(initial);
    if (target) setCategory(target);
  }, []);

  const activeLayout = useActiveSettingsLayout({
    reducedMotion,
    stageRef,
    onInitialCategory: applyInitialCategory,
  });

  useFoundRow(activeLayout.isExternalActive ? found : null, category, stageRef);

  const focusRequestedSection = useCallback(() => {
    const request = takeFocusRequest();
    const section = request?.section ?? null;
    if (request?.plugin) requestPluginDetail(request.plugin, "settings");
    if (request?.section === "pluginMarket" && (request.bundle || request.marketBundles || request.marketQuery || request.marketDetail || request.marketCategory)) {
      requestMarketView({
        ...(request.bundle ? { bundle: request.bundle } : {}),
        ...(request.marketBundles ? { bundles: request.marketBundles } : {}),
        ...(request.marketQuery ? { query: request.marketQuery } : {}),
        ...(request.marketDetail ? { detail: request.marketDetail } : {}),
        ...(request.marketCategory ? { category: request.marketCategory } : {}),
      });
    }
    if (section === "savePath") {
      hasExplicitFocusRef.current = true;
      setCategory("todosArchive");
      focusSection(section);
    }
    if (section === "updates") {
      hasExplicitFocusRef.current = true;
      setCategory(aboutTabPage(request?.tab ?? "overview"));
      return;
    }
    const target = section && settingsCategoryFor(section);
    if (!target) return;
    hasExplicitFocusRef.current = true;
    setCategory(target);
    if (target !== section) focusSection(section);
  }, []);

  useEffect(() => {
    void getCurrentWindow()
      .setTitle(`${t.settings.project.appName} ${t.settings.title}`)
      .catch((error) => {
        console.error("Failed to set settings window title", error);
      });
  }, [t]);

  useEffect(() => {
    focusRequestedSection();

    const syncFocusFromIsland = (event: StorageEvent) => {
      if (event.key === SETTINGS_FOCUS_STORAGE_KEY && event.newValue !== null) {
        focusRequestedSection();
      }
    };

    window.addEventListener("storage", syncFocusFromIsland);
    return () => window.removeEventListener("storage", syncFocusFromIsland);
  }, [focusRequestedSection]);

  useEffect(() => {
    let stop: (() => void) | undefined;
    let cancelled = false;
    const reopened = () => {
      resetWhatsNewSession();
      reloadSettings();
      focusRequestedSection();
    };
    void listenSettingsWindowReopened(reopened)
      .then((unlisten) => (cancelled ? unlisten() : (stop = unlisten)))
      .catch((error) => console.error("Failed to listen for the settings window reopening", error));
    return () => {
      cancelled = true;
      stop?.();
    };
  }, [focusRequestedSection, reloadSettings, resetWhatsNewSession]);

  const resetAppearance = useCallback(() => {
    setSettings((current) => withThemeFrom(current, DEFAULT_SETTINGS));
  }, [setSettings]);

  const openShortcuts = useCallback(() => setCategory("shortcuts"), []);
  const changeCategory = useCallback((next: string) => {
    const target = settingsCategoryFor(next);
    if (!target) return;
    hasExplicitFocusRef.current = true;
    setCategory(target);
    if (target !== next) focusSection(next);
  }, []);
  const focusRow = useCallback((next: string, title: string) => {
    const target = settingsCategoryFor(next);
    if (!target) return;
    hasExplicitFocusRef.current = true;
    setCategory(target);
    setFound({ page: target, title, at: Date.now() });
  }, []);
  useSettingsWindowKeys();

  const switchMotion = useMemo(
    () => ({
      effect: settings.pageSwitchSettings,
      indicator: settings.pageSwitchIndicator,
      speed: settings.pageSwitchSpeed,
      directional: settings.pageSwitchDirectional,
    }),
    [settings.pageSwitchDirectional, settings.pageSwitchIndicator, settings.pageSwitchSettings, settings.pageSwitchSpeed],
  );
  const light = activeTone(settings.themeMode, systemDark) === "light";
  useEffect(() => {
    const window = getCurrentWindow();
    const failed = (error: unknown) => console.error("Failed to set the settings window's tone", error);
    if (isMacOS) {
      void window.setTheme(light ? "light" : "dark").catch(failed);
      return;
    }
    void window.setBackgroundColor(light ? SETTINGS_LIGHT_FILL : SETTINGS_DARK_FILL).catch(failed);
  }, [light]);

  const titleAction =
    category === "theme" || category === "themeStyle"
      ? <ResetAppearanceButton onReset={resetAppearance} />
      : category === "appearance"
      ? <ResetAppearanceButton layout onReset={() => setSettings((current) => withLayoutFrom(current, DEFAULT_SETTINGS))} />
      : category === "overview"
      ? <ChangedSettingsButton count={changed.value.fields.length} onOpen={() => setCategory("changed")} />
      : category === "pluginsV3"
      ? <PluginPageActions onOpenPage={setCategory} />
      : category === "pluginMarket"
      ? <PluginMarketHeaderActions />
      : null;

  const layoutSwitch = (
    <LayoutSwitch layout={activeLayout.activeId} safeMode={activeLayout.safeMode} onChange={activeLayout.switchLayout} />
  );

  const content = (
    <ChangedSettingsContext.Provider value={changed.value}>
      <ChangedRowsContext.Provider value={changed.rows}>
        <SettingsLayoutGuardBanner
          crash={activeLayout.crashNotice}
          escaped={activeLayout.escapedNotice}
          onDisablePlugin={activeLayout.disableCrashedPlugin}
          onOpenMonitor={() => changeCategory("pluginDiagnostics")}
          onDismiss={activeLayout.dismissGuardNotice}
        />
        <RecentCrashBanner />
        {offFeature ? (
          <FeatureOffPage
            feature={offFeature}
            onEnable={() => features.switches[offFeature].set(true)}
            onOpenOverview={() => changeCategory("overview")}
          />
        ) : offPlugin && category === "generalSync" ? (
          <FeatureOffPage
            feature="generalSync"
            onEnable={() => void switchBuiltinPlugin(offPlugin, true).catch((error: unknown) => console.error(`Could not switch the ${offPlugin} plugin`, error))}
            onOpenOverview={() => changeCategory("overview")}
          />
        ) : null}
        <Suspense fallback={null}>
          <SlotView
            slot={categorySlot}
            props={{
              settings,
              locale,
              unsupported,
              features: features.switches,
              presets,
              layoutSwitch: activeLayout.activeId === "classic" ? layoutSwitch : null,
              onLocaleChange: setLocale,
              onSettingsChange: setSettings,
              onOpenPage: changeCategory,
              onShowPage: setCategory,
              onOpenRow: focusRow,
              onOpenShortcuts: openShortcuts,
            }}
            select={(items) => items.filter((item) => item.id === page)}
          />
        </Suspense>
      </ChangedRowsContext.Provider>
    </ChangedSettingsContext.Provider>
  );

  const windowControls = isMacOS ? null : <WindowControls style="windows" />;
  const devBar = <DevBar onReplayWhatsNew={whatsNew.view.onReplay} />;
  const changeSettings = useCallback((patch: Partial<IslandSettings>) => setSettings((current) => ({ ...current, ...patch })), [setSettings]);

  const builtinContext = useMemo(
    () => ({
      settings,
      hidden: features.hiddenPages,
      whatsNew: whatsNew.view,
      motion: switchMotion,
      found,
      switches: features.switches,
      available,
      onSettingsChange: changeSettings,
    }),
    [available, changeSettings, features.hiddenPages, features.switches, found, settings, switchMotion, whatsNew.view],
  );

  const layoutProps = useSettingsLayoutProps({
    activeCategory: category,
    hidden: features.hiddenPages,
    available,
    whatsNew: whatsNew.view,
    switches: features.switches,
    light,
    reducedMotion,
    entering: activeLayout.entering,
    titleAction,
    layoutSwitch,
    windowControls,
    devBar,
    children: content,
    onSelectCategory: changeCategory,
    onFocusRow: focusRow,
  });

  const ActiveLayoutComponent = activeLayout.activeEntry?.component;

  return (
    <JellyfishStyleContext.Provider value={settings.jellyfishStyle}>
      <SettingsWhatsNewContext.Provider value={whatsNew.context}>
        <BuiltinSettingsLayoutContext.Provider value={builtinContext}>
          <main
            ref={stageRef}
            className={`settings-stage stage--font-${settings.fontFamily}${isMacOS ? " settings-stage--mac" : ""}${light ? " island-light settings-stage--light" : ""}`}
          >
            <IconButtonTooltip scope="body" />
            <ProfileApplyHost onOpenMarket={() => changeCategory("pluginMarket")} />
            <SlotView slot={settingsRunners} props={{ settings }} />
            {!activeLayout.waiting && activeLayout.activeEntry && ActiveLayoutComponent && (
              <SettingsLayoutBoundary
                key={`${activeLayout.activeId}:${activeLayout.activeEntry.owner}:${activeLayout.activeEntry.seq}`}
                layoutId={activeLayout.activeId}
                itemId={activeLayout.activeEntry.id}
                owner={activeLayout.activeEntry.owner}
                external={activeLayout.activeEntry.external}
                onCrash={activeLayout.onLayoutCrash}
              >
                {activeLayout.isExternalActive ? (
                  <div className="plugin-slot settings-layout-host" data-plugin={activeLayout.activeEntry.owner}>
                    <ActiveLayoutComponent {...layoutProps} />
                  </div>
                ) : (
                  <ActiveLayoutComponent {...layoutProps} />
                )}
              </SettingsLayoutBoundary>
            )}
            {activeLayout.missingSwitch && (
              <div className="settings-layout-escape-switch">
                {layoutSwitch}
              </div>
            )}
          </main>
        </BuiltinSettingsLayoutContext.Provider>
      </SettingsWhatsNewContext.Provider>
    </JellyfishStyleContext.Provider>
  );
}
