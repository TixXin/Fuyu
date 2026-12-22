import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import { SettingsWindow } from "../../../src/desktop/ui/windows/settings/SettingsWindow";
import { saveSettingsLayout } from "../../../src/desktop/ui/windows/settings/island-first/storage";
import { unfoldSettingsSidebar } from "./unfoldSidebar";
import { isSearchIndexLoaded } from "../../../src/desktop/ui/windows/settings/searchEntries";
import { isMacOS } from "../../../src/desktop/ui/lib/platform";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import searchIndex from "../../../src/desktop/ui/windows/settings/searchIndex.json";
import whatsNewIndex from "../../../src/desktop/ui/windows/settings/whatsNewIndex.json";
import type { SettingsRowText, SettingsSearchEntry } from "../../../src/desktop/ui/windows/settings/settingsSearch";
import { settingsCategories, type SettingsCategory } from "../../../src/desktop/ui/windows/settings/categories";
import { openSettingsPageId, settingsPageSteps } from "./settingsPageSteps";
import { islandTopInset } from "../shared/settingsMocks";

const query = new URLSearchParams(location.search);
const collect = query.get("collect");
Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const original = new Map(Object.entries(localStorage).filter(([key]) => key.startsWith("fuyu-")));
window.addEventListener("beforeunload", () => {
  for (const key of Object.keys(localStorage).filter((key) => key.startsWith("fuyu-"))) {
    if (!original.has(key)) localStorage.removeItem(key);
  }
  for (const [key, value] of original) localStorage.setItem(key, value);
});
for (const key of Object.keys(localStorage).filter((key) => key.startsWith("fuyu-"))) localStorage.removeItem(key);
localStorage.setItem(LOCALE_STORAGE_KEY, collect === "en" ? "en" : "zh-CN");
localStorage.setItem("fuyu-save-directory", "");
localStorage.setItem("fuyu-qq-notification-access-requested", "true");
const state = query.get("state");
if (state === "on" || state === "ccConnect") {
  const allOn = Object.fromEntries(Object.entries(DEFAULT_SETTINGS).map(([key, value]) => [key, typeof value === "boolean" ? true : value]));
  localStorage.setItem("fuyu-settings", JSON.stringify({ ...allOn, expandTrigger: "click", islandMotion: "pop", appearanceMode: "liquidGlass", glassColorSource: "custom", tuckStyle: "hidden", tuckHintColor: "custom", ...(isMacOS ? { lyricsTaskbar: false, glassBackdrop: "wallpaper" } : {}) }));
  localStorage.setItem("fuyu-agent-push", JSON.stringify({ enabled: true, channel: state === "ccConnect" ? "ccConnect" : "bark" }));
  localStorage.setItem("fuyu-voice-input", JSON.stringify({ enabled: true }));
  localStorage.setItem("fuyu-agent-approval", JSON.stringify({ onIsland: true, whenInFront: true }));
  localStorage.setItem("fuyu-agent-sounds", JSON.stringify({ enabled: true, quietHours: { enabled: true, start: "22:00", end: "08:00" } }));
}

saveSettingsLayout("classic");
const root = createRoot(document.getElementById("root")!);
const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const wait = (ms: number) => act(() => new Promise<void>((resolve) => setTimeout(resolve, ms)));
const text = (element: Element | null | undefined) => (element?.textContent ?? "").replace(/\s+/g, " ").trim();
const LONG_FOOTNOTE = 100;
const PAGE_LOAD_MS = 1500;
const categories = () => [...document.querySelectorAll<HTMLElement>(".settings-sidebar__item[data-category]")].map((item) => item.dataset.category!);
const openPage = async (category: string) => {
  await unfoldSettingsSidebar();
  for (const step of settingsPageSteps(category as SettingsCategory)) {
    const find = () => document.querySelector<HTMLButtonElement>(step);
    for (let spent = 0; !find() && step.includes("notice-source") && spent < PAGE_LOAD_MS; spent += 50) await wait(50);
    const target = find();
    if (!target) return false;
    await act(async () => { target.click(); });
  }
  await wait(60);
  for (let spent = 0; spent < PAGE_LOAD_MS && !document.querySelector(".editor-panel .settings-row"); spent += 60) await wait(60);
  return openSettingsPageId() === category;
};
const allPages = async () => {
  const pages: string[] = [];
  for (const page of settingsCategories()) if (await openPage(page)) pages.push(page);
  return pages;
};

function rowsOnPage(within = ".editor-panel"): (SettingsRowText & { since?: string; indent?: boolean })[] {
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

const type = async (value: string) => {
  const input = document.querySelector<HTMLInputElement>(".settings-sidebar__search input")!;
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => {
    input.focus();
    setter.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  for (let spent = 0; value.trim() !== "" && !isSearchIndexLoaded() && spent < 2000; spent += 20) {
    await wait(20);
  }
};
const pressEnter = () => act(async () => {
  document.querySelector<HTMLInputElement>(".settings-sidebar__search input")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
});
const hits = (page?: string) =>
  [...document.querySelectorAll<HTMLElement>(`.settings-sidebar__hit${page ? `[data-page='${page}']` : ""}`)].map((hit) => text(hit));
const current = () => openSettingsPageId();

try {
  await act(async () => { root.render(<StrictMode><I18nProvider><SettingsWindow /></I18nProvider></StrictMode>); });
  await unfoldSettingsSidebar();
  if (collect) {
    const rows: ({ page: string } & SettingsRowText)[] = [];
    for (const category of await allPages()) {
      await openPage(category);
      rows.push(...rowsOnPage().map((row) => ({ page: category, ...row })));
      for (const tab of [...document.querySelectorAll<HTMLElement>(".editor-panel [data-search-tab][aria-selected='false']")]) {
        await act(async () => { tab.click(); });
        await wait(60);
        rows.push(...rowsOnPage(".editor-panel [role='tabpanel']").map((row) => ({ page: category, ...row })));
      }
    }
    document.documentElement.dataset.index = JSON.stringify(rows);
    results.textContent = `PASS collected ${rows.length} rows\nALL PASS`;
    document.documentElement.dataset.testResult = "passed";
  } else {
    const entries = searchIndex.entries as SettingsSearchEntry[];
    check(entries.length > 50, "The index lists the settings of every page (run pnpm settings:index if it is empty)");
    const missing: string[] = [];
    const rowsByPage = new Map<string, ReturnType<typeof rowsOnPage>>();
    const flatHints: string[] = [];
    for (const category of await allPages()) {
      check(await openPage(category), `${category} opens again`);
      const rows = rowsOnPage();
      rowsByPage.set(category, rows);
      const known = new Set(entries.filter((entry) => entry.page === category).map((entry) => entry["zh-CN"].title));
      for (const row of rows) if (!known.has(row.title)) missing.push(`${category} › ${row.title}`);
      for (const element of document.querySelectorAll<HTMLElement>(".editor-panel [class*='__hint'], .editor-panel [class*='__intro'], .editor-panel .settings-footnote")) {
        const value = text(element);
        const loose = element.matches(".settings-footnote") ? value.length > LONG_FOOTNOTE : [...element.classList].some((name) => /__(hint|intro)$/.test(name)) && value.length > 0;
        if (loose && element.checkVisibility()) flatHints.push(`${category} › ${value.slice(0, 24)}`);
      }
    }
    localStorage.setItem("fuyu-agent-push", JSON.stringify({ enabled: true, channel: "ccConnect" }));
    await openPage("general");
    check(await openPage("agentPush"), "agentPush opens with the cc-connect channel");
    const pushTitles = new Set(entries.filter((entry) => entry.page === "agentPush").map((entry) => entry["zh-CN"].title));
    for (const row of rowsOnPage()) if (!pushTitles.has(row.title)) missing.push(`agentPush (cc-connect) › ${row.title}`);
    check(rowsOnPage().some((row) => row.title === "只推标题"), "The cc-connect channel shows its titles-only row");
    localStorage.removeItem("fuyu-agent-push");
    check(missing.length === 0, `Every row the pages show is in searchIndex.json${missing.length ? ` (missing: ${missing.join("; ")}; run pnpm settings:index)` : ""}`);
    check(flatHints.length === 0, `Static explanations sit behind an info icon, not as visible hint/intro text or a footnote over ${LONG_FOOTNOTE} characters (docs/design/settings-row-hints.md)${flatHints.length ? `: ${flatHints.join("; ")}` : ""}`);

    const whatsNewEntries = whatsNewIndex.entries as { page: string; since: string; "zh-CN": { title: string } }[];
    const expectedWhatsNew = entries.filter((entry) => entry.since).map((entry) => `${entry.page}:${entry.since}:${entry["zh-CN"].title}`);
    const actualWhatsNew = whatsNewEntries.map((entry) => `${entry.page}:${entry.since}:${entry["zh-CN"].title}`);
    check(expectedWhatsNew.join("\n") === actualWhatsNew.join("\n"), "whatsNewIndex.json stays in sync with since entries in searchIndex.json");
    check(
      whatsNewEntries.some((entry) => rowsByPage.get(entry.page)?.some((row) => row.title === entry["zh-CN"].title && !row.since)),
      "Auto-detected new settings appear in whatsNewIndex.json without manual since props",
    );
    await type("会话来源");
    check(hits("agentSessions").includes("会话来源"), "A setting's title finds the setting under its page");
    await pressEnter();
    await wait(120);
    check(current() === "agentSessions", "Enter on a title hit opens its page");
    const found = document.querySelector(".editor-panel .settings-row--found");
    check(text(found?.querySelector(".settings-row__title")) === "会话来源", "…and marks the row it found");

    await type("弹出提醒");
    check(document.querySelector(".settings-sidebar__hit--tab[data-tab='agentAlerts']") && categories().includes("noticeCenter"),
      "Words written together find a page whose keywords have them apart, shown as a tab under its sidebar item");
    await type("隐藏已退出的会话");
    check(hits("agentSessions").includes("隐藏已退出的会话"), "A switch's title finds it");
    await type("进程");
    check(hits("agentSessions").includes("隐藏已退出的会话"), "A word of a setting's description finds it");
    await type("zzqxjv");
    check(document.querySelector(".settings-sidebar__empty"), "Nothing found says so");
    await type("天气插件");
    await wait(200);
    check(document.querySelector(".settings-sidebar__hit[data-tab='pluginMarket']") && !document.querySelector("[data-market-hits]"), "With the plugin host not connected there is no market group, and the words it does know still lead to the plugin pages");
    await type("hide sessions");
    check(hits("agentSessions").includes("隐藏已退出的会话"), "English words find a setting in the Chinese interface, shown in Chinese");
    await type("顶部栏");
    check(!hits("appearance").includes("顶部栏"), "Without a top work-area inset, Windows search hides the Top bar row");
    await type("");
    islandTopInset.value = true;
    try {
      await type("顶部栏");
      for (let spent = 0; !hits("appearance").includes("顶部栏") && spent < 1000; spent += 20) await wait(20);
      check(hits("appearance").includes("顶部栏"), "With a top work-area inset, Windows search finds the Top bar row");
      await pressEnter();
      let topBarFound: Element | null = null;
      for (let spent = 0; !topBarFound && spent < 2500; spent += 50) {
        await wait(50);
        topBarFound = document.querySelector(".editor-panel .settings-row--found");
      }
      check(text(topBarFound?.querySelector(".settings-row__title")) === "顶部栏", "…and opening Top bar jumps to Appearance and marks the row");
      await type("");
    } finally {
      islandTopInset.value = false;
    }
    await type("水母画风");
    check(hits("islandLayout").includes("水母画风"), "A row behind another item's style tab is found too");
    await pressEnter();
    let behindTab: Element | null = null;
    for (let spent = 0; !behindTab && spent < 2500; spent += 50) {
      await wait(50);
      behindTab = document.querySelector(".editor-panel [role='tabpanel'] .settings-row--found");
    }
    check(text(behindTab?.querySelector(".settings-row__title")) === "水母画风" && behindTab?.checkVisibility(), "…and opening it switches to that item's tab and marks the row");
    await type("");
    await openPage("pluginsV3");
    await type("每日预算");
    await act(async () => { document.querySelector<HTMLButtonElement>(".settings-sidebar__hit[data-page='agentRings']")!.click(); });
    let budget: HTMLElement | null = null;
    for (let spent = 0; !budget && spent < 2500; spent += 50) {
      await wait(50);
      budget = document.querySelector<HTMLElement>(".editor-panel .settings-row--found");
    }
    check(current() === "agentRings" && text(budget?.querySelector(".settings-row__title")) === "每日预算", "Clicking a hit from another page opens its page and marks the row");
    const shifted = [document.scrollingElement, ...document.querySelectorAll(".settings-layout, .settings-layout *")].filter((element) => element && element.scrollTop > 0 && !element.matches(".editor-panel"));
    check(shifted.length === 0, "…scrolling only the page, not the window around it");
    await type("");
    await openPage("themeStyle");
    await act(async () => { [...document.querySelectorAll<HTMLButtonElement>(".editor-panel button")].find((button) => button.textContent === "液态玻璃")!.click(); });
    await type("扫光");
    await pressEnter();
    await wait(120);
    const folded = document.querySelector<HTMLElement>(".editor-panel .settings-row--found");
    check(text(folded?.querySelector(".settings-row__title")) === "扫光" && folded?.closest<HTMLDetailsElement>("details.settings-advanced")?.open && folded.checkVisibility(),
      "A hit inside a folded Advanced group unfolds it and marks the row");
    await type("");
    await openPage("themeStyle");
    await act(async () => { [...document.querySelectorAll<HTMLButtonElement>(".editor-panel button")].find((button) => button.textContent === "经典")!.click(); });
    await openPage("behavior");
    const hoverSwitchRow = [...document.querySelectorAll<HTMLElement>(".editor-panel .settings-row")]
      .find((row) => text(row.querySelector(".settings-row__title")) === "悬停切换页面");
    const hoverSwitchInput = hoverSwitchRow?.querySelector<HTMLInputElement>("input[role='switch']");
    const hoverHintBtn = hoverSwitchRow?.querySelector<HTMLButtonElement>(".settings-info-hint__trigger");
    const beforeChecked = hoverSwitchInput?.checked;
    check(
      hoverSwitchRow
        && !hoverSwitchRow.querySelector(".settings-row__description")
        && Boolean(hoverSwitchRow.dataset.searchHint?.includes("划过的图标"))
        && Boolean(hoverHintBtn),
      "Static row hint renders behind the info icon instead of an inline description while keeping search metadata",
    );
    await act(async () => { hoverHintBtn?.click(); });
    const hintPopover = document.querySelector<HTMLElement>(".settings-info-hint__popover[role='tooltip']");
    check(
      Boolean(hintPopover?.textContent?.includes("划过的图标")) && hoverSwitchInput?.checked === beforeChecked,
      "Clicking the info icon opens the hint popover without toggling the row switch",
    );
    await act(async () => { document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); });
    check(!document.querySelector(".settings-info-hint__popover"), "Pressing Escape closes the hint popover");
    const previewNow = Date.now();
    Date.now = () => previewNow;
    await openPage("agentSessions");
    await type("外观");
    check(categories().includes("islandLayout"), "A page's name still finds the page");
    for (let spent = 0; document.querySelector(".settings-row--found") && spent < 4000; spent += 50) await wait(50);
    check(!document.querySelector(".settings-row--found"), "The found row's mark fades after a moment");

    results.textContent = `${messages.join("\n")}\nALL PASS`;
    document.documentElement.dataset.testResult = "passed";
  }
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${error instanceof Error ? error.message : String(error)}`;
  document.documentElement.dataset.testResult = "failed";
}
