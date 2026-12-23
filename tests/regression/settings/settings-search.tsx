import { act } from "react";
import { isSearchIndexLoaded } from "../../../src/desktop/ui/windows/settings/searchEntries";
import { islandTopInset } from "../shared/settingsMocks";
import { until } from "../shared/pollUntil";
import { check, openPage, runSearchPage, text } from "./settingsSearchPage";
import { openSettingsPageId } from "./settingsPageSteps";

const READY_MS = 8000;
const found = (within = ".editor-panel") => until(() => document.querySelector<HTMLElement>(`${within} .settings-row--found`), READY_MS);
const titleOf = (row: Element | null) => text(row?.querySelector(".settings-row__title"));
const categories = () => [...document.querySelectorAll<HTMLElement>(".settings-sidebar__item[data-category]")].map((item) => item.dataset.category!);
const type = async (value: string) => {
  const input = document.querySelector<HTMLInputElement>(".settings-sidebar__search input")!;
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => {
    input.focus();
    setter.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  if (value.trim() !== "") await until(isSearchIndexLoaded, READY_MS);
};
const pressEnter = () => act(async () => {
  document.querySelector<HTMLInputElement>(".settings-sidebar__search input")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
});
const hits = (page?: string) =>
  [...document.querySelectorAll<HTMLElement>(`.settings-sidebar__hit${page ? `[data-page='${page}']` : ""}`)].map((hit) => text(hit));
const current = () => openSettingsPageId();

await runSearchPage(async () => {
  await type("会话来源");
  check(hits("agentSessions").includes("会话来源"), "A setting's title finds the setting under its page");
  await pressEnter();
  check(await until(() => current() === "agentSessions", READY_MS), "Enter on a title hit opens its page");
  check(titleOf(await found()) === "会话来源", "…and marks the row it found");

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
  check(await until(() => document.querySelector(".settings-sidebar__hit[data-tab='pluginMarket']")) && !document.querySelector("[data-market-hits]"), "With the plugin host not connected there is no market group, and the words it does know still lead to the plugin pages");
  await type("hide sessions");
  check(hits("agentSessions").includes("隐藏已退出的会话"), "English words find a setting in the Chinese interface, shown in Chinese");
  await type("顶部栏");
  check(!hits("appearance").includes("顶部栏"), "Without a top work-area inset, Windows search hides the Top bar row");
  await type("");
  islandTopInset.value = true;
  try {
    await type("顶部栏");
    check(await until(() => hits("appearance").includes("顶部栏"), READY_MS), "With a top work-area inset, Windows search finds the Top bar row");
    await pressEnter();
    check(titleOf(await found()) === "顶部栏", "…and opening Top bar jumps to Appearance and marks the row");
    await type("");
  } finally {
    islandTopInset.value = false;
  }
  await type("水母画风");
  check(hits("islandLayout").includes("水母画风"), "A row behind another item's style tab is found too");
  await pressEnter();
  const behindTab = await found(".editor-panel [role='tabpanel']");
  check(titleOf(behindTab) === "水母画风" && behindTab?.checkVisibility(), "…and opening it switches to that item's tab and marks the row");
  await type("");
  await openPage("pluginsV3");
  await type("每日预算");
  await act(async () => { document.querySelector<HTMLButtonElement>(".settings-sidebar__hit[data-page='agentRings']")!.click(); });
  const budget = await found();
  check(current() === "agentRings" && titleOf(budget) === "每日预算", "Clicking a hit from another page opens its page and marks the row");
  const shifted = [document.scrollingElement, ...document.querySelectorAll(".settings-layout, .settings-layout *")].filter((element) => element && element.scrollTop > 0 && !element.matches(".editor-panel"));
  check(shifted.length === 0, "…scrolling only the page, not the window around it");
  await type("");
  await openPage("themeStyle");
  await act(async () => { [...document.querySelectorAll<HTMLButtonElement>(".editor-panel button")].find((button) => button.textContent === "液态玻璃")!.click(); });
  await type("扫光");
  await pressEnter();
  const folded = await found();
  check(titleOf(folded) === "扫光" && folded?.closest<HTMLDetailsElement>("details.settings-advanced")?.open && folded.checkVisibility(),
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
  check(await until(() => !document.querySelector(".settings-row--found"), READY_MS), "The found row's mark fades after a moment");
});
