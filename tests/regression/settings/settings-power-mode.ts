import { act } from "react";
import type { SettingsCategory } from "../../../src/desktop/ui/windows/settings/categories";
import { checkGameModeApps, checkNotFullscreenApps, checkSharedAppList } from "./settings-game-apps";

type Check = (condition: unknown, message: string) => void;
type Helpers = {
  openPage: (category: SettingsCategory) => Promise<void>;
  texts: (selector: string) => string;
  settingRow: (title: string) => HTMLElement | undefined;
  element: <T extends HTMLElement>(selector: string) => T;
};

export async function checkBehaviorAndPowerMode(check: Check, { openPage, texts, settingRow, element }: Helpers) {
  await openPage("behavior");
  check(
    texts(".settings-subtabs__tab") === "展开与收起|动画|贴边隐藏|全屏与省电" &&
      !texts(".settings-group__title").includes("页面切换") &&
      texts(".settings-cards__label") === "点击|鼠标悬停|悬停预览|推屏幕边缘",
    "Expanding has four pages; opening is chosen from four picture cards, and page keys are no longer repeated here",
  );
  const pickOption = async (value: string) => {
    await act(async () => { document.querySelector<HTMLElement>(`.select-control__option[data-value='${value}']`)!.click(); });
  };
  const collapseTrigger = () => settingRow("收起方式")?.querySelector<HTMLButtonElement>(".select-control__trigger");
  const collapseSaved = () => JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as {
    collapseMode?: string;
    clickCollapseOnLeave?: boolean;
    pageCollapseModes?: Record<string, string>;
  };
  check(collapseTrigger()?.textContent?.trim() === "点岛外才收起" && !settingRow("鼠标移开后收起前等待"), "Click mode defaults to closing on clicking outside without the leave delay slider");
  await act(async () => { collapseTrigger()!.click(); });
  check(
    [...document.querySelectorAll(".select-control__option")].map((option) => option.textContent?.trim()).join("|") === "鼠标离开就收起|点岛外才收起|只点收起按钮或快捷键",
    "Close mode offers leave, outside click and manual button/shortcut options",
  );
  await pickOption("leave");
  check(
    collapseTrigger()?.textContent?.trim() === "鼠标离开就收起" &&
      Boolean(settingRow("鼠标移开后收起前等待")) &&
      collapseSaved().collapseMode === "leave" &&
      collapseSaved().clickCollapseOnLeave === true,
    "Choosing close-on-leave saves collapseMode and legacy mirror and shows the collapse delay slider",
  );
  await act(async () => { collapseTrigger()!.click(); });
  await pickOption("manual");
  check(
    collapseTrigger()?.textContent?.trim() === "只点收起按钮或快捷键" &&
      !settingRow("鼠标移开后收起前等待") &&
      collapseSaved().collapseMode === "manual" &&
      collapseSaved().clickCollapseOnLeave === false,
    "Choosing manual close saves it and hides the leave delay slider",
  );
  await act(async () => { collapseTrigger()!.click(); });
  await pickOption("outside");
  check(collapseSaved().collapseMode === "outside", "Returning to outside click restores the default click-mode collapse behavior");

  const firstPageTrigger = () => settingRow("按页面单独设置")?.querySelector<HTMLButtonElement>(".page-collapse-modes__item .select-control__trigger");
  check(firstPageTrigger()?.textContent?.trim() === "跟随全局", "Per-page closing starts by following the global rule");
  await act(async () => { firstPageTrigger()!.click(); });
  await pickOption("manual");
  check(Object.values(collapseSaved().pageCollapseModes ?? {}).includes("manual"), "Per-page closing stores a page override");
  await act(async () => { firstPageTrigger()!.click(); });
  await pickOption("global");
  check(Object.keys(collapseSaved().pageCollapseModes ?? {}).length === 0, "Setting a page back to follow global clears its override");

  const startTrigger = () => settingRow("展开时先显示")?.querySelector<HTMLButtonElement>(".select-control__trigger");
  const startSaved = () => JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as { expandStartPage?: string; expandStartPageId?: string; rememberLastPage?: boolean };
  check(startTrigger()?.textContent?.trim() === "上次停留的页面" && !settingRow("指定的页面"), "The panel opens on the last page by default, without the page picker");
  await act(async () => { startTrigger()!.click(); });
  check(
    [...document.querySelectorAll(".select-control__option")].map((option) => option.textContent?.trim()).join("|") === "首页|上次停留的页面|指定页面|当前活动",
    "Start page offers Home, last page, a chosen page and current activity",
  );
  await pickOption("home");
  check(startSaved().expandStartPage === "home" && startSaved().rememberLastPage === false, "Choosing Home saves it and keeps the old switch in step");
  await act(async () => { startTrigger()!.click(); });
  await pickOption("fixed");
  const pageTrigger = () => settingRow("指定的页面")?.querySelector<HTMLButtonElement>(".select-control__trigger");
  check(
    pageTrigger() !== null && pageTrigger() !== undefined && startSaved().expandStartPage === "fixed" && startSaved().rememberLastPage === false && (startSaved().expandStartPageId ?? "") !== "",
    "Choosing a chosen page shows the page picker and saves its first page",
  );
  await act(async () => { pageTrigger()!.click(); });
  const lastPage = [...document.querySelectorAll<HTMLElement>(".select-control__option")].slice(-1)[0]!;
  const lastLabel = lastPage.textContent?.trim();
  const lastId = lastPage.dataset.value;
  await act(async () => { lastPage.click(); });
  check(startSaved().expandStartPageId === lastId && pageTrigger()?.textContent?.trim() === lastLabel, "Picking a page saves its id and shows its name");
  await act(async () => { startTrigger()!.click(); });
  await pickOption("last");
  check(startSaved().expandStartPage === "last" && startSaved().rememberLastPage === true && !settingRow("指定的页面"), "Back to the last page hides the page picker and keeps the old switch in step");

  await act(async () => {
    [...document.querySelectorAll<HTMLButtonElement>(".settings-link-button")].find((link) => link.textContent === "去设置")?.click();
  });
  check(
    element(".settings-tabs__tab--active").dataset.tab === "shortcutsIsland" &&
      texts(".settings-group__title").includes("页面切换") &&
      texts(".shortcut-record-button .shortcut-keys__cap").startsWith("Alt|1–9"),
    "Its link opens Shortcuts > On the island: page keys on top as key caps",
  );

  await openPage("behaviorPower");
  await checkGameModeApps(check);
  await checkNotFullscreenApps(check);
  await checkSharedAppList(check, openPage);

  const button = (label: string) =>
    [...(settingRow("省电模式")?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((item) => item.textContent === label);
  const saved = () => (JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as { powerMode?: string }).powerMode;

  check(button("智能")?.getAttribute("aria-pressed") === "true", "Power mode defaults to Smart");
  await act(async () => { button("省电")?.click(); });
  check(
    button("省电")?.getAttribute("aria-pressed") === "true" &&
      saved() === "saver" &&
      document.documentElement.dataset.powerMotion === "reduce",
    "Switching power mode to Power saver saves it and enables reduced motion",
  );

  await openPage("general");
  check(
    document.documentElement.dataset.powerMotion === "reduce",
    "Power saver reduced motion stays active after leaving the Behavior page",
  );

  await openPage("behaviorPower");
  await act(async () => { button("智能")?.click(); });
  check(
    saved() === "smart" && document.documentElement.dataset.powerMotion === undefined,
    "Switching power mode back to Smart restores saved mode and clears reduced motion",
  );
}
