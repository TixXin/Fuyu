import { act } from "react";
import { until } from "../shared/pollUntil";
import { commands } from "../shared/settingsMocks";

export async function checkClipboardStorage(check: (condition: unknown, message: string) => void) {
  const row = () =>
    [...document.querySelectorAll<HTMLElement>(".editor-panel .settings-row")].find(
      (item) => item.querySelector(".settings-row__title")?.textContent === "历史存储方式",
    );
  const options = () => [...(row()?.querySelectorAll<HTMLButtonElement>(".settings-choice__option") ?? [])];
  const active = () => options().find((option) => option.getAttribute("aria-pressed") === "true")?.textContent;
  const pick = (label: string) => act(async () => { options().find((option) => option.textContent === label)!.click(); });
  const bar = () => document.querySelector<HTMLElement>(".editor-panel .settings-confirm-bar");
  const barButton = (label: string) => [...(bar()?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((button) => button.textContent === label);
  const saves = () => commands.filter((command) => command === "set_clipboard_history_settings").length;

  const details = [...document.querySelectorAll<HTMLDetailsElement>(".editor-panel details.settings-advanced")].find((item) =>
    item.querySelector(".settings-advanced__toggle")?.textContent?.includes("历史存储方式"),
  );
  check(details, "Clipboard history > Import and export says in its summary that the history storage is inside");
  await act(async () => { details!.open = true; });
  await until(() => active() === "JSON 文件");
  check(options().map((option) => option.textContent).join("|") === "JSON 文件|数据库（新）" && active() === "JSON 文件" && row()?.textContent?.includes("还在测试"),
    "History storage offers JSON file (the default) and Database marked new and still being tested");

  const before = saves();
  await pick("数据库（新）");
  await until(() => active() === "数据库（新）");
  check(!bar() && saves() === before + 1, "Picking the database saves storage: sqlite at once, with no confirmation");

  await pick("JSON 文件");
  check(bar()?.textContent?.includes("clipboard-history.json") && bar()?.textContent?.includes("删掉数据库") && saves() === before + 1 && active() === "数据库（新）",
    "Going back to the JSON file first asks for confirmation, saying the history is written to clipboard-history.json and the database is deleted; nothing is saved yet");
  await act(async () => { barButton("取消")!.click(); });
  check(!bar() && saves() === before + 1 && active() === "数据库（新）", "Cancelling keeps the database");

  await pick("JSON 文件");
  await act(async () => { barButton("切回 JSON")!.click(); });
  await until(() => active() === "JSON 文件");
  check(!bar() && saves() === before + 2, "Confirming saves storage: json once");
}
