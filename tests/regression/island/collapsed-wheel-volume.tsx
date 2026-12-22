import { useRef } from "react";
import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import { WHEEL_GESTURE_THROTTLE_MS } from "../../../src/desktop/ui/lib/collapsed-gestures/dispatch";
import { DEFAULT_COLLAPSED_GESTURES } from "../../../src/desktop/ui/lib/collapsed-gestures/types";
import { COLLAPSED_GESTURES_KEY } from "../../../src/desktop/ui/lib/collapsed-gestures/storage";

const host = document.getElementById("widget")!;
const results = document.getElementById("results")!;
const messages: string[] = [];
const sent: unknown[] = [];
let volume: number | null = 0.5;

function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

mockIPC((command, args) => {
  if (command === "get_system_levels") return { volume, muted: false, brightness: null, brightnessSettable: false };
  if (command === "set_system_volume") {
    sent.push(args);
    volume = (args as { level: number }).level;
  }
  return null;
}, { shouldMockEvents: true });

localStorage.setItem(COLLAPSED_GESTURES_KEY, JSON.stringify({ ...DEFAULT_COLLAPSED_GESTURES, wheelUp: "volume-up", wheelDown: "volume-down" }));
const { useCollapsedBarGestures } = await import("../../../src/desktop/ui/windows/island/useCollapsedBarGestures");

function Bar() {
  const barRef = useRef<HTMLDivElement | null>(null);
  useCollapsedBarGestures({ barRef, active: true, homePage: "home", onOpenPage: () => undefined });
  return <div ref={barRef} id="bar" style={{ width: 200, height: 32 }} />;
}

async function wheel(from: number | null, deltaY: number) {
  volume = from;
  sent.length = 0;
  await wait(WHEEL_GESTURE_THROTTLE_MS + 30);
  document.getElementById("bar")!.dispatchEvent(new WheelEvent("wheel", { bubbles: true, cancelable: true, deltaY }));
  const deadline = performance.now() + 500;
  while (sent.length === 0 && performance.now() < deadline) await wait(10);
  return JSON.stringify(sent);
}

try {
  const root = createRoot(host);
  flushSync(() => root.render(<Bar />));
  const steps: [string, number | null, number, unknown[]][] = [
    ["50% 往上滚一格是 55%", 0.5, -40, [{ level: 0.55 }]],
    ["50% 往下滚一格是 45%", 0.5, 40, [{ level: 0.45 }]],
    ["10% 往上滚一格是 15%，没有小数误差", 0.1, -40, [{ level: 0.15 }]],
    ["98% 往上滚停在 100%", 0.98, -40, [{ level: 1 }]],
    ["100% 往上滚仍发 100%", 1, -40, [{ level: 1 }]],
    ["3% 往下滚停在 0%", 0.03, 40, [{ level: 0 }]],
    ["读不到音量时不动", null, -40, []],
  ];
  for (const [label, from, deltaY, expected] of steps) {
    const got = await wheel(from, deltaY);
    check(got === JSON.stringify(expected), `${label}（实际 ${got}）`);
  }
  root.unmount();
  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${error instanceof Error ? error.message : String(error)}`;
  results.dataset.result = "failed";
  console.error(error);
}
