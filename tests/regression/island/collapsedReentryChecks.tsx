import { act, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { CollapsedMessageContent } from "../../../src/desktop/ui/features/messages/CollapsedMessageContent";
import type { MessagePreview } from "../../../src/desktop/ui/features/messages/messagePreview";
import { useSettledLineEntrance } from "../../../src/desktop/ui/windows/island/useSettledLineEntrance";

type CheckEnv = {
  check: (condition: unknown, label: string) => void;
  waitFor: (condition: () => boolean, label: string, timeout?: number) => Promise<void>;
};

const WEATHER: MessagePreview = { source: "plugin", title: "天气", body: "两小时后有雨，出门带伞", receivedAt: 1_766_000_000_000 };

let setPreview: (preview: MessagePreview | null) => void = () => {};
let setLine: (line: { key: string; text: string }) => void = () => {};

function Flapping() {
  const [preview, update] = useState<MessagePreview | null>(null);
  setPreview = update;
  return <CollapsedMessageContent preview={preview} enabled><span className="island__active-task">剩余1个待办</span></CollapsedMessageContent>;
}

function Lines() {
  const [line, update] = useState({ key: "a", text: "https://hub.example.com/activate" });
  setLine = update;
  const ref = useRef<HTMLDivElement>(null);
  useSettledLineEntrance(ref);
  return <div ref={ref} className="island__collapsed"><span className="island__active-task" key={line.key}>{line.text}</span></div>;
}

export async function runReentryChecks({ check, waitFor }: CheckEnv) {
  const host = document.createElement("div");
  host.style.cssText = "position: relative; width: 280px; height: 38px;";
  document.body.append(host);
  const root = createRoot(host);
  const starts: string[] = [];
  const onStart = (event: AnimationEvent) => starts.push(event.animationName);
  host.addEventListener("animationstart", onStart);
  try {
    await act(async () => root.render(<><Flapping /><Lines /></>));
    await act(async () => setPreview(WEATHER));
    await waitFor(() => host.querySelectorAll(".island__summary-layer").length === 1 && !host.querySelector(".island__summary-row--animated"), "天气通知入场结束");
    await act(async () => setPreview(null));
    await waitFor(() => host.querySelectorAll(".island__summary-layer").length === 1 && !host.querySelector(".island__summary-row--animated"), "通知结束、待办回来");
    starts.length = 0;
    for (let round = 0; round < 3; round += 1) {
      await act(async () => setPreview({ ...WEATHER }));
      await act(async () => setPreview(null));
    }
    await act(async () => setPreview({ ...WEATHER }));
    await act(async () => { await new Promise((resolve) => setTimeout(resolve, 120)); });
    const replays = starts.filter((name) => name === "islandMessageTextEnter" || name === "islandSummaryEnter" || name === "islandSummaryExit");
    check(replays.length === 0 && host.querySelectorAll(".island__summary-layer").length === 1 && host.textContent?.includes("出门带伞"),
      `同一条通知瞬间消失又回来三次，不重放入场和交叉淡出（${replays.join(",") || "无"}）`);
    await act(async () => setPreview({ ...WEATHER, receivedAt: WEATHER.receivedAt + 1 }));
    check(host.querySelector(".island__summary-row--animated.island-message-preview"), "换成一条新通知时照常入场");

    const task = () => host.querySelector<HTMLElement>(".island__collapsed .island__active-task")!;
    check(getComputedStyle(task()).animationName === "taskFlowIn" && !task().hasAttribute("data-line-settled"), "收起条文字第一次出现时淡入");
    await act(async () => setLine({ key: "b", text: "https://hub.example.com/activate" }));
    check(getComputedStyle(task()).animationName === "none", "同一段文字因为重挂载再出现时直接显示，不再淡入");
    await act(async () => setLine({ key: "c", text: "写周报" }));
    check(getComputedStyle(task()).animationName === "taskFlowIn", "换成另一段文字时照常淡入");
  } finally {
    host.removeEventListener("animationstart", onStart);
    await act(async () => root.unmount());
    host.remove();
  }
}
