import { act } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { Cpu } from "lucide-react";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/base.css";
import { WidgetFrame } from "../../../src/desktop/ui/components/island-widget/WidgetFrame";
import { windowSlots } from "../../../src/desktop/ui/features/plugin-kernel/slots";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import type { CustomPanel } from "../../../src/desktop/ui/lib/settings/customPanels";
import { CustomPanelPage } from "../../../src/desktop/ui/windows/island/custom-panels/CustomPanelPage";
import { startPanelEditing } from "../../../src/desktop/ui/windows/island/custom-panels/panelEditing";
import { until } from "../shared/pollUntil";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
localStorage.clear();
localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
mockIPC(() => null, { shouldMockEvents: true });
mockWindows("main");

const Probe = () => (
  <WidgetFrame icon={Cpu} title="系统状态">
    <span className="island-widget__big">42%</span>
  </WidgetFrame>
);
windowSlots("island").add("island.widget/v1", { id: "probe", sizes: ["s"], label: "系统状态", component: Probe }, "@test/probe", { external: true });
windowSlots("island").add("island.widget/v1", { id: "other", sizes: ["s"], label: "电量", component: Probe }, "@test/other", { external: true });

const fixture = document.getElementById("fixture")!;
const results = document.getElementById("results")!;
const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}

const card = () => fixture.querySelector<HTMLElement>(".custom-panel__cell[data-widget='probe']")!;
const pointer = (type: string, clientX: number, clientY: number) =>
  new PointerEvent(type, { bubbles: true, button: 0, pointerId: 7, clientX, clientY });

async function open(mode: CustomPanel["mode"], zoom: number) {
  localStorage.setItem("fuyu-custom-panels", JSON.stringify({
    version: 1,
    panels: [{
      id: "fuyu", name: "", icon: "star", mode,
      items: [{ widget: "probe", size: "s", x: 0, y: 0, w: 15, h: 15 }, { widget: "other", size: "s", x: 32, y: 16, w: 15, h: 15 }],
    }],
  }));
  fixture.style.zoom = String(zoom);
  const root = createRoot(fixture);
  await act(async () => {
    root.render(<I18nProvider><CustomPanelPage panelId="fuyu" motion={false} /></I18nProvider>);
  });
  await act(async () => { startPanelEditing("fuyu"); });
  await until(() => Boolean(card()?.querySelector(".custom-panel__shield")));
  return root;
}

async function settled() {
  let last = "";
  let same = 0;
  await until(() => {
    const { left, top, width, height } = card().getBoundingClientRect();
    const now = [left, top, width, height].join();
    same = now === last && !card().dataset.settle && !card().dataset.dragging ? same + 1 : 0;
    last = now;
    return same >= 4;
  });
}

async function dragged(selector: string, dx: number, dy: number) {
  await settled();
  const handle = card().querySelector<HTMLElement>(selector)!;
  const before = card().getBoundingClientRect();
  const at = handle.getBoundingClientRect();
  const x = at.left + at.width / 2;
  const y = at.top + at.height / 2;
  await act(async () => { handle.dispatchEvent(pointer("pointerdown", x, y)); });
  await act(async () => { window.dispatchEvent(pointer("pointermove", x + dx, y + dy)); });
  const after = card().getBoundingClientRect();
  await act(async () => { window.dispatchEvent(pointer("pointercancel", x + dx, y + dy)); });
  return { x: after.left - before.left, y: after.top - before.top, width: after.width - before.width, height: after.height - before.height };
}

function follows(got: { x: number; y: number }, wanted: { x: number; y: number }, reach: number, label: string) {
  if (Math.abs(got.x - wanted.x) <= reach && Math.abs(got.y - wanted.y) <= reach) return check(true, label);
  throw new Error(`${label}（鼠标 ${wanted.x}, ${wanted.y}，卡片 ${got.x.toFixed(1)}, ${got.y.toFixed(1)}）`);
}

async function runChecks() {
  for (const zoom of [1, 0.8, 1.3]) {
    const label = `岛屿大小 ${Math.round(zoom * 100)}%`;
    const grid = await open("grid", zoom);
    const moved = await dragged(".custom-panel__shield", 90, 40);
    follows(moved, { x: 90, y: 40 }, 2, `${label}：网格里拖卡片，卡片跟着鼠标走同样远`);
    await act(async () => { grid.unmount(); });

    const free = await open("free", zoom);
    const snapped = 8 * zoom * 1.2 + 1;
    const placed = await dragged(".custom-panel__shield", 100, 60);
    follows(placed, { x: 100, y: 60 }, snapped, `${label}：自由摆放时卡片停在鼠标旁最近的点上`);
    const grown = await dragged(".custom-panel__stretch", 100, 60);
    follows({ x: grown.width, y: grown.height }, { x: 100, y: 60 }, snapped, `${label}：拉右下角时大小跟着鼠标变`);
    await act(async () => { free.unmount(); });
  }
}

try {
  await runChecks();
  await open("grid", 1.3);
  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
}
