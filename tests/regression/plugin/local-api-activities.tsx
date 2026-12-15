import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/windows/island/IslandCollapsedBar.css";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { ActivityLine } from "../../../src/desktop/ui/features/plugin-kernel/activities/ActivityLine";
import { ActivityNotice, ActivityNoticeActions } from "../../../src/desktop/ui/features/plugin-kernel/activities/ActivityNotice";
import { lineActivity, noticeActivity } from "../../../src/desktop/ui/features/plugin-kernel/activities/activityModel";
import { useLocalApiActivities } from "../../../src/desktop/ui/features/plugin-kernel/activities/useLocalApiActivities";
import { windowSlots } from "../../../src/desktop/ui/features/plugin-kernel/slots";
import "../../../src/desktop/ui/features/plugin-kernel/plugin/island";
import "../../../src/desktop/ui/features/plugin-kernel/plugin/line";
import "../../../src/desktop/ui/features/plugin-kernel/plugin/runners";
import "../../../src/desktop/ui/features/screenshot/ScreenshotNotice.css";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });

window.localStorage.setItem("fuyu-plugin-notice-mutes", JSON.stringify(["local-api/muted"]));
window.localStorage.removeItem("fuyu-plugin-notice-senders");

const item = (id: string, extra: Record<string, unknown> = {}) => ({
  id, source: "ci", sender: "local-api/ci", name: "CI", title: `构建 ${id}`, body: null, progress: null,
  state: "running", icon: "build", buttons: [], updatedAt: 1, ...extra,
});
const RETRY = [{ id: "retry", label: "重试" }, { id: "skip", label: "跳过" }];
const LONG = "这个按钮的文字实在太长了放不下";
const LABELS = [{ id: "log", label: "看日志" }, { id: "six", label: "六个字的按钮" }, { id: "long", label: LONG }];
const calls: { command: string; payload: unknown }[] = [];
mockIPC((command, payload) => {
  calls.push({ command, payload });
  if (command === "get_local_api_activities") {
    return { activities: [item("main", { progress: 0.4, buttons: RETRY, updatedAt: 5 }), item("noise", { sender: "local-api/muted", source: "muted", state: "waiting", updatedAt: 9 })] };
  }
  if (command === "press_local_api_activity" && (payload as { id: string }).id === "gone") throw new Error("This activity is no longer on the island.");
  return null;
}, { shouldMockEvents: true });
mockWindows("main");

function Harness() {
  const state = useLocalApiActivities();
  const line = lineActivity(state.activities);
  const notice = noticeActivity(state.activities);
  return (
    <div style={{ display: "grid", gap: 8, width: 380, background: "var(--island-background-color, #000)", padding: 10, borderRadius: 19 }}>
      <div className="harness-line" style={{ display: "flex", height: 24 }}>{line && <ActivityLine activity={line} others={state.activities.length - 1} />}</div>
      <div className="harness-notice" style={{ display: "flex", alignItems: "center", gap: 8, height: 38 }}>
        {notice && <><ActivityNotice activity={notice} /><ActivityNoticeActions activity={notice} state={state} /></>}
      </div>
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
const lineText = () => document.querySelector(".harness-line")?.textContent ?? "";
const noticeText = () => document.querySelector(".harness-notice")?.textContent ?? "";
const button = (label: string) => [...document.querySelectorAll<HTMLButtonElement>(".harness-notice button")].find((node) => node.textContent === label) ?? null;
const click = (label: string) => act(async () => { button(label)!.click(); });
const fits = (label: string) => {
  const node = button(label);
  return node !== null && node.scrollWidth <= node.clientWidth;
};
const ellipsized = (label: string) => {
  const node = button(label);
  if (!node) return false;
  const style = getComputedStyle(node);
  return node.getBoundingClientRect().width <= 96 && node.scrollWidth > node.clientWidth && style.textOverflow === "ellipsis" && !style.display.includes("grid");
};
const widths = () => [...document.querySelectorAll<HTMLButtonElement>(".harness-notice button")].map((node) => `${node.textContent} ${node.clientWidth}/${node.scrollWidth}`).join(", ");
const send = (activities: unknown[]) => act(async () => { await emit("local-api-activities", { activities }); });
const barClipped = () => {
  const bar = document.querySelector(".harness-line .local-api-activity-line__bar");
  if (!bar) return "no bar";
  const box = bar.getBoundingClientRect();
  for (let node = bar.parentElement; node && node !== document.body; node = node.parentElement) {
    if (getComputedStyle(node).overflowY === "visible") continue;
    const clip = node.getBoundingClientRect();
    if (box.top < clip.top || box.bottom > clip.bottom) return `cut by .${node.className.split(" ")[0]}`;
  }
  return "";
};
const last = (command: string) => [...calls].reverse().find((call) => call.command === command);

async function runChecks() {
  try {
    for (let tries = 0; tries < 50 && !lineText(); tries += 1) await wait(20);
    check(lineText().includes("构建 main") && lineText().includes("40%"), `Activities already on the island when it loads show on the line with their percent (${lineText()})`);
    check(!barClipped(), `The thin progress bar under the line is not cut off by the line itself (${barClipped()})`);
    check(!lineText().includes("构建 noise") && !noticeText().includes("noise"), "A muted source is accepted but not shown");
    check(JSON.parse(window.localStorage.getItem("fuyu-plugin-notice-senders") ?? "[]").includes("local-api/muted"), "…and still listed as a sender so it can be unmuted");
    check(noticeText().includes("CI") && button("重试") && button("跳过"), `An unfinished activity with buttons raises a notice with them (${noticeText()})`);

    await click("重试");
    check(JSON.stringify(last("press_local_api_activity")?.payload) === JSON.stringify({ sender: "local-api/ci", id: "main", button: "retry" }), "Pressing a button sends the sender, activity and button id to the native side");
    check(noticeText().includes("已发送") && !button("重试"), "…and the buttons turn into “Sent”");

    await send([item("main", { progress: 0.8, buttons: RETRY, updatedAt: 6 })]);
    check(button("重试") && lineText().includes("80%"), `The next update brings the buttons back and moves the progress (${lineText()})`);

    await send([item("gone", { buttons: RETRY, updatedAt: 7 })]);
    await click("跳过");
    await wait(20);
    check(noticeText().includes("没送到"), `A press the native side refuses says it was not delivered (${noticeText()})`);

    await send([item("wait", { state: "waiting", updatedAt: 8 }), item("other", { updatedAt: 9 })]);
    check(lineText().includes("构建 wait") && lineText().includes("等你处理") && lineText().includes("还有 1 项"), `Waiting goes before running on the line, with the count of the rest (${lineText()})`);
    check(noticeText().includes("构建 wait"), "…and a waiting activity raises a notice even without buttons");

    await send([item("main", { state: "success", progress: 1, buttons: RETRY, updatedAt: 10 })]);
    check(lineText().includes("100%") && !noticeText(), `A finished activity stays on the line but drops its notice and buttons (${noticeText()})`);

    await send([item("labels", { buttons: LABELS, updatedAt: 11 })]);
    check(fits("看日志") && fits("六个字的按钮"), `Buttons of up to six characters show in full, even with the screenshot notice styles loaded after them (${widths()})`);
    check(ellipsized(LONG), `A longer button label stops at 96px with an ellipsis (${widths()})`);

    await send([]);
    check(!lineText() && !noticeText(), "When the list is empty nothing is shown");

    const registry = windowSlots("island");
    registry.setDisabledOwners(["local-api", "messages"]);
    const hasLine = registry.items("island.line/v1").some((entry) => entry.id === "local-api.activity");
    const hasNotice = registry.items("island.notice/v1").some((entry) => entry.id === "local-api.activity");
    const hasRunner = registry.items("island.runner/v1").some((entry) => entry.id === "local-api.activities");
    registry.setDisabledOwners([]);
    check(hasLine && hasNotice && hasRunner, "Activities line, notice and runner stay registered in plugin-kernel when local-api and messages are turned off");

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

void runChecks();
