import { act } from "react";
import { until } from "../shared/pollUntil";

const GROUP = "给 AI 工具用（MCP）";

export async function checkMcpSetup(check: (condition: unknown, message: string) => void, commands: string[]) {
  const group = () =>
    [...document.querySelectorAll<HTMLElement>(".editor-panel .settings-group")].find(
      (item) => item.querySelector(".settings-group__title")?.textContent === GROUP,
    );
  const row = (name: string) =>
    [...(group()?.querySelectorAll<HTMLElement>(".settings-row") ?? [])].find((item) => item.querySelector(".settings-row__title")?.textContent === name);
  const buttons = (name: string) => [...(row(name)?.querySelectorAll<HTMLButtonElement>("button") ?? [])];
  const labels = (name: string) => buttons(name).map((button) => button.textContent).join("|");

  await until(() => row("Cursor"));
  check(
    Boolean(group()?.textContent?.includes("bin\\fuyu.exe")) && labels("Claude Code") === "移除" && labels("Codex") === "移除|更新" && labels("Cursor") === "添加",
    "The MCP group shows the fuyu command and one row per agent: set up offers Remove, pointing elsewhere offers Update, missing offers Add",
  );
  await act(async () => {
    buttons("Cursor").find((button) => button.textContent === "添加")?.click();
  });
  await until(() => labels("Cursor") === "移除");
  check(commands.includes("install_mcp_client") && labels("Cursor") === "移除", "Adding Cursor writes its MCP config through Rust and the row turns into Remove");
}
