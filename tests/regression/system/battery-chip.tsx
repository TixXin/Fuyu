import { act } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { until } from "../shared/pollUntil";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
localStorage.clear();
const every = globalThis.setInterval.bind(globalThis);
const minutely: number[] = [];
globalThis.setInterval = ((run: () => void, ms = 0) => {
  if (ms < 30_000) return every(run, ms);
  minutely.push(ms);
  return every(run, 60);
}) as typeof globalThis.setInterval;

let level = 90;
mockIPC((command) => (command === "get_system_stats" ? { cpu: 0.1, memory: { used: 1, total: 2 }, network: { down: 1, up: 1 }, battery: { level, pluggedIn: false, charging: false } } : null), { shouldMockEvents: true });
const { setPanelAwake } = await import("../../../src/desktop/ui/components/island-widget/panelAwake");
const { BatteryChip } = await import("../../../src/desktop/ui/features/system-widgets/BatteryChip");

const results = document.getElementById("results")!;
const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const page = document.getElementById("page")!;
const chip = () => page.querySelector<HTMLElement>(".battery-chip");

try {
  setPanelAwake(false);
  const root = createRoot(page);
  await act(async () => { root.render(<I18nProvider><BatteryChip /></I18nProvider>); });
  check(await until(() => chip()?.textContent === "90%"), "岛收起时，收起条显示电量");
  level = 15;
  check(await until(() => chip()?.textContent === "15%"), "一直不展开岛，电量也会更新");
  check(chip()?.dataset.low === "true", "电量低时变色");
  check(minutely.length > 0 && minutely.every((ms) => ms >= 60_000), "收起时最多一分钟读一次");
  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
}
