import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import { loadPinyin } from "../../../src/desktop/ui/lib/pinyin/pinyin";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { zhCN } from "../../../src/desktop/ui/i18n/sections/settings";
import { isMacOS } from "../../../src/desktop/ui/lib/platform";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
import type { IslandSettings } from "../../../src/desktop/ui/lib/settings/types";
import type { SettingsCategory } from "../../../src/desktop/ui/windows/settings/categories";
import { isChanged } from "../../../src/desktop/ui/windows/settings/changed/field";
import { RECENT_SETTINGS_STORAGE_KEY } from "../../../src/desktop/ui/windows/settings/changed/recentSettings";
import { SETTING_FIELDS } from "../../../src/desktop/ui/windows/settings/changed/settingFields";
import type { IslandSpot } from "../../../src/desktop/ui/components/island-preview/PreviewSpot";
import { spotTarget } from "../../../src/desktop/ui/windows/settings/islandSpots";
import { saveSettingsLayout } from "../../../src/desktop/ui/windows/settings/island-first/storage";
import { SettingsWindow } from "../../../src/desktop/ui/windows/settings/SettingsWindow";
import { until } from "../shared/pollUntil";
import { SETTINGS_FOCUS_STORAGE_KEY, requestSettingsFocus } from "../../../src/desktop/ui/windows/settings/storage";
import { BUILTIN_THEME_IDS, builtinThemeInUse } from "../../../src/desktop/ui/lib/theme/builtinThemes";
import "../shared/settingsMocks";
import { loadSettingsPages } from "./settingsPageModules";
import { openSettingsPageId, settingsPageSteps } from "./settingsPageSteps";
import { unfoldSettingsSidebar } from "./unfoldSidebar";

const PRIMARY = isMacOS ? { metaKey: true } : { ctrlKey: true };
const show = new URLSearchParams(location.search).get("show");
Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: show === null });
const original = new Map(Object.entries(localStorage).filter(([key]) => key.startsWith("fuyu-")));
const clear = () => Object.keys(localStorage).filter((key) => key.startsWith("fuyu-")).forEach((key) => localStorage.removeItem(key));
const restore = () => { clear(); for (const [key, value] of original) localStorage.setItem(key, value); };
window.addEventListener("beforeunload", restore);
clear();
localStorage.setItem(LOCALE_STORAGE_KEY, show === "en" ? "en" : "zh-CN");
localStorage.setItem("fuyu-save-directory", "");
localStorage.setItem("fuyu-qq-notification-access-requested", "true");
const ON = { todoEnabled: true, calendarEnabled: true, musicEnabled: true, translationEnabled: true, shelfEnabled: true, screenshotEnabled: true, agentStatusEnabled: true };
const save = (patch: Partial<IslandSettings>) => localStorage.setItem("fuyu-settings", JSON.stringify({ ...DEFAULT_SETTINGS, ...ON, ...patch }));
const stored = () => JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as IslandSettings;
save(show === null ? {} : { themeMode: "light", autoTuck: true, panelWidth: 900, expandTrigger: "click", darkBackgroundColor: "#203040", islandBackgroundColor: "#203040", lyricsKaraokeGlow: true });
saveSettingsLayout("classic");

const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
let root = createRoot(document.getElementById("root")!);
const mount = async () => {
  await act(async () => { root.render(<StrictMode><I18nProvider><SettingsWindow /></I18nProvider></StrictMode>); });
  await until(() => document.querySelector(".home-search"));
};
const remount = async (patch: Partial<IslandSettings>) => {
  await act(async () => { root.unmount(); });
  save(patch);
  root = createRoot(document.getElementById("root")!);
  await mount();
};
const all = <T extends HTMLElement = HTMLElement>(selector: string) => [...document.querySelectorAll<T>(selector)];
const one = <T extends HTMLElement = HTMLElement>(selector: string) => {
  const found = document.querySelector<T>(selector);
  if (!found) throw new Error(`Missing ${selector}`);
  return found;
};
const text = (element: Element | null | undefined) => (element?.textContent ?? "").replace(/\s+/g, " ").trim();
const frame = () => new Promise((resolve) => requestAnimationFrame(resolve));
const click = (element: HTMLElement) => act(async () => { element.click(); await frame(); await frame(); });
const homeInput = () => one<HTMLInputElement>("[data-home-search]");
const type = async (value: string) => {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => {
    homeInput().focus();
    setter.call(homeInput(), value);
    homeInput().dispatchEvent(new Event("input", { bubbles: true }));
  });
};
const press = (target: EventTarget, key: string, init: KeyboardEventInit = {}) => act(async () => { target.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init })); });
const openPage = async (page: SettingsCategory) => {
  await unfoldSettingsSidebar();
  for (const step of settingsPageSteps(page)) if (await until(() => document.querySelector(step))) await click(one(step));
  await until(() => openSettingsPageId() === page && document.querySelector(".editor-panel")?.firstElementChild);
};
const line = (key: string) => one(`.setting-line[data-field='${key}']`);
const lineTitles = () => all(".setting-line__title").map(text);
const count = () => Number(/\d+$/.exec(text(one(".changed-settings-open")))?.[0]);

async function checkHomeSearch() {
  check(homeInput().getBoundingClientRect().height >= 40 && getComputedStyle(one(".settings-sidebar__search")).visibility === "visible", "The home page has its large search box, and the sidebar keeps its own");
  await press(window, "k", PRIMARY);
  check(document.activeElement === homeInput(), "Ctrl+K puts the cursor in it");
  await type("tx");
  check(await act(async () => loadPinyin()), "Searching in Latin letters loads the pinyin dictionary");
  await until(() => lineTitles().some((title) => title.includes("提醒")));
  const groups = all(".home-results .settings-group__title").map(text);
  check(lineTitles().some((title) => title.includes("提醒")) && groups.length > 0 && groups.some((title) => title.includes(" › ")), "Pinyin initials find settings, grouped by entry and tab");
  check(!document.querySelector(".settings-overview__tile"), "Results take the place of the rest of the page");
  await type("音效");
  check(lineTitles().some((title) => title.includes("声音") || title.includes("提示音")), "A word that means the same finds the setting");
  await type("zzqxjv");
  check(document.querySelector(".home-results__empty"), "Nothing found says so");
  await type("有新消息时露出");
  const toggle = () => line("revealOnMessage").querySelector<HTMLInputElement>("input[role='switch']")!;
  await until(() => document.querySelector(".setting-line[data-field='revealOnMessage']"));
  check(toggle().checked, "A switch shows its state in the results");
  await click(toggle());
  check(!toggle().checked && stored().revealOnMessage === false, "…and flips right there");
  await press(homeInput(), "ArrowDown");
  check(document.activeElement?.closest(".home-results"), "The down arrow moves into the results");
  await press(homeInput(), "Escape");
  check(homeInput().value === "" && document.querySelector(".settings-overview__tile"), "Escape clears the search and brings the page back");
}

async function checkHome() {
  check(all(".settings-overview__tile").length === 10, "Ten everyday settings sit on the home page");
  check(lineTitles().join() === zhCN.expand.revealOnMessage && localStorage.getItem(RECENT_SETTINGS_STORAGE_KEY) === '["revealOnMessage"]', "The setting just changed is listed as recent");
  const dnd = all(".settings-overview__tile").find((tile) => text(tile).includes(zhCN.gameMode.doNotDisturb))!.querySelector<HTMLInputElement>("input")!;
  await click(dnd);
  check(stored().gameDoNotDisturb === !DEFAULT_SETTINGS.gameDoNotDisturb && lineTitles()[0] === zhCN.gameMode.doNotDisturb, "A tile changes the setting and moves it to the top of the recent list");
  await click(line("revealOnMessage").querySelector<HTMLButtonElement>(".setting-line__locate")!);
  await until(() => document.querySelector(".settings-row--found"));
  check(openSettingsPageId() === "behaviorTuck" && text(one(".settings-row--found .settings-row__title")) === zhCN.expand.revealOnMessage, "Go to opens the page and marks the row");
  check(all(".settings-row__changed").length === 1 && one(".settings-row__changed").closest(".settings-row")!.contains(one(".settings-row--found .settings-row__title")), "A changed setting has a dot next to its title, the others do not");
  check(getComputedStyle(one(".settings-sidebar__search")).visibility === "visible", "Other pages keep the sidebar search");
  await press(window, "k", PRIMARY);
  check(document.activeElement?.closest(".settings-sidebar__search"), "…and Ctrl+K reaches it");
}

async function checkTuckTile() {
  await remount({ maximizedAutoTuck: true });
  const trigger = () => one<HTMLButtonElement>(`.settings-overview__quick button[aria-label='${zhCN.expand.tuckMode}']`);
  const pick = async (label: string) => {
    await click(trigger());
    await click((await until(() => all("[role='option']").find((option) => text(option) === label)))!);
  };
  check(text(trigger()) === zhCN.expand.tuckModes.scenes, "The tucking tile shows the way in use");
  await pick(zhCN.expand.tuckModes.never);
  check(text(trigger()) === zhCN.expand.tuckModes.never && !stored().gameAutoTuck && !stored().maximizedAutoTuck, "Never on the home page turns every case off");
  await pick(zhCN.expand.tuckModes.scenes);
  check(stored().gameAutoTuck && stored().maximizedAutoTuck && !stored().autoTuck, "…and going back restores the ones chosen before");
  await pick(zhCN.expand.tuckModes.idle);
  check(stored().autoTuck && lineTitles()[0] === zhCN.expand.tuckMode, "When idle is one pick away and listed as recent");
  await remount({});
}

async function checkLookTiles() {
  await openPage("overview");
  const swatches = () => all<HTMLButtonElement>(".home-look__swatch");
  await click(swatches()[2]);
  check(builtinThemeInUse(stored()) === BUILTIN_THEME_IDS[2] && swatches()[2].getAttribute("aria-pressed") === "true", "A swatch on the home page puts that theme on the island");
  await click(swatches()[0]);
  const size = () => all(".settings-overview__tile").find((tile) => text(tile).includes(zhCN.overview.size))!;
  const choose = async (label: string) => {
    await click(size().querySelector<HTMLElement>("button")!);
    await until(() => all("[role='option']").some((option) => text(option) === label));
    await click(all("[role='option']").find((option) => text(option) === label)!);
  };
  await choose(zhCN.overview.sizes.large);
  check(stored().collapsedScale > 1 && stored().expandedScale > 1, "Large makes the collapsed and the open island bigger");
  await choose(zhCN.overview.sizes.standard);
  check(stored().collapsedScale === DEFAULT_SETTINGS.collapsedScale && stored().expandedScale === DEFAULT_SETTINGS.expandedScale, "Standard puts both back");
  await click(one(".home-look__themes .settings-link-button"));
  await until(() => openSettingsPageId() === "theme");
  check(openSettingsPageId() === "theme", "More opens the theme page");
  await openPage("overview");
  await act(async () => {
    requestSettingsFocus("theme");
    window.dispatchEvent(new StorageEvent("storage", { key: SETTINGS_FOCUS_STORAGE_KEY, newValue: localStorage.getItem(SETTINGS_FOCUS_STORAGE_KEY) }));
  });
  await until(() => openSettingsPageId() === "theme");
  check(openSettingsPageId() === "theme", "Change theme in the island's menu lands on the theme page");
}

async function checkCustomSwatch() {
  await remount({ darkBackgroundColor: "#203040", islandBackgroundColor: "#203040" });
  await openPage("overview");
  const pressed = () => all<HTMLButtonElement>(".home-look__swatch[aria-pressed='true']");
  check(pressed().length === 1 && pressed()[0].title === zhCN.overview.customTheme, "Colours changed by hand show as a custom swatch in use");
  await click(pressed()[0]);
  await until(() => openSettingsPageId() === "theme");
  check(openSettingsPageId() === "theme" && builtinThemeInUse(stored()) === null, "The custom swatch opens the theme page and changes nothing");
  await remount({});
}

async function checkOpacityCards() {
  await openPage("themeStyle");
  const panel = one(".editor-panel");
  for (const width of [620, 540, 480, 400]) {
    panel.style.flex = "none";
    panel.style.width = `${width}px`;
    await frame();
    const inside = all(".opacity-card").every((card) => {
      const edge = card.getBoundingClientRect().right;
      const title = card.querySelector(".settings-row__title")!.getBoundingClientRect();
      const slider = card.querySelector(".settings-slider")!.getBoundingClientRect();
      const value = card.querySelector(".settings-slider__value")!.getBoundingClientRect();
      return slider.right <= edge && value.right <= edge && slider.top >= title.bottom;
    });
    check(all(".opacity-card").length === 2 && inside, `Both opacity sliders stay in their cards, under their names, at ${width}px`);
  }
  panel.removeAttribute("style");
}

async function checkFoldedRow() {
  await openPage("overview");
  await type(zhCN.agentNotice.afterHover);
  await until(() => document.querySelector(".setting-line[data-field='agentNoticeAfterHoverSeconds'] .setting-line__locate"));
  await click(line("agentNoticeAfterHoverSeconds").querySelector<HTMLButtonElement>(".setting-line__locate")!);
  await until(() => document.querySelector(".settings-row--found"));
  const found = one(".settings-row--found");
  check(text(found.querySelector(".settings-row__title")) === zhCN.agentNotice.afterHover && found.closest("details")?.open, "Going to a setting under Advanced from the search opens the fold");
}

async function checkIslandTile() {
  await openPage("overview");
  await click(all(".settings-overview__next-tile").find((tile) => text(tile).includes(zhCN.overview.look))!);
  const rows = () => all(".settings-row__title").map(text);
  const promised = [zhCN.layout.marginY, zhCN.layout.collapsedScale, zhCN.layout.expandedScale];
  await until(() => promised.every((title) => rows().includes(title)));
  check(openSettingsPageId() === "appearance" && promised.every((title) => rows().includes(title)), `The tile about the island opens the page with its size, place and distance from the top (${rows().join("、")})`);
}

async function checkChangedPage() {
  await openPage("overview");
  check(count() === 2, "The home page counts what differs from the defaults");
  await openPage("changed");
  check(openSettingsPageId() === "changed" && text(one(".settings-page__crumb")) === `${zhCN.categories.overview}/${zhCN.categories.changed}`, "The button opens the list, one step below the home page");
  check(text(line("revealOnMessage")).includes(zhCN.changed.original(zhCN.changed.on)) && all(".changed-settings .settings-group__title").map(text).every((title) => title.startsWith(`${zhCN.categories.entries.islandLayout} › `)), "Each setting says its default, under its entry and tab");
  await click(line("revealOnMessage").querySelector<HTMLButtonElement>(".settings-link-button")!);
  check(stored().revealOnMessage === DEFAULT_SETTINGS.revealOnMessage && !document.querySelector("[data-field='revealOnMessage']"), "Reset puts one setting back and takes it off the list");
  const resetAll = () => all<HTMLButtonElement>(".changed-settings__top .settings-link-button");
  await click(resetAll()[0]);
  check(stored().gameDoNotDisturb === !DEFAULT_SETTINGS.gameDoNotDisturb && resetAll().length === 2, "Resetting everything asks first, in place");
  await click(resetAll()[1]);
  check(stored().gameDoNotDisturb === DEFAULT_SETTINGS.gameDoNotDisturb && text(one(".changed-settings--none")).includes(zhCN.changed.none), "…then says everything is at its default");
  check(stored().todoEnabled === true, "Feature switches are left alone");
}

async function checkIslandSpots() {
  for (const [spot, label] of Object.entries(zhCN.appearance.preview.spots) as [IslandSpot, string][]) {
    await openPage("theme");
    one(".editor-panel").scrollTo({ top: 0 });
    const part = await until(() => (one(".editor-panel").scrollTop === 0 ? document.querySelector<HTMLElement>(`.island-preview__desktop [data-spot='${spot}']`) : null));
    if (spot === "notch" && !part) continue;
    check(part?.getAttribute("aria-label") === label, `The preview's "${label}" part can be pointed at`);
    const box = part!.getBoundingClientRect();
    const hit = document.elementFromPoint(spot === "panel" ? box.right - 5 : box.left + box.width / 2, spot === "panel" ? box.bottom - 5 : box.top + box.height / 2);
    check(hit?.closest("[data-spot]") === part, "…and nothing else lies on top of it");
    const target = spotTarget(spot, zhCN);
    await click(part!);
    await until(() => openSettingsPageId() === target.page && (!target.title || document.querySelector(".settings-row--found")));
    check(openSettingsPageId() === target.page && (!target.title || text(document.querySelector(".settings-row--found .settings-row__title")) === target.title), `…and leads to ${target.page}${target.title ? ` › ${target.title}` : ""}`);
  }
}

async function checkRowsMatchFields() {
  const flipped: Record<string, unknown> = {};
  for (const item of SETTING_FIELDS) {
    if (item.toggle) flipped[item.key] = !DEFAULT_SETTINGS[item.key];
    const other = item.choices && Object.keys(item.choices(zhCN)).find((value) => value !== DEFAULT_SETTINGS[item.key]);
    if (other) flipped[item.key] = other;
  }
  await remount({ ...flipped, autoTuck: true, hoverSwitchPage: true, expandTrigger: "hover", appearanceMode: "liquidGlass", tuckStyle: "line" } as Partial<IslandSettings>);
  const now = stored();
  const pages = [...new Set(SETTING_FIELDS.filter((item) => isChanged(item, now)).map((item) => item.page))];
  const wrongDots: string[] = [];
  const wrongSwitches: string[] = [];
  let seen = 0;
  for (const page of pages) {
    await openPage(page);
    const rows = () => all(".editor-panel .settings-row:not([data-search='off'])");
    const fields = SETTING_FIELDS.filter((item) => item.page === page);
    for (const row of rows()) {
      const title = text(row.querySelector(".settings-row__title"));
      const item = fields.find((other) => other.title(zhCN) === title);
      const expected = item !== undefined && isChanged(item, stored());
      if (Boolean(row.querySelector(".settings-row__changed")) !== expected) wrongDots.push(`${page} › ${title}`);
      if (expected) seen += 1;
    }
    for (const item of fields.filter((other) => other.toggle)) {
      const row = () => rows().find((other) => text(other.querySelector(".settings-row__title")) === item.title(zhCN));
      const input = row()?.querySelector<HTMLInputElement>("input[role='switch']");
      if (!input || input.disabled) continue;
      const before = stored();
      await click(input);
      const after = stored();
      const touched = Object.keys(after).filter((key) => JSON.stringify(after[key as keyof IslandSettings]) !== JSON.stringify(before[key as keyof IslandSettings]));
      if (touched.filter((key) => key !== "agentAlertWaiting").join() !== item.key) wrongSwitches.push(`${item.key} → ${touched.join()}`);
      const again = row()?.querySelector<HTMLInputElement>("input[role='switch']");
      if (again) await click(again);
    }
  }
  check(seen > 60 && wrongDots.length === 0, `Dots sit exactly on the rows that differ${wrongDots.length ? `: ${wrongDots.join("; ")}` : ""} (${seen > 60 ? "enough rows seen" : seen})`);
  check(wrongSwitches.length === 0, `A switch on the home page changes the same setting as the switch on its own page${wrongSwitches.length ? `: ${wrongSwitches.join("; ")}` : ""}`);
}

async function checkNoticePause() {
  await openPage("noticeCenter");
  await until(() => document.querySelector(".notice-pause"));
  const choice = (index: number) => all(".notice-pause .settings-choice__option")[index];
  check(choice(0).getAttribute("aria-pressed") === "true" && !localStorage.getItem("fuyu-notice-pause"), "Alerts are not paused to begin with");
  await click(choice(1));
  const until1h = (JSON.parse(localStorage.getItem("fuyu-notice-pause")!) as { until: number }).until - Date.now();
  check(until1h > 3_590_000 && until1h <= 3_600_000 && text(one(".notice-pause .settings-row__description")).includes("恢复"), "Pausing for an hour says when alerts come back");
  await click(one(".settings-sidebar__item[data-category='overview']"));
  await until(() => document.querySelector(".home-search"));
  check(document.querySelector(".settings-overview .notice-pause"), "The home page shows that alerts are paused");
  await click(choice(0));
  check(!document.querySelector(".notice-pause") && !localStorage.getItem("fuyu-notice-pause"), "…and lets go of the pause right there");
  await openPage("noticeCenter");
  const island = (source: string) => one<HTMLInputElement>(`#notice-source-${source}-island`);
  await remount({ agentAlertCompleted: false });
  await openPage("noticeCenter");
  await click(island("agents"));
  check(!stored().agentAlertApproval && !stored().agentAlertFailed && stored().agentQuotaAlertPercent === 0 && !island("agents").checked, "The island switch turns every alert of a source off");
  await click(island("agents"));
  check(stored().agentAlertApproval && stored().agentAlertFailed && !stored().agentAlertCompleted && stored().agentQuotaAlertPercent === DEFAULT_SETTINGS.agentQuotaAlertPercent, "Switching it back on restores only what was on before");
  await remount({});
}

if (show === null) {
  try {
    await loadSettingsPages();
    await mount();
    check(count() === 0, "A fresh install has nothing changed");
    await checkHomeSearch();
    await checkHome();
    await checkChangedPage();
    await checkIslandSpots();
    await checkRowsMatchFields();
    await checkNoticePause();
    await checkIslandTile();
    await checkTuckTile();
    await checkCustomSwatch();
    await checkLookTiles();
    await checkOpacityCards();
    await checkFoldedRow();
    await remount({});
    await act(async () => { root.unmount(); });
    document.documentElement.dataset.testResult = "passed";
    messages.push("ALL PASS");
  } catch (error) {
    document.documentElement.dataset.testResult = "failed";
    messages.push(`FAIL ${String(error)}`);
    console.error(error);
  } finally {
    restore();
    document.getElementById("results")!.textContent = messages.join("\n");
  }
} else {
  root.render(<I18nProvider><SettingsWindow /></I18nProvider>);
}
