import type { IslandForm } from "../../lib/settings/types.ts";
import { readString, writeJson, writeString } from "../../lib/storage.ts";
import { loadIslandPosition } from "../island/storage.ts";

export const SETTINGS_FOCUS_STORAGE_KEY = "fuyu-settings-focus";

export type SettingsFocusSection = "savePath" | "translation" | "music" | "calendar" | "mail" | "updates" | "agentConnect" | "general" | "voiceInput" | "pluginsV3" | "appearance" | "islandLayout" | "sideDocks" | "pluginMarket" | "agentRings" | "actions" | "pluginSettings" | "behavior" | "behaviorPower" | "shortcuts" | "aiServices" | "sync" | "screenshotHistory" | "theme";

const FOCUS_SECTIONS: readonly SettingsFocusSection[] = ["savePath", "translation", "music", "calendar", "mail", "updates", "agentConnect", "general", "voiceInput", "pluginsV3", "appearance", "islandLayout", "sideDocks", "pluginMarket", "agentRings", "actions", "pluginSettings", "behavior", "behaviorPower", "shortcuts", "aiServices", "sync", "screenshotHistory", "theme"];

export const FOCUS_REQUEST_MAX_AGE_MS = 10_000;

export interface MarketFocusTarget {
  query?: string;
  detail?: string;
  category?: string;
  bundle?: string;
  bundles?: string[];
}

export interface SettingsFocusRequest {
  section: SettingsFocusSection;
  plugin: string | null;
  tab: AboutTab | null;
  bundle: string | null;
  marketQuery: string | null;
  marketDetail: string | null;
  marketCategory: string | null;
  marketBundles: string[] | null;
}

export const ABOUT_TAB_STORAGE_KEY = "fuyu-about-tab";

export type AboutTab = "overview" | "changelog" | "plugins" | "help" | "contributors";

const ABOUT_TAB_PAGES = { overview: "about", changelog: "aboutChangelog", plugins: "aboutPlugins", help: "aboutHelp", contributors: "aboutContributors" } as const;

export type AboutPage = (typeof ABOUT_TAB_PAGES)[AboutTab];

const ABOUT_TABS: readonly AboutTab[] = ["overview", "changelog", "plugins", "help", "contributors"];

const isAboutTab = (value: unknown): value is AboutTab => ABOUT_TABS.some((tab) => tab === value);

export function aboutTabPage(tab: AboutTab): AboutPage {
  return ABOUT_TAB_PAGES[tab];
}

export function aboutTabOf(page: string): AboutTab | null {
  return ABOUT_TABS.find((tab) => ABOUT_TAB_PAGES[tab] === page) ?? null;
}

export function rememberedAboutPage(): AboutPage {
  const stored = readString(ABOUT_TAB_STORAGE_KEY);
  return aboutTabPage(isAboutTab(stored) ? stored : "overview");
}

export function rememberAboutPage(page: string) {
  const tab = aboutTabOf(page);
  if (tab !== null && readString(ABOUT_TAB_STORAGE_KEY) !== tab) writeString(ABOUT_TAB_STORAGE_KEY, tab);
}

function parseFocusRequest(stored: string): SettingsFocusRequest | null {
  try {
    const request = JSON.parse(stored) as {
      section?: unknown;
      requestedAt?: unknown;
      plugin?: unknown;
      tab?: unknown;
      bundle?: unknown;
      marketQuery?: unknown;
      marketDetail?: unknown;
      marketCategory?: unknown;
      marketBundles?: unknown;
    };

    const section = FOCUS_SECTIONS.find((known) => known === request.section);
    if (section === undefined || typeof request.requestedAt !== "number" || Date.now() - request.requestedAt >= FOCUS_REQUEST_MAX_AGE_MS) {
      return null;
    }
    const plugin = section === "pluginsV3" && typeof request.plugin === "string" && request.plugin !== "" ? request.plugin : null;
    const tab = section === "updates" && isAboutTab(request.tab) ? request.tab : null;
    const bundle = section === "pluginMarket" && typeof request.bundle === "string" && request.bundle !== "" ? request.bundle : null;
    const marketQuery = section === "pluginMarket" && typeof request.marketQuery === "string" && request.marketQuery !== "" ? request.marketQuery : null;
    const marketDetail = section === "pluginMarket" && typeof request.marketDetail === "string" && request.marketDetail !== "" ? request.marketDetail : null;
    const marketCategory = section === "pluginMarket" && typeof request.marketCategory === "string" && request.marketCategory !== "" ? request.marketCategory : null;
    const marketBundles = section === "pluginMarket" ? bundleIdsOf(request.marketBundles) : null;
    return { section, plugin, tab, bundle, marketQuery, marketDetail, marketCategory, marketBundles };
  } catch {
    return null;
  }
}

export function peekFocusRequest(): SettingsFocusRequest | null {
  const stored = window.localStorage.getItem(SETTINGS_FOCUS_STORAGE_KEY);
  return stored === null ? null : parseFocusRequest(stored);
}

export function takeFocusRequest(): SettingsFocusRequest | null {
  const stored = window.localStorage.getItem(SETTINGS_FOCUS_STORAGE_KEY);
  if (stored === null) return null;
  window.localStorage.removeItem(SETTINGS_FOCUS_STORAGE_KEY);
  return parseFocusRequest(stored);
}

const MAX_FOCUS_BUNDLES = 6;

function bundleIdsOf(value: unknown): string[] | null {
  if (!Array.isArray(value)) return null;
  const ids = [...new Set(value.filter((id): id is string => typeof id === "string" && id !== ""))].slice(0, MAX_FOCUS_BUNDLES);
  return ids.length > 0 ? ids : null;
}

export function requestSettingsFocus(
  section: SettingsFocusSection,
  plugin?: string,
  tab?: AboutTab,
  bundle?: string,
  market?: MarketFocusTarget,
) {
  const targetBundle = bundle ?? market?.bundle;
  window.localStorage.setItem(
    SETTINGS_FOCUS_STORAGE_KEY,
    JSON.stringify({
      section,
      requestedAt: Date.now(),
      ...(plugin ? { plugin } : {}),
      ...(tab ? { tab } : {}),
      ...(targetBundle ? { bundle: targetBundle } : {}),
      ...(market?.query ? { marketQuery: market.query } : {}),
      ...(market?.detail ? { marketDetail: market.detail } : {}),
      ...(market?.category ? { marketCategory: market.category } : {}),
      ...(market?.bundles?.length ? { marketBundles: market.bundles } : {}),
    }),
  );
}

export const ISLAND_POSITION_RESET_STORAGE_KEY = "fuyu-position-reset";

const POSITION_RESET_MAX_AGE_MS = 5_000;

export function requestIslandPositionReset(marginY?: number) {
  writeJson(ISLAND_POSITION_RESET_STORAGE_KEY, { requestedAt: Date.now(), marginY });
}

export function requestNotchRecenter() {
  writeJson(ISLAND_POSITION_RESET_STORAGE_KEY, { requestedAt: Date.now(), keepSettings: true });
}

export function recenterForNotch(form: IslandForm) {
  if (form === "notch" && loadIslandPosition() !== null) requestNotchRecenter();
}

export function keepsSettingsOnReset(stored: string | null) {
  try {
    return (JSON.parse(stored ?? "null") as { keepSettings?: unknown } | null)?.keepSettings === true;
  } catch {
    return false;
  }
}

export function marginOnReset(stored: string | null): number | undefined {
  try {
    const marginY = (JSON.parse(stored ?? "null") as { marginY?: unknown } | null)?.marginY;
    return typeof marginY === "number" && Number.isFinite(marginY) ? marginY : undefined;
  } catch {
    return undefined;
  }
}

export function isFreshPositionReset(stored: string | null, now = Date.now()) {
  if (stored === null) {
    return false;
  }

  try {
    const request = JSON.parse(stored) as { requestedAt?: unknown };
    return typeof request.requestedAt === "number" && now - request.requestedAt < POSITION_RESET_MAX_AGE_MS;
  } catch {
    return false;
  }
}

export const PANEL_PREVIEW_STORAGE_KEY = "fuyu-panel-preview";

export type PanelPreviewMode = "expanded" | "collapsed";

const PANEL_PREVIEW_MAX_AGE_MS = 2_000;
export const PANEL_PREVIEW_THROTTLE_MS = 350;

let lastPreviewMode: PanelPreviewMode | null = null;
let lastPreviewAt = -Infinity;

export function requestPanelPreview(mode: PanelPreviewMode, now = Date.now()) {
  if (
    lastPreviewMode === mode &&
    now >= lastPreviewAt &&
    now - lastPreviewAt < PANEL_PREVIEW_THROTTLE_MS
  ) {
    return;
  }
  if (writeJson(PANEL_PREVIEW_STORAGE_KEY, { mode, requestedAt: now })) {
    lastPreviewMode = mode;
    lastPreviewAt = now;
  }
}

export function parsePanelPreview(stored: string | null, now = Date.now()): PanelPreviewMode | null {
  if (stored === null) {
    return null;
  }

  try {
    const request = JSON.parse(stored) as { mode?: unknown; requestedAt?: unknown };

    return (request.mode === "expanded" || request.mode === "collapsed") &&
      typeof request.requestedAt === "number" &&
      now - request.requestedAt < PANEL_PREVIEW_MAX_AGE_MS
      ? request.mode
      : null;
  } catch {
    return null;
  }
}
