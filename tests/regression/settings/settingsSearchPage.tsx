import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import { SettingsWindow } from "../../../src/desktop/ui/windows/settings/SettingsWindow";
import { saveSettingsLayout } from "../../../src/desktop/ui/windows/settings/island-first/storage";
import { isMacOS } from "../../../src/desktop/ui/lib/platform";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { featureOf, settingsCategories, type SettingsCategory } from "../../../src/desktop/ui/windows/settings/categories";
import type { SettingsRowText } from "../../../src/desktop/ui/windows/settings/settingsSearch";
import { steady, until } from "../shared/pollUntil";
import { unfoldSettingsSidebar } from "./unfoldSidebar";
import { openSettingsPageId, settingsPageSteps } from "./settingsPageSteps";
import { mockBuiltinPlugins } from "../shared/settingsMocks";

const pageModules = import.meta.glob([
  "../../../src/desktop/ui/features/*/plugin/settings.tsx",
  "../../../src/desktop/ui/features/**/*Settings{,Page,Section}.tsx",
  "../../../src/desktop/ui/features/timer/*Group.tsx",
  "../../../src/desktop/ui/features/actions/settings/ActionsPage.tsx",
  "../../../src/desktop/ui/features/updater/contributors/ContributorsSection.tsx",
  "../../../src/desktop/ui/windows/settings/**/*Page.tsx",
  "../../../src/desktop/ui/windows/settings/sections/*Section.tsx",
]);
const PAGE_READY_MS = 8000;
const PAGE_CONTENT = ".settings-group, .settings-section, .settings-row, .plugin-page, .feature-off, .changed-settings";
const SWITCHED_OFF: Partial<Record<string, string>> = { screenshot: "screenshot", voiceInput: "voice-input" };

export const query = new URLSearchParams(location.search);
Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const original = new Map(Object.entries(localStorage).filter(([key]) => key.startsWith("fuyu-")));
window.addEventListener("beforeunload", () => {
  for (const key of Object.keys(localStorage).filter((key) => key.startsWith("fuyu-"))) {
    if (!original.has(key)) localStorage.removeItem(key);
  }
  for (const [key, value] of original) localStorage.setItem(key, value);
});
for (const key of Object.keys(localStorage).filter((key) => key.startsWith("fuyu-"))) localStorage.removeItem(key);
localStorage.setItem(LOCALE_STORAGE_KEY, query.get("collect") === "en" ? "en" : "zh-CN");
localStorage.setItem("fuyu-save-directory", "");
localStorage.setItem("fuyu-qq-notification-access-requested", "true");
const state = query.get("state");
if (state === "on" || state === "ccConnect") {
  const allOn = Object.fromEntries(Object.entries(DEFAULT_SETTINGS).map(([key, value]) => [key, typeof value === "boolean" ? true : value]));
  localStorage.setItem("fuyu-settings", JSON.stringify({ ...allOn, expandTrigger: "click", messageNotice: "line", islandMotion: "pop", appearanceMode: "liquidGlass", glassColorSource: "custom", tuckStyle: "hidden", tuckHintColor: "custom", ...(isMacOS ? { lyricsTaskbar: false, glassBackdrop: "wallpaper" } : {}) }));
  localStorage.setItem("fuyu-agent-push", JSON.stringify({ enabled: true, channel: state === "ccConnect" ? "ccConnect" : "bark" }));
  localStorage.setItem("fuyu-voice-input", JSON.stringify({ enabled: true }));
  localStorage.setItem("fuyu-agent-approval", JSON.stringify({ onIsland: true, whenInFront: true }));
  localStorage.setItem("fuyu-agent-sounds", JSON.stringify({ enabled: true, quietHours: { enabled: true, start: "22:00", end: "08:00" } }));
}
if (query.get("features") === "all") {
  localStorage.setItem("fuyu-settings", JSON.stringify({ screenshotEnabled: true }));
  localStorage.setItem("fuyu-voice-input", JSON.stringify({ enabled: true }));
}

saveSettingsLayout("classic");
const root = createRoot(document.getElementById("root")!);
const messages: string[] = [];
export const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
export const text = (element: Element | null | undefined) => (element?.textContent ?? "").replace(/\s+/g, " ").trim();
const panel = () => document.querySelector<HTMLElement>(".editor-panel");

export const settled = (ready: () => unknown = () => true) => until(steady(() => panel()?.innerHTML ?? "", ready), PAGE_READY_MS);

export async function openPage(category: string) {
  await unfoldSettingsSidebar();
  for (const step of settingsPageSteps(category as SettingsCategory)) {
    const target = await until(() => document.querySelector<HTMLButtonElement>(step), PAGE_READY_MS);
    if (!target) throw new Error(`${category} did not open: nothing matched ${step} within ${PAGE_READY_MS / 1000} s`);
    await act(async () => { target.click(); });
  }
  const loaded = () => openSettingsPageId() === category && panel()?.querySelector(PAGE_CONTENT);
  if (!await settled(loaded)) throw new Error(`${category} was not ready within ${PAGE_READY_MS / 1000} s (open page: ${openSettingsPageId() ?? "none"}, ${loaded() ? "still changing" : "no content"})`);
}

export function rowsOnPage(within = ".editor-panel"): (SettingsRowText & { since?: string; indent?: boolean })[] {
  const rows = [...document.querySelectorAll<HTMLElement>(`${within} .settings-row`)].filter((row) => !row.closest("[data-search='off']"));
  return rows.flatMap((row) => {
    const title = text(row.querySelector(".settings-row__title"));
    if (!title) return [];
    const descEl = row.querySelector(".settings-row__description");
    const inlineDesc = descEl && !descEl.querySelector("[data-search='off']") ? text(descEl) : "";
    const hintDesc = (row.dataset.searchHint ?? "").replace(/\s+/g, " ").trim();
    const description = [inlineDesc, hintDesc].filter(Boolean).join(" ");
    const options = [...row.querySelectorAll(".settings-row__control option, .settings-row__control .settings-choice__option")].map(text).filter(Boolean);
    const group = text(row.closest(".settings-group")?.querySelector(".settings-group__title"));
    const since = row.dataset.since?.trim() || "";
    const indent = row.classList.contains("settings-row--indent");
    return [{ group, title, ...(description ? { description } : {}), ...(options.length ? { options } : {}), ...(since ? { since } : {}), ...(indent ? { indent: true } : {}) }];
  });
}

export function pagesInUse(): SettingsCategory[] {
  const off = new Set<string>(mockBuiltinPlugins().filter((plugin) => !plugin.enabled).map((plugin) => plugin.id));
  return settingsCategories().filter((page) => !off.has(SWITCHED_OFF[featureOf(page) ?? ""] ?? ""));
}

export async function visitPages(visit: (page: SettingsCategory) => void | Promise<void>) {
  const problems: string[] = [];
  for (const page of pagesInUse()) {
    try {
      await openPage(page);
    } catch (error) {
      problems.push(error instanceof Error ? error.message : String(error));
      continue;
    }
    await visit(page);
  }
  check(problems.length === 0, `Every settings page in use opened and was read${problems.length ? `: ${problems.join("; ")}` : ""}`);
}

export async function runSearchPage(body: () => Promise<string | void>) {
  const results = document.getElementById("results")!;
  try {
    await act(async () => { await Promise.all(Object.values(pageModules).map((load) => load())); });
    await act(async () => { root.render(<StrictMode><I18nProvider><SettingsWindow /></I18nProvider></StrictMode>); });
    await unfoldSettingsSidebar();
    const summary = await body();
    results.textContent = summary ?? `${messages.join("\n")}\nALL PASS`;
    document.documentElement.dataset.testResult = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${error instanceof Error ? error.message : String(error)}`;
    document.documentElement.dataset.testResult = "failed";
  }
}

export const closeSettings = () => act(async () => { root.unmount(); });
