import { act, StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/windows/settings/SettingsWindow.css";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settingsDefaults";
import type { IslandSettings } from "../../../src/desktop/ui/lib/settings/types";
import { AgentKeepAwakeButton } from "../../../src/desktop/ui/features/agent-status/keep-awake/AgentKeepAwakeButton";
import { AgentKeepAwakeSettings } from "../../../src/desktop/ui/features/agent-status/AgentKeepAwakeSettings";
import { useAgentKeepAwakeSync, useKeepAwakeState } from "../../../src/desktop/ui/features/agent-status/keep-awake/useKeepAwake";
import type { KeepAwakeSnapshot } from "../../../src/desktop/ui/features/agent-status/keep-awake/api";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });

let backendState: KeepAwakeSnapshot = {
  active: false,
  agentActive: false,
  manualActive: false,
  keepDisplay: false,
  manualExpiresAt: null,
};
const calls: { command: string; payload: Record<string, unknown> }[] = [];

mockIPC((command, payload) => {
  const args = (payload ?? {}) as Record<string, unknown>;
  calls.push({ command, payload: args });
  if (command === "get_keep_awake_state") return backendState;
  if (command === "set_keep_awake_manual") {
    const enabled = args.enabled === true;
    const duration = typeof args.durationMinutes === "number" ? args.durationMinutes : null;
    backendState = {
      ...backendState,
      manualActive: enabled,
      manualExpiresAt: enabled && duration ? Date.now() + duration * 60_000 : null,
      active: backendState.agentActive || enabled,
    };
    return backendState;
  }
  if (command === "set_keep_awake_policy") {
    const agentActive = args.agentActive === true;
    const keepDisplay = args.keepDisplay === true;
    backendState = {
      ...backendState,
      agentActive,
      keepDisplay,
      active: agentActive || backendState.manualActive,
    };
    return backendState;
  }
  return null;
}, { shouldMockEvents: true });
mockWindows("main");

let setRunning: (running: boolean) => void;

function Harness() {
  const [settings, setSettings] = useState<IslandSettings>(DEFAULT_SETTINGS);
  const [running, setRunningState] = useState(false);
  setRunning = setRunningState;
  const { snapshot, now, setManual } = useKeepAwakeState();
  useAgentKeepAwakeSync(settings.agentKeepAwake && running, settings.agentKeepAwakeDisplay);

  return (
    <div style={{ display: "grid", gap: 16, padding: 20, maxWidth: 640 }}>
      <div style={{ display: "flex", justifyContent: "flex-end" }}>
        <AgentKeepAwakeButton
          snapshot={snapshot}
          now={now}
          autoEnabled={settings.agentKeepAwake}
          keepDisplay={settings.agentKeepAwakeDisplay}
          onManualChange={setManual}
          onToggleAuto={(agentKeepAwake) => setSettings((current) => ({ ...current, agentKeepAwake }))}
          onToggleDisplay={(agentKeepAwakeDisplay) => setSettings((current) => ({ ...current, agentKeepAwakeDisplay }))}
        />
      </div>
      <AgentKeepAwakeSettings settings={settings} onSettingsChange={setSettings} />
    </div>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <I18nProvider>
      <Harness />
    </I18nProvider>
  </StrictMode>,
);

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const wait = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const trigger = () => document.querySelector<HTMLButtonElement>(".agent-keep-awake > button")!;
const menu = () => document.querySelector<HTMLElement>(".agent-keep-awake__menu");
const lastCall = (command: string) => [...calls].reverse().find((entry) => entry.command === command);

async function runChecks() {
  try {
    await wait(30);
    check(trigger().getAttribute("aria-pressed") === "false", "初始状态防休眠未开启");
    await act(async () => { trigger().click(); });
    check(Boolean(menu()), "点击顶部防休眠按钮打开弹窗");
    const status = () => menu()!.querySelector(".agent-keep-awake__status-text")!.textContent;
    check(status() === "未开启防休眠", "弹窗初始显示未开启防休眠");

    const preset30 = [...menu()!.querySelectorAll<HTMLButtonElement>(".agent-keep-awake__option")]
      .find((button) => button.textContent === "30 分钟")!;
    await act(async () => { preset30.click(); });
    await wait(20);
    check(
      lastCall("set_keep_awake_manual")?.payload.enabled === true
        && lastCall("set_keep_awake_manual")?.payload.durationMinutes === 30,
      "点 30 分钟发起限时防休眠命令",
    );
    check(trigger().getAttribute("aria-pressed") === "true" && status()?.includes("30 分钟"), "手动限时防休眠激活并显示剩余时间");

    const switches = [...menu()!.querySelectorAll<HTMLButtonElement>('[role="switch"]')];
    check(switches[0].getAttribute("aria-checked") === "true", "默认开启有代理运行时自动防休眠");
    await act(async () => { setRunning(true); });
    await wait(20);
    check(lastCall("set_keep_awake_policy")?.payload.agentActive === true, "开启自动防休眠且有 Agent 运行时同步 agentActive=true");

    await act(async () => { switches[0].click(); });
    await wait(20);
    check(lastCall("set_keep_awake_policy")?.payload.agentActive === false, "关闭自动防休眠后同步 agentActive=false");

    await act(async () => { switches[0].click(); });
    await wait(20);
    check(lastCall("set_keep_awake_policy")?.payload.agentActive === true, "重新开启自动防休眠后恢复 agentActive=true");

    await act(async () => { switches[1].click(); });
    await wait(20);
    check(lastCall("set_keep_awake_policy")?.payload.keepDisplay === true, "开启同时保持屏幕常亮后同步 keepDisplay=true");

    await act(async () => {
      await emit("keep-awake-changed", {
        active: true,
        agentActive: true,
        manualActive: false,
        keepDisplay: true,
        manualExpiresAt: null,
      });
    });
    check(status() === "Agent 活跃自动防休眠中", "手动锁到期后若 Agent 仍活跃保持自动防休眠状态");

    await act(async () => { setRunning(false); });
    await act(async () => {
      await emit("keep-awake-changed", {
        active: false,
        agentActive: false,
        manualActive: false,
        keepDisplay: true,
        manualExpiresAt: null,
      });
    });
    check(trigger().getAttribute("aria-pressed") === "false" && status() === "未开启防休眠", "Agent 空闲且无手动锁后恢复允许休眠");

    await act(async () => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" })); });
    check(!menu() && document.activeElement === trigger(), "按 Esc 关闭防休眠弹窗并还原焦点到按钮");

    const settingsIndefinite = [...document.querySelectorAll<HTMLButtonElement>(".settings-choice button")]
      .find((button) => button.textContent === "一直")!;
    await act(async () => { settingsIndefinite.click(); });
    await wait(20);
    check(
      lastCall("set_keep_awake_manual")?.payload.enabled === true
        && lastCall("set_keep_awake_manual")?.payload.durationMinutes === null,
      "设置页手动选择一直后发起持续防休眠",
    );

    const settingsOff = [...document.querySelectorAll<HTMLButtonElement>(".settings-choice button")]
      .find((button) => button.textContent === "关闭")!;
    await act(async () => { settingsOff.click(); });
    await wait(20);
    check(
      lastCall("set_keep_awake_manual")?.payload.enabled === false,
      "设置页点关闭后释放手动防休眠",
    );

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

void runChecks();
