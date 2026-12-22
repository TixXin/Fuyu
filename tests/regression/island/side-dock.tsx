import { act, Profiler } from "react";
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

let mockAgentActive = false;

mockIPC((command, payload) => {
  if (command === "get_plugin_host_connection") return { enabled: false, port: null, token: null, generation: 0 };
  if (command === "list_plugin_views") return { views: [], status: [] };
  if (command === "get_builtin_plugins") return [{ id: "agents", kind: "builtin", enabled: true, background: [], config: {} }];
  if (command === "get_agent_status") {
    const phase = mockAgentActive ? "running" : "idle";
    return { codex: { phase: "idle", updatedAt: 0 }, claudeCode: { phase, updatedAt: mockAgentActive ? 1 : 0 }, updatedAt: mockAgentActive ? 1 : 0, statusPath: "" };
  }
  if (command === "list_agent_sessions") {
    return mockAgentActive ? [{ id: "s1", provider: "claudeCode", phase: "waiting", title: "等待确认", cwd: "/repo", updatedAt: Date.now() }] : [];
  }
  if (command === "set_side_dock_geometry") {
    geometry.push(payload as Geometry);
  }
  return null;
}, { shouldMockEvents: true });
mockWindows("side-right", "side-left");

const { pageSlot } = await import("../../../src/desktop/ui/windows/island/slots/pageSlot");
const { sideDockActionSlot } = await import("../../../src/desktop/ui/windows/side-dock/sideDockActionSlot");
const { SideDockWindow } = await import("../../../src/desktop/ui/windows/side-dock/SideDockWindow");
const { islandContributions } = await import("../../../src/desktop/ui/features/plugin-kernel/useIslandContributions");
const { ClipboardHistoryPanel } = await import("../../../src/desktop/ui/features/clipboard/ClipboardHistoryPanel");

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

async function checkNarrowClipboardHeader() {
  const host = document.createElement("div");
  host.className = "side-dock-root";
  host.dataset.density = "compact";
  host.style.cssText = "position:relative;width:300px;height:460px;--side-drawer-w:300px;--side-drawer-h:460px;";
  document.body.append(host);
  const root = createRoot(host);
  const now = Date.now();
  const snapshot = {
    settings: { shortcutEnabled: true, shortcut: "Ctrl+Shift+W", secrets: "mask", pinFavorites: true },
    items: [
      { id: "c1", kind: "text" as const, hash: "h1", createdAt: now, copiedAt: now, favorite: false, preview: "第一条剪贴内容", tags: ["设置"] },
      { id: "c2", kind: "text" as const, hash: "h2", createdAt: now, copiedAt: now - 1000, favorite: true, preview: "第二条剪贴内容" },
    ],
  };
  try {
    await act(async () => {
      root.render(
        <I18nProvider>
          <section className="side-dock-drawer" style={{ width: 300, height: 460 }}>
            <div className="side-dock-drawer__inner">
              <div className="side-dock-drawer__body">
                <div className="plugin-slot">
                  <ClipboardHistoryPanel
                    snapshot={snapshot as never}
                    extraView={{ label: "截图", content: <div data-extra-shots>截图记录</div> }}
                    onCopyItem={() => true}
                    onToggleFavorite={() => {}}
                    onUpdateNote={() => true}
                    onDeleteItem={() => {}}
                    onClear={() => {}}
                    onUpdateSettings={() => {}}
                  />
                </div>
              </div>
            </div>
          </section>
        </I18nProvider>,
      );
    });
    const bar = host.querySelector<HTMLElement>(".island-list-bar")!;
    const chips = host.querySelector<HTMLElement>(".island-list-chips")!;
    await until(() => Boolean(host.querySelector("[data-chips-scroll='next']")));
    const nextCue = host.querySelector<HTMLButtonElement>("[data-chips-scroll='next']")!;
    const count = host.querySelector<HTMLElement>(".island-list-count")!;
    const viewPill = host.querySelector<HTMLButtonElement>(".clipboard-view-pill")!;
    const moreBtn = host.querySelector<HTMLButtonElement>(".island-list-icon-button[aria-haspopup='menu']")!;
    const barBox = bar.getBoundingClientRect();
    const chipsBox = chips.getBoundingClientRect();
    const nextBox = nextCue.getBoundingClientRect();
    const countBox = count.getBoundingClientRect();
    const viewBox = viewPill.getBoundingClientRect();
    const moreBox = moreBtn.getBoundingClientRect();
    check(
      chips.scrollWidth > chips.clientWidth
        && chips.dataset.fadeEnd === "true"
        && nextBox.width > 0,
      "300px 窄侧边翼剪贴板顶栏在标签溢出时显示右侧渐隐与翻页箭头",
    );
    check(
      countBox.left >= nextBox.right - 1
        && viewBox.left >= countBox.right - 1
        && moreBox.left >= viewBox.right - 1
        && moreBox.right <= barBox.right + 1
        && bar.scrollWidth <= bar.clientWidth + 1
        && chipsBox.right <= nextBox.left + 1,
      "300px 窄侧边翼下右侧条数、筛选与更多按钮不溢出也不被标签遮挡",
    );
    const wheelEvent = new WheelEvent("wheel", { deltaY: 120, bubbles: true, cancelable: true });
    await act(async () => { chips.dispatchEvent(wheelEvent); });
    await until(() => chips.scrollLeft > 0 && Boolean(host.querySelector("[data-chips-scroll='prev']")));
    check(
      wheelEvent.defaultPrevented && chips.scrollLeft > 0 && chips.dataset.fadeStart === "true",
      "在标签行上竖向滚轮可横向滚动并显示左侧回滚箭头与渐隐",
    );
    await click(viewPill);
    const menu = document.querySelector<HTMLElement>(".row-menu");
    const drawerBox = host.querySelector<HTMLElement>(".side-dock-drawer")!.getBoundingClientRect();
    const menuBox = menu?.getBoundingClientRect();
    check(
      Boolean(menuBox) && menuBox!.left >= drawerBox.left && menuBox!.right <= drawerBox.right + 1,
      "窄侧边翼剪贴板筛选菜单可正常打开且完整落在抽屉范围内",
    );
    await click(viewPill);
    const linksChip = [...chips.querySelectorAll<HTMLButtonElement>(".island-list-chip")].find((btn) => btn.textContent === "书签");
    await click(linksChip ?? null);
    check(linksChip?.getAttribute("aria-pressed") === "true", "滚到末尾可正常点击「书签」栏目");
    const allChip = [...chips.querySelectorAll<HTMLButtonElement>(".island-list-chip")].find((btn) => btn.textContent === "全部");
    await click(allChip ?? null);
    const restoredMore = host.querySelector<HTMLButtonElement>(".island-list-icon-button[aria-haspopup='menu']")!.getBoundingClientRect();
    check(restoredMore.right <= bar.getBoundingClientRect().right + 1, "切回「全部」后右侧操作按钮依然完整可见");
  } finally {
    await act(async () => root.unmount());
    host.remove();
  }
}

async function checkCollapsedHandleAgentDot() {
  const prevPages = localStorage.getItem(ISLAND_PAGES_KEY);
  const prevDocks = localStorage.getItem(SIDE_DOCKS_KEY);
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mockAgentActive = true;
  localStorage.setItem(SIDE_DOCKS_KEY, JSON.stringify({
    version: 1,
    ...SIDE_DOCKS,
    handleDot: true,
    right: { ...SIDE_DOCKS.right, enabled: true, pinned: false, lastPage: "agents" },
  }));
  localStorage.setItem(ISLAND_PAGES_KEY, JSON.stringify({
    version: 1,
    order: ["agents"],
    hidden: [],
    placement: { agents: "right" },
  }));
  history.replaceState(null, "", `${location.pathname}?${automated ? "test=1&" : ""}edge=right`);
  try {
    await act(async () => {
      root.render(<I18nProvider><SideDockWindow /></I18nProvider>);
    });
    await until(() => host.querySelector<HTMLElement>(".side-dock-root")?.dataset.state === "handle");
    await until(() => host.querySelector<HTMLElement>(".side-dock-handle__dot")?.dataset.status === "running");
    check(
      host.querySelector<HTMLElement>(".side-dock-root")?.dataset.state === "handle"
        && host.querySelector<HTMLElement>(".side-dock-handle__dot")?.dataset.status === "running",
      "收起把手态照常挂载 agent-status.runner 并随 Agent 等待/运行状态变色",
    );
  } finally {
    mockAgentActive = false;
    await act(async () => root.unmount());
    host.remove();
    if (prevPages !== null) localStorage.setItem(ISLAND_PAGES_KEY, prevPages);
    if (prevDocks !== null) localStorage.setItem(SIDE_DOCKS_KEY, prevDocks);
  }
}

async function checkQuietHandle() {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  let commits = 0;
  history.replaceState(null, "", `${location.pathname}?${automated ? "test=1&" : ""}edge=right`);
  try {
    await act(async () => {
      root.render(<I18nProvider><Profiler id="side-dock" onRender={() => { commits += 1; }}><SideDockWindow /></Profiler></I18nProvider>);
    });
    await until(() => host.querySelector<HTMLElement>(".side-dock-root")?.dataset.phase !== "preparing");
    let last = -1;
    await until(() => {
      const still = commits === last;
      last = commits;
      return still;
    });
    for (const title of ["09:59", "09:58", "09:57"]) {
      await act(async () => {
        islandContributions.set("timer", "tick-probe", [{ kind: "hoverCard", id: "timer:probe", category: "timer", priority: 52, page: "timer", title, subtitle: "" }]);
      });
    }
    check(commits === last, `计时每秒换悬停卡文字时，收着的侧边翼不跟着重画（多画了 ${commits - last} 次）`);
    await act(async () => { islandContributions.set("agents", "status-probe", [{ kind: "status", state: "running", label: "运行中" }]); });
    check(commits > last, "Agent 状态变了，收着的侧边翼照常更新");
  } finally {
    await act(async () => {
      islandContributions.remove("timer", "tick-probe");
      islandContributions.remove("agents", "status-probe");
    });
    await act(async () => root.unmount());
    host.remove();
  }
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
    await checkNarrowClipboardHeader();
    await checkQuietHandle();
    await checkCollapsedHandleAgentDot();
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
