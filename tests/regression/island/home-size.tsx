import { act } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { Cpu } from "lucide-react";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/base.css";
import { WidgetFrame } from "../../../src/desktop/ui/components/island-widget/WidgetFrame";
import { windowSlots } from "../../../src/desktop/ui/features/plugin-kernel/slots";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import type { CustomPanel, PanelSize } from "../../../src/desktop/ui/lib/settings/customPanels";
import { CustomPanelPage } from "../../../src/desktop/ui/windows/island/custom-panels/CustomPanelPage";
import { stripRoom } from "../../../src/desktop/ui/windows/island/custom-panels/panelSize";
import { until } from "../shared/pollUntil";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
localStorage.clear();
localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
mockIPC(() => null, { shouldMockEvents: true });
mockWindows("main");

const Probe = () => (
  <WidgetFrame icon={Cpu} title="卡片">
    <span className="island-widget__big">42</span>
  </WidgetFrame>
);
const MAX_CARDS = 16;
for (let at = 0; at < MAX_CARDS; at += 1) {
  windowSlots("island").add("island.widget/v1", { id: `card-${at}`, sizes: ["s", "m", "l", "w"], label: `卡片 ${at}`, component: Probe }, `@test/card-${at}`, { external: true });
}

const fixture = document.getElementById("fixture")!;
const results = document.getElementById("results")!;
const messages: string[] = [];

type Combo = { name: string; mode: CustomPanel["mode"]; sizes: PanelSize[]; fills: boolean };
const COMBOS: Combo[] = [
  { name: "时钟在第三张", mode: "grid", sizes: ["s", "s", "l", "s", "s", "s", "s", "s", "s"], fills: true },
  { name: "默认那一套", mode: "grid", sizes: ["l", "s", "s", "s", "s", "s", "s", "s", "s", "m", "m", "w", "m", "s", "s", "l"], fills: true },
  { name: "只有小卡片", mode: "grid", sizes: Array<PanelSize>(14).fill("s"), fills: true },
  { name: "一张时钟", mode: "grid", sizes: ["l"], fills: false },
  { name: "自由摆放", mode: "free", sizes: ["l", "s", "s", "m"], fills: false },
];
const WIDTHS = [1600, 480, 1200, 560, 960, 720, 800];
const HEIGHTS = [700, 220, 440, 240, 290, 320];
const ZOOMS = [0.8, 1.25, 1.5];
const ZOOMED_SIZES = [[1600, 700], [480, 240], [1200, 240], [560, 220], [800, 320], [720, 260]] as const;
const LEAST_SCALE = 0.85;
const LEAST_FILL = 0.7;

const frames = (count: number) => act(async () => {
  for (let at = 0; at < count; at += 1) await new Promise((resolve) => requestAnimationFrame(resolve));
});
const scroller = () => fixture.querySelector<HTMLElement>(".custom-panel__scroll")!;
const cells = () => [...fixture.querySelectorAll<HTMLElement>(".custom-panel__cell")];

async function resizeTo(width: number, height: number, zoom = 1) {
  const room = stripRoom({ width, height });
  fixture.style.width = `${room.width}px`;
  fixture.style.height = `${room.height}px`;
  fixture.style.zoom = String(zoom);
  await frames(2);
}

async function open(combo: Combo) {
  let x = 0;
  const items = combo.sizes.map((size, at) => {
    const w = size === "s" ? 15 : size === "w" ? 63 : 31;
    const item = { widget: `card-${at}`, size, x, y: 0, w, h: size === "l" ? 31 : 15 };
    x += w + 1;
    return item;
  });
  localStorage.setItem("fuyu-custom-panels", JSON.stringify({ version: 1, panels: [{ id: "fuyu", name: "", icon: "star", mode: combo.mode, items }] }));
  const root = createRoot(fixture);
  await act(async () => {
    root.render(<I18nProvider><CustomPanelPage panelId="fuyu" motion={false} /></I18nProvider>);
  });
  await until(() => cells().length === combo.sizes.length);
  return root;
}

function shownArea(zoom: number) {
  const box = fixture.getBoundingClientRect();
  const own = scroller().getBoundingClientRect();
  const inset = (scroller().style.clipPath.match(/[\d.]+(?=px)/g) ?? []).map(Number);
  const side = (Math.max(0, ...inset) || 0) * zoom;
  return { left: Math.max(box.left, own.left + side), right: Math.min(box.right, own.right - side), top: Math.max(box.top, own.top), bottom: Math.min(box.bottom, own.bottom) };
}

function problem(combo: Combo, zoom: number): string | null {
  const area = shownArea(zoom);
  const seen = cells().map((cell) => cell.getBoundingClientRect()).filter((box) =>
    Math.min(box.right, area.right) - Math.max(box.left, area.left) > box.width / 2 && Math.min(box.bottom, area.bottom) - Math.max(box.top, area.top) > box.height / 3);
  if (seen.length === 0) return "整页空白";
  const scale = Number(fixture.querySelector<HTMLElement>(".custom-panel__zoom")!.style.zoom);
  if (scale < LEAST_SCALE - 1e-6) return `缩到 ${scale.toFixed(2)}`;
  const fill = (area.right - area.left) / fixture.getBoundingClientRect().width;
  if (combo.fills && fill < LEAST_FILL) return `只占宽度的 ${Math.round(fill * 100)}%`;
  const low = Math.max(...cells().map((cell) => cell.getBoundingClientRect().bottom)) + scroller().scrollTop * zoom;
  const reach = area.top + scroller().scrollHeight * zoom;
  const scrolls = getComputedStyle(scroller()).overflowY === "auto";
  if (low > (scrolls ? reach : area.bottom) + 1) return "下半截看不到也滚不到";
  return null;
}

async function sweep(combo: Combo) {
  const root = await open(combo);
  const bad: string[] = [];
  let count = 0;
  const visit = async (width: number, height: number, zoom: number) => {
    await resizeTo(width, height, zoom);
    count += 1;
    const found = problem(combo, zoom);
    if (found) bad.push(`${width}×${height}${zoom === 1 ? "" : ` @${zoom}`} ${found}`);
  };
  for (const height of HEIGHTS) for (const width of WIDTHS) await visit(width, height, 1);
  for (const zoom of ZOOMS) for (const [width, height] of ZOOMED_SIZES) await visit(width, height, zoom);
  await act(async () => { root.unmount(); });
  messages.push(bad.length === 0 ? `PASS ${combo.name}：${count} 种大小都看得到卡片、铺得开` : `FAIL ${combo.name}：${count} 种大小里 ${bad.length} 种不对：${bad.join("；")}`);
}

function check(condition: unknown, label: string) {
  messages.push(`${condition ? "PASS" : "FAIL"} ${label}`);
}

async function wheelDown() {
  const event = new WheelEvent("wheel", { bubbles: true, cancelable: true, deltaY: 100 });
  await act(async () => { scroller().dispatchEvent(event); });
  return event.defaultPrevented;
}

async function checkWheel() {
  await resizeTo(800, 240);
  const root = await open(COMBOS[1]);
  await frames(3);
  const element = scroller();
  check(element.scrollHeight > element.clientHeight + 1, "面板太矮放不下两行时，首页能上下滚");
  check(!(await wheelDown()) && element.scrollLeft === 0, "滚轮先往下滚，不急着翻页");
  element.scrollTop = element.scrollHeight;
  await until(() => element.scrollTop + element.clientHeight >= element.scrollHeight - 1);
  await act(async () => { await new Promise((resolve) => setTimeout(resolve, 500)); });
  const taken = await wheelDown();
  check(taken && await until(() => element.scrollLeft > element.clientWidth / 2 && element.scrollTop < 1), "滚到底再滚才翻到下一页，从上面开始看");
  await act(async () => { root.unmount(); });
}

for (const combo of COMBOS) await sweep(combo);
if (messages.every((message) => message.startsWith("PASS"))) await checkWheel();
await resizeTo(800, 320);
await open(COMBOS[1]);
await frames(3);
const failed = messages.some((message) => message.startsWith("FAIL"));
results.textContent = `${messages.join("\n")}${failed ? "" : `\n\n全部 ${messages.length} 项检查通过。`}`;
results.dataset.result = failed ? "failed" : "passed";
