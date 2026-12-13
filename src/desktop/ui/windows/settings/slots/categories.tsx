import { lazy, type ComponentProps, type ComponentType } from "react";
import { requestMarketView } from "../pluginPageHandoff";
import { SlotView } from "../../../features/plugin-kernel/SlotView";
import { addSettingsCategory, type SettingsCategory, type SettingsLink, type SettingsPageProps } from "./categorySlot";
import { settingsSections } from "./sectionSlot";
import "./builtinModuleSwitches";
import "./featureSettings";
import "../island-layout/registerPlacementLinks";
import "../island-layout/registerStatusLightStyle";

export type { SettingsPageProps };

const AppearanceSettingsPage = lazy(() => import("../AppearanceSettingsPage").then((m) => ({ default: m.AppearanceSettingsPage })));
const BehaviorSettingsPage = lazy(() => import("../BehaviorSettingsPage").then((m) => ({ default: m.BehaviorSettingsPage })));
const ThemeSettingsPage = lazy(() => import("../ThemeSettingsPage").then((m) => ({ default: m.ThemeSettingsPage })));
const GeneralSettingsPage = lazy(() => import("../GeneralSettingsPage").then((m) => ({ default: m.GeneralSettingsPage })));
const SyncSettingsPage = lazy(() => import("../SyncSettingsPage").then((m) => ({ default: m.SyncSettingsPage })));
const OverviewSettingsPage = lazy(() => import("../OverviewSettingsPage").then((m) => ({ default: m.OverviewSettingsPage })));
const ChangedSettingsPage = lazy(() => import("../changed/ChangedSettingsPage").then((m) => ({ default: m.ChangedSettingsPage })));
const NoticeCenterPage = lazy(() => import("../notice-center/NoticeCenterPage").then((m) => ({ default: m.NoticeCenterPage })));
const ShortcutsSettingsPage = lazy(() => import("../ShortcutsSettingsPage").then((m) => ({ default: m.ShortcutsSettingsPage })));
const AboutSettingsPage = lazy(() => import("../AboutSettingsPage").then((m) => ({ default: m.AboutSettingsPage })));
const PluginsSettingsPage = lazy(() => import("../PluginsSettingsPage").then((m) => ({ default: m.PluginsSettingsPage })));
const PluginMarketPage = lazy(() => import("../PluginMarketPage").then((m) => ({ default: m.PluginMarketPage })));
const PluginDiagnosticsPage = lazy(() => import("../PluginDiagnosticsPage").then((m) => ({ default: m.PluginDiagnosticsPage })));
const PluginSettingsHubPage = lazy(() => import("../PluginSettingsHubPage").then((m) => ({ default: m.PluginSettingsHubPage })));
const IslandLayoutPage = lazy(() => import("../island-layout/IslandLayoutPage").then((m) => ({ default: m.IslandLayoutPage })));
const IslandPanelPage = lazy(() => import("../island-layout/IslandPanelPage").then((m) => ({ default: m.IslandPanelPage })));
const SideDocksSettingsPage = lazy(() => import("../SideDocksSettingsPage").then((m) => ({ default: m.SideDocksSettingsPage })));
const DisplaySettingsSection = lazy(() => import("../sections/DisplaySettingsSection").then((m) => ({ default: m.DisplaySettingsSection })));

type Page = ComponentType<SettingsPageProps>;

const general = (tab: ComponentProps<typeof GeneralSettingsPage>["tab"]): Page =>
  function GeneralPage({ locale, settings, layoutSwitch, onLocaleChange, onSettingsChange }) {
    return (
      <GeneralSettingsPage
        tab={tab}
        locale={locale}
        settings={settings}
        layoutSwitch={layoutSwitch}
        onLocaleChange={onLocaleChange}
        onSettingsChange={onSettingsChange}
      />
    );
  };

const appearance = (tab: ComponentProps<typeof AppearanceSettingsPage>["tab"]): Page =>
  function AppearancePage({ settings, onSettingsChange, onShowPage, onOpenRow }) {
    return (
      <AppearanceSettingsPage
        tab={tab}
        settings={settings}
        onSettingsChange={onSettingsChange}
        onOpenRow={onOpenRow}
        onOpenDesktopWidgetMarket={() => {
          requestMarketView({ surface: "desktop-widget" });
          onShowPage("pluginMarket");
        }}
      />
    );
  };

const theme = (tab: ComponentProps<typeof ThemeSettingsPage>["tab"]): Page =>
  function ThemePage({ settings, presets, onSettingsChange, onOpenRow }) {
    return <ThemeSettingsPage tab={tab} settings={settings} presets={presets} onSettingsChange={onSettingsChange} onOpenRow={onOpenRow} />;
  };

const behavior = (tab: ComponentProps<typeof BehaviorSettingsPage>["tab"]): Page =>
  function BehaviorPage({ settings, onSettingsChange, onShowPage }) {
    return <BehaviorSettingsPage tab={tab} settings={settings} onSettingsChange={onSettingsChange} onOpenPageKeys={() => onShowPage("shortcutsIsland")} />;
  };

const shortcuts = (tab: ComponentProps<typeof ShortcutsSettingsPage>["tab"]): Page =>
  function ShortcutsPage({ settings, onSettingsChange, onOpenPage }) {
    return <ShortcutsSettingsPage tab={tab} settings={settings} onSettingsChange={onSettingsChange} onOpenPage={onOpenPage} />;
  };

const about = (tab: ComponentProps<typeof AboutSettingsPage>["tab"]): Page =>
  function AboutPage({ onSettingsChange, onShowPage }) {
    return <AboutSettingsPage tab={tab} onSettingsChange={onSettingsChange} onOpenPage={onShowPage} />;
  };

const localApiSections = settingsSections<{ onOpenPage: (page: SettingsLink) => void }, "generalApi">();

const PAGES: Partial<Record<SettingsCategory, Page>> = {
  overview: ({ settings, locale, features, unsupported, onLocaleChange, onSettingsChange, onOpenPage, onOpenRow }) => (
    <OverviewSettingsPage
      settings={settings}
      locale={locale}
      features={features}
      unsupported={unsupported}
      onLocaleChange={onLocaleChange}
      onSettingsChange={onSettingsChange}
      onOpenPage={onOpenPage}
      onOpenRow={onOpenRow}
    />
  ),
  changed: ({ settings, onSettingsChange, onOpenRow }) => <ChangedSettingsPage settings={settings} onSettingsChange={onSettingsChange} onOpenRow={onOpenRow} />,
  noticeCenter: ({ settings, onSettingsChange, onShowPage }) => <NoticeCenterPage settings={settings} onSettingsChange={onSettingsChange} onShowPage={onShowPage} />,
  general: general("general"),
  generalNetwork: general("generalNetwork"),
  generalData: general("generalData"),
  generalSync: () => <SyncSettingsPage />,
  generalApi: ({ onOpenPage }) => <SlotView slot={localApiSections} group="generalApi" props={{ onOpenPage }} />,
  behavior: behavior("behavior"),
  behaviorMotion: behavior("behaviorMotion"),
  behaviorTuck: behavior("behaviorTuck"),
  behaviorPower: behavior("behaviorPower"),
  behaviorAlerts: behavior("behaviorAlerts"),
  appearance: appearance("appearance"),
  islandLayout: ({ settings, onSettingsChange, onShowPage }) => <IslandLayoutPage settings={settings} onSettingsChange={onSettingsChange} onOpenSizes={() => onShowPage("appearance")} />,
  islandPanel: ({ settings }) => <IslandPanelPage settings={settings} />,
  islandDisplay: ({ settings, onSettingsChange }) => <DisplaySettingsSection settings={settings} onSettingsChange={onSettingsChange} />,
  sideDocks: ({ settings }) => <SideDocksSettingsPage settings={settings} />,
  theme: theme("theme"),
  themeStyle: theme("themeStyle"),
  shortcuts: shortcuts("shortcuts"),
  shortcutsIsland: shortcuts("shortcutsIsland"),
  shortcutsReference: shortcuts("shortcutsReference"),
  pluginsV3: ({ onShowPage }) => <PluginsSettingsPage onOpenPage={onShowPage} />,
  pluginDiagnostics: ({ onShowPage }) => <PluginDiagnosticsPage onOpenPage={onShowPage} />,
  pluginSettings: ({ onShowPage }) => <PluginSettingsHubPage onOpenPage={onShowPage} />,
  pluginMarket: ({ onShowPage }) => <PluginMarketPage onOpenPage={onShowPage} />,
  about: about("about"),
  aboutChangelog: about("aboutChangelog"),
  aboutPlugins: about("aboutPlugins"),
  aboutHelp: about("aboutHelp"),
};

for (const [id, page] of Object.entries(PAGES)) addSettingsCategory(id as SettingsCategory, page);
