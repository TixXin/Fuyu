import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { useIslandAgents } from "../../../src/desktop/ui/features/agent-status/useIslandAgents";
import { setBuiltinConfig } from "../../../src/desktop/ui/features/plugin-kernel/builtinSwitches";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settingsDefaults";
import type { SettingsCategory } from "../../../src/desktop/ui/windows/settings/categories";
import { claudeUsageState } from "../shared/claudeUsageMock";
import { until } from "../shared/pollUntil";
import { commands } from "../shared/settingsMocks";

const ISLAND_SETTINGS = { ...DEFAULT_SETTINGS, agentStatusEnabled: true, agentShowUsage: true, agentHiddenProviders: [] };

function IslandProbe({ agentPage }: { agentPage: boolean }) {
  useIslandAgents(ISLAND_SETTINGS, undefined, true, agentPage);
  return null;
}

export async function checkClaudeGap(check: (condition: unknown, message: string) => void, openPage: (page: SettingsCategory) => Promise<unknown>) {
  const gap = () => document.querySelector<HTMLElement>(".agent-stage__gap");
  const count = (name: string) => commands.filter((command) => command === name).length;
  const refreshes = () => count("refresh_claude_usage");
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
  claudeUsageState.wait = 42;
  await act(async () => { button("重新检测")?.click(); });
  check(await until(() => button("刚查过，42 秒后可再查")), `一分钟内再点，按钮上写明还要等多久：${gap()?.textContent}`);
  claudeUsageState.wait = null;
  const stage = document.querySelector<HTMLElement>(".agent-stage")!;
  stage.style.width = "240px";
  const edge = stage.getBoundingClientRect().right + 1;
  check([...gap()!.querySelectorAll<HTMLElement>("*")].every((node) => node.getBoundingClientRect().right <= edge), "窄窗口里原因、命令和按钮都不溢出");
  stage.style.width = "";

  claudeUsageState.error = "network";
  await focus();
  await until(() => gap()?.dataset.reason === "offline");
  check(gap()?.textContent?.includes("连不上 Anthropic") && !gap()?.querySelector("code"), `断网和没登录分开写，不叫人去登录：${gap()?.textContent}`);

  const asked = refreshes();
  let claudeReads = count("get_agent_usage");
  const codexReads = count("get_codex_usage");
  await focus();
  check(count("get_agent_usage") === claudeReads + 1 && count("get_codex_usage") === codexReads && refreshes() === asked, "回到窗口只重读 Claude 一家，不跳过退避去强查");
  await act(async () => { await setBuiltinConfig("claude-usage", "askWhenStale", false); });
  claudeReads = count("get_agent_usage");
  await focus();
  check(count("get_agent_usage") === claudeReads, "关掉「额度旧了时补查一次」后，回到窗口不再重读");
  await act(async () => { await setBuiltinConfig("claude-usage", "askWhenStale", null); });

  claudeUsageState.error = null;
  await focus();
  await until(() => !gap());
  check(!gap(), "登录好、回到这个窗口后，提示自己消失");
  claudeUsageState.hooks = "notInstalled";

  await openPage("overview");
  claudeUsageState.error = "network";
  const probe = createRoot(document.createElement("div"));
  const show = (agentPage: boolean) => act(async () => { probe.render(createElement(IslandProbe, { agentPage })); });
  const forced = refreshes();
  await show(false);
  claudeReads = count("get_agent_usage");
  await focus();
  check(count("get_agent_usage") === claudeReads, "岛展开在别的页时，回到窗口不重读 Claude");
  await show(true);
  check(count("get_agent_usage") === claudeReads + 1 && refreshes() === forced, "切到代理页才重读一次，也不强查");
  await act(async () => { probe.unmount(); });
  claudeUsageState.error = null;
  await openPage("agentRings");
}
