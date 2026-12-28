import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { useWorkbuddyBalance } from "../../../src/desktop/ui/features/agent-status/credits/useWorkbuddyBalance";
import { useIslandAgents } from "../../../src/desktop/ui/features/agent-status/useIslandAgents";
import type { AgentUsages } from "../../../src/desktop/ui/features/agent-status/usage";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settingsDefaults";
import type { WorkbuddyBalance } from "../../../src/desktop/ui/lib/agent-usage/types";
import type { IslandSettings } from "../../../src/desktop/ui/lib/settings/types";
import { workbuddyState } from "../shared/claudeUsageMock";
import { until } from "../shared/pollUntil";
import { commands } from "../shared/settingsMocks";

type Probe = { agentPage: boolean; hidden?: boolean };

const SETTLED_MS = 700;
const settle = () => act(async () => { await new Promise((resolve) => setTimeout(resolve, SETTLED_MS)); });
type Internals = { __TAURI_INTERNALS__: { invoke: (command: string, args?: unknown, options?: unknown) => Promise<unknown> } };

const ANSWER: WorkbuddyBalance = { state: "ready", remaining: 3394.28, total: 4000, used: 605.72, unlimited: false, parts: null, plan: null, updatedAt: Date.now() };
let usages: AgentUsages | null = null;

function IslandProbe({ agentPage, hidden = false }: Probe) {
  const settings: IslandSettings = { ...DEFAULT_SETTINGS, agentStatusEnabled: true, agentShowUsage: true, agentHiddenProviders: [], agentUsageHidden: hidden ? ["workbuddy"] : [] };
  usages = useWorkbuddyBalance(useIslandAgents(settings, undefined, true, agentPage).agentUsages, settings, { mode: "expanded", page: agentPage ? "agents" : "todo", alertPopup: false });
  return null;
}

export async function checkWorkbuddyBalance(check: (condition: unknown, message: string) => void, settingRow: (title: string) => HTMLElement | undefined) {
  const asked = () => commands.filter((command) => command === "get_workbuddy_balance").length;
  const row = () => settingRow("显示 WorkBuddy 可用积分");
  const toggle = () => row()!.querySelector<HTMLInputElement>("input[type=checkbox], [role=switch]")!;
  const isOn = () => toggle().checked ?? toggle().getAttribute("aria-checked") === "true";
  check(row() && isOn(), "「显示 WorkBuddy 可用积分」默认开着");
  check(["连接密钥", "不读取你的登录令牌", "在这台电脑上存一份", "超过 24 小时不再用", "存的那份也删掉", "手机上加密存一份", "能读用量的也看得到", "不是 WorkBuddy 公开的接口", "可能失效", "不符合它的用户协议", "封号甚至注销账号", "立刻不再连接"].every((part) => row()?.textContent?.includes(part)), `风险直接写在开关下面，不藏在气泡里：${row()?.textContent}`);
  check(asked() === 0, "只看设置页不去问 WorkBuddy");

  const probe = createRoot(document.createElement("div"));
  const show = async (props: Probe) => {
    await act(async () => { probe.render(createElement(IslandProbe, props)); });
    await until(() => usages?.credits.workbuddy);
    await settle();
  };
  Object.assign(workbuddyState, { editions: ["ai"], answer: ANSWER });
  await show({ agentPage: true });
  check(asked() === 0, "只用过国际版时不问");
  await act(async () => { probe.render(null); });

  Object.assign(workbuddyState, { editions: ["cn"] });
  await show({ agentPage: false });
  check(asked() === 0, "岛展开在别的页时不问");
  await show({ agentPage: true, hidden: true });
  check(asked() === 0, "在额度里把 WorkBuddy 隐藏了就不问");
  await show({ agentPage: true });
  await until(() => usages?.credits.workbuddy?.balance);
  check(asked() === 1 && usages?.credits.workbuddy?.balance?.remaining === 3394.28, "打开 Agent 页才问一次，并显示可用积分");

  await act(async () => { toggle().click(); });
  await until(() => !isOn());
  check(!usages?.credits.workbuddy?.balance && usages?.credits.workbuddy?.credits, "关掉开关，可用积分马上消失，已用积分还在");
  await show({ agentPage: false });
  await show({ agentPage: true });
  check(asked() === 1, "关掉以后再打开 Agent 页也不问");
  await act(async () => { toggle().click(); });
  await until(isOn);
  check(await until(() => asked() === 2), "再打开开关，正开着的 Agent 页接着问");
  await act(async () => { probe.unmount(); });

  const internals = (window as unknown as Internals).__TAURI_INTERNALS__;
  const { invoke } = internals;
  internals.invoke = (command, args, options) => command === "set_builtin_plugin_config"
    ? Promise.reject({ code: "pluginsV3.builtinConfigSave", message: "refused", args: { id: "claude-usage" }, detail: "not a plain list" })
    : invoke(command, args, options);
  const alert = () => [...document.querySelectorAll<HTMLElement>(".workbuddy-balance__alert")][0]?.textContent ?? "";
  await act(async () => { toggle().click(); });
  check((await until(() => alert().includes("开关没有改成") && alert().includes("not a plain list"))) && isOn(), `存不进去时开关不动，下面写原因：${alert()}`);
  internals.invoke = invoke;
  await act(async () => { toggle().click(); });
  await until(() => !isOn());
  check(alert() === "", "再点一次存进去了，原因就收起");
  await act(async () => { toggle().click(); });
  await until(isOn);
  Object.assign(workbuddyState, { editions: undefined, answer: null });
}
