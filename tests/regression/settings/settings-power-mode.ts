import { act } from "react";
import type { SettingsCategory } from "../../../src/windows/settings/categories";
import { checkGameModeApps } from "./settings-game-apps";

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
    texts(".settings-tabs__tab") === "展开与收起|贴边隐藏" &&
      !texts(".settings-group__title").includes("页面切换") &&
      texts(".settings-cards__label") === "点击|鼠标悬停|悬停预览",
    "Behavior has two tabs; opening is chosen from three picture cards, and page keys are no longer repeated here",
  );
  const leaveSwitch = () => settingRow("鼠标移开后自动收起")?.querySelector<HTMLInputElement>("input");
  check(leaveSwitch()?.checked === false && !settingRow("鼠标移开后收起前等待"), "Click mode offers close-on-leave, off by default without the delay slider");
  await act(async () => { leaveSwitch()!.click(); });
  check(
    leaveSwitch()?.checked === true &&
      Boolean(settingRow("鼠标移开后收起前等待")) &&
      (JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as { clickCollapseOnLeave?: boolean }).clickCollapseOnLeave === true,
    "Turning close-on-leave on saves it and shows the collapse delay slider",
  );
  await act(async () => { leaveSwitch()!.click(); });

  const rememberPageSwitch = () => settingRow("记住上次退出时的面板页面")?.querySelector<HTMLInputElement>("input");
  check(rememberPageSwitch()?.checked === false, "Remember last panel page starts off by default");
  await act(async () => { rememberPageSwitch()!.click(); });
  check(
    rememberPageSwitch()?.checked === true &&
      (JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as { rememberLastPage?: boolean }).rememberLastPage === true,
    "Turning remember last panel page on saves it",
  );
  await act(async () => { rememberPageSwitch()!.click(); });

  await act(async () => {
    [...document.querySelectorAll<HTMLButtonElement>(".settings-link-button")].find((link) => link.textContent === "去设置")?.click();
  });
  check(
    element(".settings-tabs__tab--active").dataset.tab === "shortcutsIsland" &&
      texts(".settings-group__title").includes("页面切换") &&
      texts(".shortcut-record-button .shortcut-keys__cap").startsWith("Alt|1–9"),
    "Its link opens Shortcuts > On the island: page keys on top as key caps",
  );

  await openPage("behavior");
  await checkGameModeApps(check);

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

  await openPage("behavior");
  await act(async () => { button("智能")?.click(); });
  check(
    saved() === "smart" && document.documentElement.dataset.powerMotion === undefined,
    "Switching power mode back to Smart restores saved mode and clears reduced motion",
  );
}
