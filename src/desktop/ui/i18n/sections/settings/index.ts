import type { SettingsFileShelfText } from "./fileShelf";
import type { SettingsScreenshotText } from "./screenshot";
import type { SettingsModulesText } from "./modules";
import type { SettingsOverviewText } from "./overview";
import type { SettingsChangedText } from "./changed";
import type { SettingsMessageSourcesText } from "./messageSources";
import type { SettingsIntegrationHealthText } from "./integrationHealth";
import type { SettingsCollapsedItemsText } from "./collapsedItems";
import type { SettingsCollapsedGesturesText } from "./collapsedGestures";
import type { SettingsIslandPagesText } from "./islandPages";
import type { SettingsThemeMarketText } from "./themeMarket";
import type { SettingsResetAppearanceText } from "./resetAppearance";
import type { SettingsWindowControlsText } from "./windowControls";
import type { SettingsDevBuildText } from "./devBuild";
import type { SettingsDesktopFormsText } from "./desktopForms";
import type { SettingsLocalApiText } from "./localApi";
import type { SettingsActionsText } from "./actions";
import type { SettingsPluginHostText } from "./pluginHost";
import type { SettingsPluginSurfaceText } from "./pluginSurface";
import type { SettingsCategoriesText } from "./categories";
import type { SettingsBehaviorText } from "./behavior";
import type { SettingsTranslationText } from "./translation";
import type { SettingsPositionText } from "./position";
import type { SettingsExpandText } from "./expand";
import type { SettingsGameModeText } from "./gameMode";
import type { SettingsPowerModeText } from "./powerMode";
import type { SettingsDeviceUseText } from "./deviceUse";
import type { SettingsLevelPopupText } from "./levelPopup";
import type { SettingsDeviceAlertsText } from "./deviceAlerts";
import type { SettingsCapsLockText } from "./capsLock";
import type { SettingsLyricsText } from "./lyrics";
import type { SettingsMusicBarText } from "./musicBar";
import type { SettingsCalendarText } from "./calendar";
import type { SettingsBackupText } from "./backup";
import type { SettingsDataHomeText } from "./dataHome";
import type { SettingsGeneralLogsText } from "./general";
import type { SettingsNetworkProxyText } from "./networkProxy";
import type { SettingsGithubMirrorsText } from "./githubMirrors";
import type { SettingsPermissionsText } from "./permissions";
import type { SettingsShortcutsText } from "./shortcuts";
import type { SettingsPageShortcutsText } from "./pageShortcuts";
import type { SettingsProjectText } from "./project";
import type { SettingsContributorsText } from "./contributors";
import type { SettingsAboutPluginsText } from "./aboutPlugins";
import type { SettingsLanguageText } from "./language";
import type { SettingsAppearanceText } from "./appearance";
import type { SettingsLayoutText } from "./layout";
import type { SettingsNotchText } from "./notch";
import type { SettingsTodoText } from "./todo";
import type { SettingsAgentText } from "./agent";
import type { SettingsAgentNoticeText } from "./agentNotice";
import type { SettingsClipboardText } from "./clipboard";
import type { SettingsColorsText } from "./colors";
import type { SettingsPresetsText } from "./presets";
import type { SettingsSaveText } from "./save";
import type { SettingsPluginsText } from "./plugins";
import type { SettingsSoundsText } from "./sounds";
import type { SettingsVersionHistoryText } from "./versionHistory";
import type { SettingsIslandFirstText } from "./islandFirst";
import type { SettingsLayoutNavText } from "./layoutNav";
import type { SettingsNoticeCenterText } from "./noticeCenter";
import * as fileShelf from "./fileShelf.ts";
import * as screenshot from "./screenshot.ts";
import * as plugins from "./plugins.ts";
import * as modules from "./modules.ts";
import * as overview from "./overview.ts";
import * as changed from "./changed.ts";
import * as messageSources from "./messageSources.ts";
import * as integrationHealth from "./integrationHealth.ts";
import * as collapsedItems from "./collapsedItems.ts";
import * as collapsedGestures from "./collapsedGestures.ts";
import * as islandPages from "./islandPages.ts";
import * as themeMarket from "./themeMarket.ts";
import * as resetAppearance from "./resetAppearance.ts";
import * as windowControls from "./windowControls.ts";
import * as devBuild from "./devBuild.ts";
import * as desktopForms from "./desktopForms.ts";
import * as localApi from "./localApi.ts";
import * as actions from "./actions.ts";
import * as pluginHost from "./pluginHost.ts";
import * as pluginSurface from "./pluginSurface.ts";
import * as categories from "./categories.ts";
import * as behavior from "./behavior.ts";
import * as translation from "./translation.ts";
import * as position from "./position.ts";
import * as expand from "./expand.ts";
import * as gameMode from "./gameMode.ts";
import * as powerMode from "./powerMode.ts";
import * as deviceUse from "./deviceUse.ts";
import * as levelPopup from "./levelPopup.ts";
import * as deviceAlerts from "./deviceAlerts.ts";
import * as capsLock from "./capsLock.ts";
import * as lyrics from "./lyrics.ts";
import * as musicBar from "./musicBar.ts";
import * as calendar from "./calendar.ts";
import * as backup from "./backup.ts";
import * as dataHome from "./dataHome.ts";
import * as generalLogs from "./general.ts";
import * as networkProxy from "./networkProxy.ts";
import * as githubMirrors from "./githubMirrors.ts";
import * as permissions from "./permissions.ts";
import * as shortcuts from "./shortcuts.ts";
import * as pageShortcuts from "./pageShortcuts.ts";
import * as project from "./project.ts";
import * as contributors from "./contributors.ts";
import * as aboutPlugins from "./aboutPlugins.ts";
import * as language from "./language.ts";
import * as appearance from "./appearance.ts";
import * as layout from "./layout.ts";
import * as notch from "./notch.ts";
import * as todo from "./todo.ts";
import * as agent from "./agent.ts";
import * as agentNotice from "./agentNotice.ts";
import * as clipboard from "./clipboard.ts";
import * as colors from "./colors.ts";
import * as presets from "./presets.ts";
import * as save from "./save.ts";
import * as sounds from "./sounds.ts";
import * as versionHistory from "./versionHistory.ts";
import * as islandFirst from "./islandFirst.ts";
import * as layoutNav from "./layoutNav.ts";
import * as noticeCenter from "./noticeCenter.ts";

export type SettingsText = {
  fileShelf: SettingsFileShelfText;
  screenshot: SettingsScreenshotText;
  messageSources: SettingsMessageSourcesText;
  integrationHealth: SettingsIntegrationHealthText;
  collapsedItems: SettingsCollapsedItemsText;
  collapsedGestures: SettingsCollapsedGesturesText;
  islandPages: SettingsIslandPagesText;
  themeMarket: SettingsThemeMarketText;

  modules: SettingsModulesText;
  overview: SettingsOverviewText;
  changed: SettingsChangedText;
  title: string;
  resetAppearance: SettingsResetAppearanceText;
  windowControls: SettingsWindowControlsText;
  devBuild: SettingsDevBuildText;
  desktopForms: SettingsDesktopFormsText;
  pluginHost: SettingsPluginHostText;
  pluginSurface: SettingsPluginSurfaceText;

  categories: SettingsCategoriesText;

  behavior: SettingsBehaviorText;

  translation: SettingsTranslationText;

  position: SettingsPositionText;

  expand: SettingsExpandText;

  gameMode: SettingsGameModeText;
  powerMode: SettingsPowerModeText;
  localApi: SettingsLocalApiText;
  actions: SettingsActionsText;
  deviceUse: SettingsDeviceUseText;
  levelPopup: SettingsLevelPopupText;
  deviceAlerts: SettingsDeviceAlertsText;
  capsLock: SettingsCapsLockText;
  lyrics: SettingsLyricsText;
  musicBar: SettingsMusicBarText;
  calendar: SettingsCalendarText;
  backup: SettingsBackupText;
  dataHome: SettingsDataHomeText;
  generalLogs: SettingsGeneralLogsText;
  networkProxy: SettingsNetworkProxyText;
  githubMirrors: SettingsGithubMirrorsText;
  permissions: SettingsPermissionsText;

  shortcuts: SettingsShortcutsText;

  pageShortcuts: SettingsPageShortcutsText;

  project: SettingsProjectText;
  contributors: SettingsContributorsText;

  aboutPlugins: SettingsAboutPluginsText;

  language: SettingsLanguageText;

  appearance: SettingsAppearanceText;

  layout: SettingsLayoutText;
  notch: SettingsNotchText;

  todo: SettingsTodoText;

  agent: SettingsAgentText;
  agentNotice: SettingsAgentNoticeText;

  clipboard: SettingsClipboardText;

  colors: SettingsColorsText;

  presets: SettingsPresetsText;

  save: SettingsSaveText;
  plugins: SettingsPluginsText;
  sounds: SettingsSoundsText;
  versionHistory: SettingsVersionHistoryText;
  islandFirst: SettingsIslandFirstText;
  layoutNav: SettingsLayoutNavText;
  noticeCenter: SettingsNoticeCenterText;
};

export const zhCN: SettingsText = {
  fileShelf: fileShelf.zhCN,
  screenshot: screenshot.zhCN,
  messageSources: messageSources.zhCN,
  integrationHealth: integrationHealth.zhCN,
  collapsedItems: collapsedItems.zhCN,
  collapsedGestures: collapsedGestures.zhCN,
  islandPages: islandPages.zhCN,
  themeMarket: themeMarket.zhCN,

  modules: modules.zhCN,
  overview: overview.zhCN,
  changed: changed.zhCN,
  title: "设置",
  resetAppearance: resetAppearance.zhCN,
  windowControls: windowControls.zhCN,
  devBuild: devBuild.zhCN,
  desktopForms: desktopForms.zhCN,
  pluginHost: pluginHost.zhCN,
  pluginSurface: pluginSurface.zhCN,

  categories: categories.zhCN,

  behavior: behavior.zhCN,

  translation: translation.zhCN,

  position: position.zhCN,

  expand: expand.zhCN,

  gameMode: gameMode.zhCN,
  powerMode: powerMode.zhCN,
  localApi: localApi.zhCN,
  actions: actions.zhCN,
  deviceUse: deviceUse.zhCN,
  levelPopup: levelPopup.zhCN,
  deviceAlerts: deviceAlerts.zhCN,
  capsLock: capsLock.zhCN,
  lyrics: lyrics.zhCN,
  musicBar: musicBar.zhCN,
  calendar: calendar.zhCN,
  backup: backup.zhCN,
  dataHome: dataHome.zhCN,
  generalLogs: generalLogs.zhCN,
  networkProxy: networkProxy.zhCN,
  githubMirrors: githubMirrors.zhCN,
  permissions: permissions.zhCN,

  shortcuts: shortcuts.zhCN,

  pageShortcuts: pageShortcuts.zhCN,

  project: project.zhCN,
  contributors: contributors.zhCN,

  aboutPlugins: aboutPlugins.zhCN,

  language: language.zhCN,

  appearance: appearance.zhCN,

  layout: layout.zhCN,
  notch: notch.zhCN,

  todo: todo.zhCN,

  agent: agent.zhCN,
  agentNotice: agentNotice.zhCN,

  clipboard: clipboard.zhCN,

  colors: colors.zhCN,

  presets: presets.zhCN,

  save: save.zhCN,
  plugins: plugins.zhCN,
  sounds: sounds.zhCN,
  versionHistory: versionHistory.zhCN,
  islandFirst: islandFirst.zhCN,
  layoutNav: layoutNav.zhCN,
  noticeCenter: noticeCenter.zhCN,
};

export const en: SettingsText = {
  fileShelf: fileShelf.en,
  screenshot: screenshot.en,
  messageSources: messageSources.en,
  integrationHealth: integrationHealth.en,
  collapsedItems: collapsedItems.en,
  collapsedGestures: collapsedGestures.en,
  islandPages: islandPages.en,
  themeMarket: themeMarket.en,

  modules: modules.en,
  overview: overview.en,
  changed: changed.en,
  title: "Settings",
  resetAppearance: resetAppearance.en,
  windowControls: windowControls.en,
  devBuild: devBuild.en,
  desktopForms: desktopForms.en,
  pluginHost: pluginHost.en,
  pluginSurface: pluginSurface.en,

  categories: categories.en,

  behavior: behavior.en,

  translation: translation.en,

  position: position.en,

  expand: expand.en,

  gameMode: gameMode.en,
  powerMode: powerMode.en,
  localApi: localApi.en,
  actions: actions.en,
  deviceUse: deviceUse.en,
  levelPopup: levelPopup.en,
  deviceAlerts: deviceAlerts.en,
  capsLock: capsLock.en,
  lyrics: lyrics.en,
  musicBar: musicBar.en,
  calendar: calendar.en,
  backup: backup.en,
  dataHome: dataHome.en,
  generalLogs: generalLogs.en,
  networkProxy: networkProxy.en,
  githubMirrors: githubMirrors.en,
  permissions: permissions.en,

  shortcuts: shortcuts.en,

  pageShortcuts: pageShortcuts.en,

  project: project.en,
  contributors: contributors.en,

  aboutPlugins: aboutPlugins.en,

  language: language.en,

  appearance: appearance.en,

  layout: layout.en,
  notch: notch.en,

  todo: todo.en,

  agent: agent.en,
  agentNotice: agentNotice.en,

  clipboard: clipboard.en,

  colors: colors.en,

  presets: presets.en,

  save: save.en,
  plugins: plugins.en,
  sounds: sounds.en,
  versionHistory: versionHistory.en,
  islandFirst: islandFirst.en,
  layoutNav: layoutNav.en,
  noticeCenter: noticeCenter.en,
};
