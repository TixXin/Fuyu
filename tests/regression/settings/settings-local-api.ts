import { act } from "react";
import { until } from "../shared/pollUntil";
import { mockBuiltinPlugins } from "../shared/settingsMocks";

const SENDERS_KEY = "fuyu-plugin-notice-senders";
const MUTES_KEY = "fuyu-plugin-notice-mutes";

export async function checkLocalApiNotify(check: (condition: unknown, message: string) => void) {
  const row = (title: string) =>
    [...document.querySelectorAll<HTMLElement>(".editor-panel .settings-row")].find(
      (item) => item.querySelector(".settings-row__title")?.textContent === title,
    );
  const capability = (title: string) =>
    [...document.querySelectorAll<HTMLElement>(".editor-panel .settings-capability-card")].find(
      (item) => item.querySelector(".settings-capability-card__title")?.textContent === title,
    );
  const toggle = (title: string) => row(title)?.querySelector<HTMLInputElement>("input[role='switch']");
  const groups = () => [...document.querySelectorAll(".editor-panel .settings-group__title")].map((title) => title.textContent).join("|");
  const example = () => document.querySelector(".local-api-example__code")?.textContent ?? "";
  const stored = (key: string) => JSON.parse(localStorage.getItem(key) ?? "[]") as string[];
  await until(() => groups().includes("插件提供的工具"));
  const announce = async (key: string) => {
    await act(async () => {
      window.dispatchEvent(new StorageEvent("storage", { key }));
    });
  };

  check(
    toggle("允许弹消息")?.checked === false && (capability("弹消息")?.textContent ?? "").includes("/v1/notify") && (capability("弹消息")?.textContent ?? "").includes("要先打开「允许弹消息」"),
    "Messages are off by default: its own switch next to Allow changes, and the card for /v1/notify says to turn it on",
  );
  await act(async () => {
    toggle("允许弹消息")?.click();
  });
  check(
    toggle("允许弹消息")?.checked === true && toggle("允许修改待办、笔记和 Agent 状态")?.checked === false && (capability("弹消息")?.textContent ?? "").includes("可以弹消息"),
    "Turning messages on does not turn changes on, and the card says messages can be sent",
  );
  check(
    example().includes("http://127.0.0.1:39271/v1/notify") && example().includes('"source":"demo"') && example().includes("local-api.json"),
    "With messages allowed the example sends one instead of calling the health route",
  );

  check(groups() === "连接与凭据|权限|开放的能力|试一下|给 AI 工具用（MCP）|插件提供的工具", "No source list until something has sent a message");
  localStorage.setItem(SENDERS_KEY, JSON.stringify(["dev.example.todo-sync", "local-api/ci", "local-api/backup"]));
  await announce(SENDERS_KEY);
  const sources = () => [...document.querySelectorAll<HTMLElement>(".editor-panel .settings-group")]
    .find((group) => group.querySelector(".settings-group__title")?.textContent === "消息来源");
  const sourceTitles = () => [...(sources()?.querySelectorAll(".settings-row__title") ?? [])].map((title) => title.textContent).join("|");
  check(
    groups() === "连接与凭据|权限|开放的能力|消息来源|试一下|给 AI 工具用（MCP）|插件提供的工具" && sourceTitles() === "backup|ci",
    "Sources that sent a message through the local API are listed by name, without the plugins that sent notices",
  );
  await act(async () => {
    toggle("ci")?.click();
  });
  check(
    stored(MUTES_KEY).join() === "local-api/ci" && toggle("ci")?.checked === false && toggle("backup")?.checked === true && (row("ci")?.textContent ?? "").includes("已静音"),
    "Switching one source off mutes only that source, under its local-api/ id",
  );
  await act(async () => {
    toggle("ci")?.click();
  });
  check(stored(MUTES_KEY).length === 0 && toggle("ci")?.checked === true, "Switching it back on removes the mute");

  localStorage.removeItem(SENDERS_KEY);
  localStorage.removeItem(MUTES_KEY);
  await announce(SENDERS_KEY);
  await act(async () => {
    toggle("允许弹消息")?.click();
  });
  check(toggle("允许弹消息")?.checked === false && example().includes("/v1/health") && groups() === "连接与凭据|权限|开放的能力|试一下|给 AI 工具用（MCP）|插件提供的工具", "Turning messages off again brings the health example back");

  check(
    toggle("允许实时活动")?.checked === false && (capability("实时活动")?.textContent ?? "").includes("/v1/activities") && (capability("实时活动")?.textContent ?? "").includes("要先打开「允许实时活动」"),
    "Live activities are off by default with their own switch, and their card says to turn it on",
  );
  await act(async () => {
    toggle("允许实时活动")?.click();
  });
  check(
    toggle("允许实时活动")?.checked === true && toggle("允许弹消息")?.checked === false && (capability("实时活动")?.textContent ?? "").includes("可以显示活动"),
    "Turning live activities on leaves messages off, and the card says activities can be shown",
  );
  check(
    example().includes("http://127.0.0.1:39271/v1/activities/demo") && example().includes("/v1/activities/demo/wait"),
    "With live activities allowed the example puts one on the island and waits for its button",
  );
  await act(async () => {
    toggle("允许实时活动")?.click();
  });
  check(toggle("允许实时活动")?.checked === false && example().includes("/v1/health"), "Turning live activities off again brings the health example back");

  const toolsOff = () => mockBuiltinPlugins().find((plugin) => plugin.id === "local-api")?.config.toolsOff;
  const tool = "天气预报 · 天气";
  check(toggle(tool)?.checked === true && (row(tool)?.textContent ?? "").includes("fuyu_weather__forecast"), "A running plugin's MCP tool is listed with the name agents see, switched on by default");
  await act(async () => {
    toggle(tool)?.click();
  });
  check(toggle(tool)?.checked === false && toolsOff() === '["@fuyu/weather/forecast"]', "Switching a plugin tool off stores it in the local API's toolsOff list");
  await act(async () => {
    toggle(tool)?.click();
  });
  check(toggle(tool)?.checked === true && toolsOff() === null, "Switching it back on clears the setting instead of keeping an empty list");

  const toolsOn = () => mockBuiltinPlugins().find((plugin) => plugin.id === "local-api")?.config.toolsOn;
  const others = "跑一下 · 小工具";
  check(toggle(others)?.checked === false && !toolsOn(), "A tool from a plugin that is not official starts off");
  check((row(others)?.textContent ?? "").includes("第三方插件") && (row(others)?.textContent ?? "").includes("@ann/tools") && (row(tool)?.textContent ?? "").includes("官方插件"), "Each tool says which plugin it is from and whether that plugin is official");
  await act(async () => {
    toggle(others)?.click();
  });
  check(toggle(others)?.checked === true && toolsOn() === '["@ann/tools/run"]', "Switching it on stores it in the toolsOn list");
  await act(async () => {
    toggle(others)?.click();
  });
  check(toggle(others)?.checked === false && toolsOn() === null, "and switching it off clears that list");

  const resetRow = () => row("重新生成令牌");
  const confirmReset = async (label: string) => {
    await act(async () => {
      [...document.querySelectorAll<HTMLButtonElement>(".editor-panel button")].find((button) => button.textContent?.trim() === label)?.click();
    });
  };
  check(resetRow() && !resetRow()?.querySelector("[data-outdated-copy]"), "Nothing about the copy for older tools before the token is regenerated");
  await confirmReset("重新生成");
  await confirmReset("确认换新");
  await until(() => Boolean(resetRow()?.querySelector("[data-outdated-copy]")));
  check(
    (resetRow()?.textContent ?? "").includes("AppData\\Roaming\\com.tixxin.fuyu\\local-api.json"),
    "When the copy for older tools keeps the old token, the row says which file it is",
  );
  const panel = resetRow()!.closest<HTMLElement>(".settings-group")!;
  panel.style.width = "300px";
  const note = resetRow()!.querySelector<HTMLElement>(".settings-row__text")!;
  check(
    note.scrollWidth <= note.clientWidth + 1 && resetRow()!.scrollWidth <= resetRow()!.clientWidth + 1,
    `The path wraps in a narrow window instead of spilling out (${note.scrollWidth} in ${note.clientWidth})`,
  );
  panel.style.width = "";
}
