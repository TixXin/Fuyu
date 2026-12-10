import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { CalendarDays, ClipboardList, FolderOpen, NotebookPen, NotebookText, type LucideIcon } from "lucide-react";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/base.css";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
import { ISLAND_PAGES_KEY } from "../../../src/desktop/ui/lib/settings/islandPages";
import { DEFAULT_SIDE_DOCKS, SIDE_DOCKS_KEY, type SideDockEdge } from "../../../src/desktop/ui/lib/settings/sideDocks";
import { sideDockWindowSize, stripHeightFor, type SideDockVisualState } from "../../../src/desktop/ui/windows/side-dock/dockGeometry";
import { until } from "../shared/pollUntil";

const automated = new URLSearchParams(location.search).has("test");
Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: automated });

const PAGES = { left: ["sd-calendar", "sd-notes"], right: ["sd-files", "sd-clips"] } as const;
const PAGE_TEXT: Record<string, string> = { "sd-calendar": "日程测试页", "sd-notes": "笔记测试页", "sd-files": "文件测试页", "sd-clips": "剪贴测试页" };
const PAGE_ICON: Record<string, LucideIcon> = { "sd-calendar": CalendarDays, "sd-notes": NotebookText, "sd-files": FolderOpen, "sd-clips": ClipboardList };
const SIDE_DOCKS = {
  ...DEFAULT_SIDE_DOCKS,
  left: { ...DEFAULT_SIDE_DOCKS.left, enabled: true },
  right: { ...DEFAULT_SIDE_DOCKS.right, enabled: true },
  stages: 3,
  autoDrawer: "click",
  trigger: "click",
  stripStyle: "icon",
} as const;

localStorage.clear();
localStorage.setItem("fuyu-settings", JSON.stringify({ ...DEFAULT_SETTINGS, islandMotion: "none" }));
localStorage.setItem(SIDE_DOCKS_KEY, JSON.stringify({ version: 1, ...SIDE_DOCKS }));
localStorage.setItem(ISLAND_PAGES_KEY, JSON.stringify({
  version: 1,
  order: [...PAGES.left, ...PAGES.right],
  hidden: [],
  placement: Object.fromEntries([...PAGES.left.map((id) => [id, "left"]), ...PAGES.right.map((id) => [id, "right"])]),
}));

type Frame = { edge: SideDockEdge; state: SideDockVisualState; element: HTMLElement; root: Root | null };
type Geometry = { edge: SideDockEdge; width: number; height: number; expanded?: boolean; stripHeight?: number };

const frames: Frame[] = (["left", "right"] as const).flatMap((edge) =>
  (["handle", "strip", "drawer"] as const).map((state) => {
    const element = document.createElement("section");
    element.className = "sd-frame";
    element.dataset.edge = edge;
    element.dataset.target = state;
    element.innerHTML = `<h2>${edge} · ${state}</h2>`;
    document.getElementById("frames")!.append(element);
    return { edge, state, element, root: null };
  }),
);

const geometry: Geometry[] = [];
const runs: SideDockEdge[] = [];
const lastGeometry = (edge: SideDockEdge) => geometry.filter((item) => item.edge === edge).pop();

function sizeFrame(frame: Frame, state: SideDockVisualState) {
  const size = sideDockWindowSize(SIDE_DOCKS, state, PAGES[frame.edge].length + 1);
  frame.element.style.width = `${size.width}px`;
  frame.element.style.height = `${size.height}px`;
}

mockIPC((command, payload) => {
  if (command === "get_plugin_host_connection") return { enabled: false, port: null, token: null, generation: 0 };
  if (command === "list_plugin_views") return { views: [], status: [] };
  if (command === "set_side_dock_geometry") {
    geometry.push(payload as Geometry);
  }
  return null;
}, { shouldMockEvents: true });
mockWindows("side-right", "side-left");

const { pageSlot } = await import("../../../src/desktop/ui/windows/island/slots/pageSlot");
const { sideDockActionSlot } = await import("../../../src/desktop/ui/windows/side-dock/sideDockActionSlot");
const { SideDockWindow } = await import("../../../src/desktop/ui/windows/side-dock/SideDockWindow");

for (const id of [...PAGES.left, ...PAGES.right]) {
  pageSlot.add({ id, title: PAGE_TEXT[id], icon: PAGE_ICON[id], order: 900, component: () => <div className="sd-test-page" data-page={id}>{PAGE_TEXT[id]}</div> });
}
const removeAction = sideDockActionSlot.registry.add(sideDockActionSlot.name, {
  id: "quick-note",
  label: { "zh-CN": "记一笔", en: "Quick note" },
  component: NotebookPen,
  run: ({ edge }: { edge: SideDockEdge }) => { runs.push(edge); },
}, "@demo/notes");

const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const within = (frame: Frame, selector: string) => frame.element.querySelector<HTMLElement>(selector);
const rootOf = (frame: Frame) => within(frame, ".side-dock-root");
const click = (element: HTMLElement | null) => act(async () => { element?.click(); });

async function mount(frame: Frame) {
  history.replaceState(null, "", `${location.pathname}?${automated ? "test=1&" : ""}edge=${frame.edge}`);
  sizeFrame(frame, "handle");
  frame.root = createRoot(frame.element.appendChild(document.createElement("div")));
  await act(async () => frame.root!.render(<I18nProvider><SideDockWindow /></I18nProvider>));
  await until(() => rootOf(frame));
  if (frame.state !== "handle") {
    await click(within(frame, ".side-dock-handle-zone"));
    await until(() => rootOf(frame)?.dataset.state === "strip");
    sizeFrame(frame, "strip");
  }
  if (frame.state === "drawer") {
    await click(within(frame, ".side-dock-strip__btn:not(.side-dock-strip__btn--action)"));
    await until(() => rootOf(frame)?.dataset.state === "drawer" && within(frame, ".sd-test-page"));
    sizeFrame(frame, "drawer");
  }
  await until(() => rootOf(frame)?.dataset.phase !== "preparing");
}

function flushTo(frame: Frame, element: HTMLElement | null) {
  if (!element) return false;
  const box = frame.element.getBoundingClientRect();
  const rect = element.getBoundingClientRect();
  return frame.edge === "right" ? Math.abs(rect.right - box.right) < 1.5 : Math.abs(rect.left - box.left) < 1.5;
}

function checkHandle(frame: Frame) {
  const root = rootOf(frame)!;
  check(root.dataset.state === "handle" && root.dataset.edge === frame.edge, `${frame.edge}：打开时是把手`);
  check(within(frame, ".side-dock-handle-zone") && !within(frame, ".side-dock-strip") && !within(frame, ".side-dock-drawer"), `${frame.edge}：把手态没有快捷条和抽屉`);
  const pill = within(frame, ".side-dock-handle__pill")!.getBoundingClientRect();
  const box = frame.element.getBoundingClientRect();
  const nearEdge = frame.edge === "right" ? box.right - pill.right < 12 : pill.left - box.left < 12;
  check(nearEdge, `${frame.edge}：把手贴着屏幕${frame.edge === "right" ? "右" : "左"}边`);
}

function checkStrip(frame: Frame) {
  const root = rootOf(frame)!;
  check(root.dataset.state === "strip" && !within(frame, ".side-dock-drawer"), `${frame.edge}：点把手先出快捷条，不出抽屉`);
  const buttons = [...frame.element.querySelectorAll<HTMLElement>(".side-dock-strip__btn")];
  check(buttons.length === PAGES[frame.edge].length + 1, `${frame.edge}：快捷条有这一侧的 ${PAGES[frame.edge].length} 个页面和 1 个插件按钮`);
  const action = buttons[buttons.length - 1];
  check(action.classList.contains("side-dock-strip__btn--action") && action.dataset.firstAction === "true" && action.getAttribute("aria-label") === "记一笔", `${frame.edge}：插件按钮排在页面后面，用插件给的名字`);
  check(action.querySelector("svg"), `${frame.edge}：插件按钮画的是插件给的图标`);
  check(flushTo(frame, within(frame, ".side-dock-strip")), `${frame.edge}：快捷条贴着屏幕边`);
  const last = lastGeometry(frame.edge);
  const rows = PAGES[frame.edge].length + 1;
  check(last && last.stripHeight === stripHeightFor(rows, SIDE_DOCKS), `${frame.edge}：窗口按 ${rows} 行算快捷条的高度`);
}

async function checkDrawer(frame: Frame) {
  const root = rootOf(frame)!;
  check(root.dataset.state === "drawer" && within(frame, ".side-dock-drawer"), `${frame.edge}：点快捷条上的页面打开抽屉`);
  const page = PAGES[frame.edge][0];
  check(within(frame, `.sd-test-page[data-page='${page}']`)?.textContent === PAGE_TEXT[page], `${frame.edge}：抽屉里是点的那一页`);
  const strip = within(frame, ".side-dock-strip")!.getBoundingClientRect();
  const drawer = within(frame, ".side-dock-drawer")!.getBoundingClientRect();
  check(frame.edge === "right" ? strip.left >= drawer.right - 1 : strip.right <= drawer.left + 1, `${frame.edge}：快捷条在抽屉外侧`);
  check(flushTo(frame, within(frame, ".side-dock-strip")), `${frame.edge}：抽屉开着时快捷条仍贴着屏幕边`);
  check(within(frame, `.side-dock-strip__btn[data-active='true']`)?.getAttribute("title") === PAGE_TEXT[page], `${frame.edge}：快捷条上点开的那一页是选中的`);
  runs.length = 0;
  await click(within(frame, ".side-dock-strip__btn--action"));
  await until(() => runs.length > 0);
  check(runs.join() === frame.edge, `${frame.edge}：点插件按钮调插件的 run，带上是哪一侧`);
  check(rootOf(frame)!.dataset.state === "drawer" && within(frame, `.sd-test-page[data-page='${page}']`), `${frame.edge}：点插件按钮不换页、不收起`);
}

async function checkPluginStops() {
  await act(async () => { removeAction(); });
  await until(() => frames.every((frame) => !within(frame, ".side-dock-strip__btn--action")));
  check(frames.every((frame) => !within(frame, ".side-dock-strip__btn--action")), "插件停用后两侧快捷条上的插件按钮都撤掉");
  await until(() => lastGeometry("right")?.stripHeight === stripHeightFor(PAGES.right.length, SIDE_DOCKS));
  check(lastGeometry("right")?.stripHeight === stripHeightFor(PAGES.right.length, SIDE_DOCKS), "按钮撤掉后快捷条的高度跟着变矮");
  sideDockActionSlot.registry.add(sideDockActionSlot.name, { id: "quick-note", label: "记一笔", component: NotebookPen, run: () => {} }, "@demo/notes");
  await until(() => frames.filter((frame) => frame.state !== "handle").every((frame) => within(frame, ".side-dock-strip__btn--action")));
}

async function run() {
  for (const frame of frames) await mount(frame);
  const results = document.getElementById("results")!;
  if (!automated) {
    results.textContent = "演示：左右两侧的把手、快捷条和抽屉，快捷条上有一个插件按钮。加 ?test=1 运行检查。";
    return;
  }
  try {
    for (const frame of frames) {
      if (frame.state === "handle") checkHandle(frame);
      if (frame.state === "strip") checkStrip(frame);
      if (frame.state === "drawer") await checkDrawer(frame);
    }
    await checkPluginStops();
    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

function followLightAudit() {
  const html = document.documentElement;
  const observer = new MutationObserver(() => {
    if (!html.classList.contains("island-light")) return;
    observer.disconnect();
    localStorage.setItem(SIDE_DOCKS_KEY, JSON.stringify({ version: 1, ...SIDE_DOCKS, appearance: "custom", theme: "light" }));
    window.dispatchEvent(new StorageEvent("storage", { key: SIDE_DOCKS_KEY }));
  });
  observer.observe(html, { attributes: true, attributeFilter: ["class"] });
}

await run();
followLightAudit();
