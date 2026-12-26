import { act } from "react";
import type { SettingsCategory } from "../../../src/desktop/ui/windows/settings/categories";
import { until } from "../shared/pollUntil";
import { islandDock } from "../shared/settingsMocks";
import { openSettingsPageId } from "./settingsPageSteps";

const rows = () => [...document.querySelectorAll<HTMLElement>(".editor-panel .settings-row")];
const titleOf = (row: Element | undefined) => row?.querySelector(".settings-row__title")?.textContent;
const rowOf = (title: string) => rows().find((row) => titleOf(row) === title);
const noteOf = (title: string) => rowOf(title)?.querySelector(".settings-row__description")?.textContent;

export async function checkDockSettings(
  check: (condition: unknown, message: string) => void,
  openPage: (category: SettingsCategory) => Promise<void>,
) {
  await openPage("appearance");
  const link = rowOf("吸附到");
  check(link && !link.querySelector("[role='combobox'], select, .settings-select") && link.querySelector("button")?.textContent === "顶边 · 调整 ›", `Position and size keeps one line for Dock to, with a link instead of a second control: ${link?.textContent}`);
  await act(async () => { link!.querySelector("button")!.click(); });
  await until(() => openSettingsPageId() === "islandLayout" && rowOf("吸附到")?.classList.contains("settings-row--found"));
  const titles = rows().map(titleOf);
  check(titles.indexOf("吸附到") === titles.indexOf("岛的形态") + 1, `The link lands on Dock to, right below Island form: ${titles.slice(0, 4)}`);
  check(!noteOf("岛的形态") && !rowOf("任务栏上的外观"), "At the top edge nothing is marked as having no effect");

  islandDock.edge = "bottom";
  islandDock.taskbar = true;
  try {
    await openPage("appearance");
    await until(() => Boolean(noteOf("顶部距离")));
    check(["顶部距离", "收起的岛宽度", "收起的岛厚度"].every((title) => noteOf(title) === "在任务栏上不生效") && rowOf("吸附到")?.textContent?.includes("任务栏 · 调整"), "On the taskbar the sizes that do nothing say so");
    await openPage("islandLayout");
    await until(() => Boolean(rowOf("任务栏上的外观")));
    check(noteOf("岛的形态") === "在任务栏上不生效" && !noteOf("摘要文字对齐") && !noteOf("有摘要文字时，居中项目"), "On the taskbar only the form is marked; the text settings still work there");
  } finally {
    islandDock.edge = null;
    islandDock.taskbar = false;
  }
  await openPage("theme");
  await openPage("appearance");
}
