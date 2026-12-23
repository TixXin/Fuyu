import { act, useLayoutEffect } from "react";
import { createRoot } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import { useAgentPushSettings } from "../../../src/desktop/ui/features/agent-status/push/useAgentPushSettings";
import { useScreenshotSettings } from "../../../src/desktop/ui/features/screenshot/useScreenshotSettings";
import { useTranslationSettings } from "../../../src/desktop/ui/lib/ai-services/useTranslationSettings";
import { useIslandSettings } from "../../../src/desktop/ui/lib/settings/useIslandSettings";

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });

const LATE = {
  "fuyu-settings": { notFullscreenApps: [{ process: "tool.exe", name: "Tool" }] },
  "fuyu-agent-push": { enabled: true, titleOnly: true },
  "fuyu-screenshot-settings": { historyDays: 0, version: 2 },
  "fuyu-translation-settings": { provider: "ecdict" },
};
const FIELDS = { "fuyu-settings": "notFullscreenApps", "fuyu-agent-push": "titleOnly", "fuyu-screenshot-settings": "historyDays", "fuyu-translation-settings": "provider" } as const;
type Key = keyof typeof LATE;
const KEYS = Object.keys(LATE) as Key[];

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};

let shown = {} as Record<Key, unknown>;
let pick: () => void = () => {};

function Page() {
  const [island] = useIslandSettings();
  const [push, setPush] = useAgentPushSettings();
  const [screenshot] = useScreenshotSettings();
  const [translation] = useTranslationSettings();
  shown = { "fuyu-settings": island, "fuyu-agent-push": push, "fuyu-screenshot-settings": screenshot, "fuyu-translation-settings": translation };
  pick = () => setPush({ ...push, titleOnly: false });
  useLayoutEffect(() => {
    for (const key of KEYS) localStorage.setItem(key, JSON.stringify(LATE[key]));
  }, []);
  return null;
}

const field = (value: unknown, key: Key) => JSON.stringify((value as Record<string, unknown>)[FIELDS[key]]);
const stored = (key: Key) => JSON.parse(localStorage.getItem(key) ?? "{}") as unknown;

try {
  localStorage.clear();
  localStorage.setItem("fuyu-settings", JSON.stringify({ musicWheelReverse: true }));
  localStorage.setItem("fuyu-agent-push", JSON.stringify({ enabled: true }));
  localStorage.setItem("fuyu-screenshot-settings", JSON.stringify({ historyDays: 7, version: 2 }));
  localStorage.setItem("fuyu-translation-settings", JSON.stringify({ provider: "deepseek" }));
  const root = createRoot(document.getElementById("root")!);
  await act(async () => root.render(<Page />));
  for (const key of KEYS) {
    check(field(stored(key), key) === field(LATE[key], key), `${key}: what arrived between showing the page and its first save is still stored`);
    check(field(shown[key], key) === field(LATE[key], key), `${key}: the page shows it`);
  }
  await act(async () => pick());
  check(field(stored("fuyu-agent-push"), "fuyu-agent-push") === "false", "A change made afterwards is saved");
  await act(async () => root.unmount());
  results.textContent = messages.join("\n");
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  results.textContent = [...messages, `FAIL ${error instanceof Error ? error.message : String(error)}`].join("\n");
  document.documentElement.dataset.testResult = "failed";
}
