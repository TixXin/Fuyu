import { act } from "react";
import type { SettingsCategory } from "../../../src/desktop/ui/windows/settings/categories";
import { claudeUsageState } from "../shared/claudeUsageMock";
import { until } from "../shared/pollUntil";
import { commands } from "../shared/settingsMocks";

export async function checkClaudeGap(check: (condition: unknown, message: string) => void, openPage: (page: SettingsCategory) => Promise<unknown>) {
  const gap = () => document.querySelector<HTMLElement>(".agent-stage__gap");
  const refreshes = () => commands.filter((command) => command === "refresh_claude_usage").length;
  const focus = () => act(async () => { window.dispatchEvent(new Event("focus")); });
  const before = refreshes();
  check(!gap(), "读得到 Claude 额度时不写原因");

  await openPage("overview");
  Object.assign(claudeUsageState, { hooks: "current", error: "noCredentials" });
  await openPage("agentRings");
  await until(() => gap()?.dataset.reason === "signIn");
  check(gap()?.querySelector("code")?.textContent === "claude auth login" && gap()?.textContent?.includes("桌面应用的登录不能共用"), `命令行没登录时写明原因和要运行的命令：${gap()?.textContent}`);
  check(gap()?.querySelector("button")?.textContent?.trim() === "复制命令", "命令旁边有复制按钮");
  const button = (label: string) => [...(gap()?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((node) => node.textContent?.trim() === label);
  check(refreshes() === before, "没登录时打开这一页只重读，不拉起 Claude Code");
  await act(async () => { button("重新检测")?.click(); });
  check(refreshes() === before + 1 && await until(() => button("重新检测")?.disabled === false), "点「重新检测」真的去查一次，查完按钮恢复可点");
  const stage = document.querySelector<HTMLElement>(".agent-stage")!;
  stage.style.width = "240px";
  const edge = stage.getBoundingClientRect().right + 1;
  check([...gap()!.querySelectorAll<HTMLElement>("*")].every((node) => node.getBoundingClientRect().right <= edge), "窄窗口里原因、命令和按钮都不溢出");
  stage.style.width = "";

  claudeUsageState.error = "network";
  await focus();
  await until(() => gap()?.dataset.reason === "offline");
  check(gap()?.textContent?.includes("连不上 Anthropic") && !gap()?.querySelector("code"), `断网和没登录分开写，不叫人去登录：${gap()?.textContent}`);

  claudeUsageState.error = null;
  await focus();
  await until(() => !gap());
  check(!gap(), "登录好、回到这个窗口后，提示自己消失");
  claudeUsageState.hooks = "notInstalled";
}
