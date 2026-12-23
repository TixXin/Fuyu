import { act } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/base.css";
import { isPanelOpen } from "../../../src/desktop/ui/components/island-widget/panelAwake";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
import { DESKTOP_WIDGETS_STORAGE_KEY, type DesktopWidgetRect, type DesktopWidgetsSettings } from "../../../src/desktop/ui/features/desktop-widgets/types";
import { DESKTOP_GRID_STEP } from "../../../src/desktop/ui/features/desktop-widgets/layout";
import { DESKTOP_WIDGETS_VISIBILITY_EVENT } from "../../../src/desktop/ui/features/desktop-widgets/api";
import { TodosGate } from "../../../src/desktop/ui/features/todos/TodosGate";
import { followLightAudit } from "../shared/followLightAudit";
import { until } from "../shared/pollUntil";
import { runDesktopWidgetContainerChecks } from "./desktop-widgets-container";

const automated = new URLSearchParams(location.search).has("test");
Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: automated });

const rectHistory: DesktopWidgetRect[][] = [];
const interactiveHistory: boolean[] = [];
const openedPages: string[] = [];
const enabledCalls: { enabled: boolean; monitorKey: string | null }[] = [];

const MOCK_MONITORS = [
  { key: "0,0:1920x1080", name: "DISPLAY1", width: 1920, height: 1080, scaleFactor: 1.5, isPrimary: true, workWidth: 1280, workHeight: 688 },
  { key: "1920,0:2560x1440", name: "DISPLAY2", width: 2560, height: 1440, scaleFactor: 1.25, isPrimary: false, workWidth: 2048, workHeight: 1112 },
];

const INITIAL_DESKTOP_SETTINGS: DesktopWidgetsSettings = {
  enabled: true,
  monitorKey: "0,0:1920x1080",
  locked: false,
  opacity: 84,
  widgets: [
    { id: "todos", size: "m", x: 32, y: 32 },
    { id: "system-status", size: "s", x: 32, y: 240 },
    { id: "weather", size: "m", x: 384, y: 32 },
  ],
};

localStorage.clear();
localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
localStorage.setItem("fuyu-settings", JSON.stringify({ ...DEFAULT_SETTINGS, islandMotion: "none" }));
localStorage.setItem(DESKTOP_WIDGETS_STORAGE_KEY, JSON.stringify(INITIAL_DESKTOP_SETTINGS));

const trimCalls: (string | null)[] = [];
let mockTrimSupported = true;
const mockTopMemory = () => ({
  apps: [
    { key: "chrome", name: "chrome", memoryBytes: 1800 * 1024 * 1024, processCount: 12, protected: null, canTrim: mockTrimSupported },
    { key: "code", name: "Code", memoryBytes: 960 * 1024 * 1024, processCount: 4, protected: "foreground", canTrim: false },
    { key: "fuyu", name: "fuyu", memoryBytes: 390 * 1024 * 1024, processCount: 8, protected: "selfApp", canTrim: false },
    { key: "explorer", name: "explorer", memoryBytes: 320 * 1024 * 1024, processCount: 1, protected: "system", canTrim: false },
    { key: "gameviewer:webview2", name: "GameViewer (WebView2)", memoryBytes: 225 * 1024 * 1024, processCount: 6, protected: null, canTrim: mockTrimSupported },
  ],
  trimSupported: mockTrimSupported,
  reclaimableCount: mockTrimSupported ? 1 : 0,
});

mockIPC((command, payload) => {
  const args = (payload ?? {}) as Record<string, unknown>;
  switch (command) {
    case "get_plugin_host_connection":
      return { enabled: false, port: null, token: null, generation: 0 };
    case "list_plugin_views":
      return { views: [], status: [] };
    case "get_builtin_plugins":
      return [];
    case "set_desktop_widget_rects":
      rectHistory.push((args.rects as DesktopWidgetRect[]) ?? []);
      return null;
    case "set_desktop_widgets_interactive":
      interactiveHistory.push(Boolean(args.interactive));
      return null;
    case "open_desktop_widget_island_page":
      openedPages.push(String(args.page ?? ""));
      return null;
    case "get_desktop_widgets_status":
      return {
        supported: true,
        open: true,
        visible: true,
        suspended: false,
        monitorKey: "0,0:1920x1080",
        platform: "windows",
      };
    case "list_desktop_widget_monitors":
      return MOCK_MONITORS;
    case "set_desktop_widgets_enabled":
      enabledCalls.push({
        enabled: Boolean(args.enabled),
        monitorKey: typeof args.monitorKey === "string" ? args.monitorKey : null,
      });
      return {
        supported: true,
        open: Boolean(args.enabled),
        visible: Boolean(args.enabled),
        suspended: false,
        monitorKey: typeof args.monitorKey === "string" ? args.monitorKey : "0,0:1920x1080",
        platform: "windows",
      };
    case "load_todos":
      return {
        todos: [
          { id: "t1", title: "Review desktop widgets", completed: false, date: "2026-12-07" },
          { id: "t2", title: "Verify 150% DPI", completed: true, date: "2026-12-07" },
        ],
        dailyNotes: {},
        projects: [],
        archived: [],
      };
    case "get_system_stats":
      return {
        cpuPercent: 24,
        memoryPercent: 52,
        memoryUsedGb: 16.6,
        memoryTotalGb: 32,
        netDownBps: 128000,
        netUpBps: 32000,
        battery: null,
      };
    case "get_calendar_snapshot":
      return { events: [], syncedAt: 0, sources: [] };
    case "get_top_memory_apps":
      return mockTopMemory();
    case "trim_memory_apps": {
      const appKey = typeof args.appKey === "string" ? args.appKey : null;
      trimCalls.push(appKey);
      return {
        trimmedApps: 1,
        trimmedProcesses: appKey ? 12 : 12,
        skippedProtected: 2,
        freedBytes: 312 * 1024 * 1024,
        beforeBytes: 1800 * 1024 * 1024,
        afterBytes: 1488 * 1024 * 1024,
      };
    }
    default:
      return null;
  }
}, { shouldMockEvents: true });
mockWindows("desktop-widgets", "main");

const [{ DesktopWidgetsApp }, { ensureDesktopBuiltins }] = await Promise.all([
  import("../../../src/desktop/ui/windows/desktop-widgets/DesktopWidgetsApp"),
  import("../../../src/desktop/ui/windows/island/slots/desktopBuiltins"),
]);
await Promise.all([ensureDesktopBuiltins(INITIAL_DESKTOP_SETTINGS.widgets.map((item) => item.id)), import("../../../src/desktop/ui/features/desktop-widgets/plugin/settings")]);
const [{ settingsSections }, { SlotView }] = await Promise.all([
  import("../../../src/desktop/ui/features/plugin-kernel/settingsSlots"),
  import("../../../src/desktop/ui/features/plugin-kernel/SlotView"),
]);
const stage = document.getElementById("stage")!;
const narrow = document.getElementById("narrow")!;
const results = document.getElementById("results")!;
const stageRoot = createRoot(stage);
const narrowRoot = createRoot(narrow);

const appearanceSections = settingsSections<object, "appearance">();

await act(async () => {
  stageRoot.render(
    <I18nProvider>
      <TodosGate>
        <DesktopWidgetsApp />
      </TodosGate>
    </I18nProvider>,
  );
  narrowRoot.render(
    <I18nProvider>
      <div className="settings-stack">
        <SlotView slot={appearanceSections} group="appearance" props={{}} />
      </div>
    </I18nProvider>,
  );
});

const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}

const stored = () =>
  JSON.parse(localStorage.getItem(DESKTOP_WIDGETS_STORAGE_KEY) ?? "{}") as DesktopWidgetsSettings;

const card = (id: string) => stage.querySelector<HTMLElement>(`.desktop-widget-card[data-widget='${id}']`);

async function run() {
  if (!automated) {
    results.textContent = "演示：桌面组件画布与窄宽度设置分节。加 ?test=1 运行检查。";
    return;
  }
  try {
    await until(() => Boolean(card("todos") && card("system-status") && card("weather")));
    await until(() => rectHistory.some((rects) => rects.length === 3));
    const latestRects = rectHistory[rectHistory.length - 1] ?? [];
    check(
      latestRects.length === 3 && latestRects.every((r) => r.width > 100 && r.height > 100),
      "画布挂载 3 张卡片并向原生层上报有效矩形用于点击穿透",
    );

    const todosCard = card("todos")!;
    const dragBtn = todosCard.querySelector<HTMLButtonElement>(".desktop-widget-card__drag")!;
    await act(async () => {
      dragBtn.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0, pointerId: 1, clientX: 60, clientY: 60 }));
      dragBtn.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, button: 0, pointerId: 1, clientX: 117, clientY: 460 }));
      dragBtn.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, button: 0, pointerId: 1, clientX: 117, clientY: 460 }));
    });
    const movedTodos = stored().widgets.find((item) => item.id === "todos");
    check(
      movedTodos !== undefined
        && movedTodos.x === 96
        && movedTodos.y === 432
        && movedTodos.x % DESKTOP_GRID_STEP === 0
        && movedTodos.y % DESKTOP_GRID_STEP === 0
        && interactiveHistory.includes(true)
        && interactiveHistory[interactiveHistory.length - 1] === false,
      "拖动卡片按 16px 网格吸附并切换拖动期交互态",
    );

    const resizeBtn = card("todos")!.querySelector<HTMLButtonElement>("[data-action='resize']")!;
    await act(async () => { resizeBtn.click(); });
    check(
      card("todos")?.dataset.size === "l" && stored().widgets.find((item) => item.id === "todos")?.size === "l",
      "支持在桌面卡片上循环切换尺寸档位（m -> l）",
    );

    const appearBtn = card("todos")!.querySelector<HTMLButtonElement>("[data-action='appearance']")!;
    await act(async () => { appearBtn.click(); });
    const glassChip = card("todos")!.querySelector<HTMLButtonElement>("[data-material='liquid-glass']")!;
    await act(async () => { glassChip.click(); });
    check(card("todos")?.dataset.material === "liquid-glass", "支持单卡外观弹层切换液态玻璃材质");
    await act(async () => { card("todos")!.querySelector<HTMLButtonElement>("[data-material='solid']")!.click(); appearBtn.click(); });

    const dupBtn = card("todos")!.querySelector<HTMLButtonElement>("[data-action='duplicate']")!;
    await act(async () => { dupBtn.click(); });
    const todoInstances = stored().widgets.filter((item) => (item.widgetId ?? item.id) === "todos");
    check(todoInstances.length === 2, "支持复制桌面卡片生成独立多实例");
    const extraCard = [...stage.querySelectorAll<HTMLElement>(".desktop-widget-card[data-widget='todos']")].find((el) => el.dataset.instance !== "todos")!;
    await act(async () => { extraCard.querySelector<HTMLButtonElement>("[data-action='remove']")!.click(); });

    const moveMonitorBtn = card("todos")!.querySelector<HTMLButtonElement>("[data-action='move-monitor']");
    check(Boolean(moveMonitorBtn), "多屏环境下卡片工具栏显示移到下一块屏按钮");
    await act(async () => { moveMonitorBtn!.click(); });
    check(
      stored().widgets.find((item) => item.id === "todos")?.monitorKey === "1920,0:2560x1440",
      "点击移屏按钮记住该卡片的目标显示器",
    );
    await act(async () => { moveMonitorBtn!.click(); });
    check(
      stored().widgets.find((item) => item.id === "todos")?.monitorKey === "0,0:1920x1080",
      "再次点击移屏按钮切回主屏",
    );

    await until(() => Boolean(card("todos")?.querySelector(".todo-widget__add")));
    const addTodoBtn = card("todos")!.querySelector<HTMLButtonElement>(".todo-widget__add");
    check(Boolean(addTodoBtn), "待办卡片渲染真实内置组件及添加按钮");
    await act(async () => { addTodoBtn!.click(); });
    check(
      openedPages.includes("todo") && !card("todos")?.querySelector(".todo-widget__input"),
      "点待办「+」唤起悬浮岛待办页，不在桌面层打开输入框抢焦点",
    );

    const sysCard = card("system-status")!;
    const memTrigger = sysCard.querySelector<HTMLButtonElement>("[data-action='open-memory-top']");
    check(Boolean(memTrigger), "系统状态卡片的内存圆环支持点击展开高内存 Top 5");
    await act(async () => { memTrigger!.click(); });
    await until(() => Boolean(sysCard.querySelector("[data-memory-app='chrome']")));
    check(
      Boolean(sysCard.querySelector("[data-memory-app='chrome'] [data-action='trim-app-memory']"))
        && Boolean(sysCard.querySelector("[data-memory-app='code'] [data-memory-protected-tag='foreground']"))
        && !sysCard.querySelector("[data-memory-app='code'] [data-action='trim-app-memory']"),
      "高内存 Top 5 列表展示归并进程，受保护前台应用仅显示标签不可释放",
    );
    const ownRow = sysCard.querySelector("[data-memory-app='fuyu']");
    const otherWebView = sysCard.querySelector("[data-memory-app='gameviewer:webview2']");
    check(
      /^浮屿.*自身$/.test(ownRow?.textContent ?? "") && !ownRow?.querySelector("[data-action='trim-app-memory']")
        && /^GameViewer \(WebView2\).*释放$/.test(otherWebView?.textContent ?? "")
        && !otherWebView?.querySelector("[data-memory-protected-tag]"),
      "浮屿单独一行标「自身」，其他程序的 WebView2 写明属于谁、不标「自身」、可以释放",
    );
    await act(async () => { sysCard.querySelector<HTMLButtonElement>("[data-memory-app='chrome'] [data-action='trim-app-memory']")!.click(); });
    check(
      sysCard.querySelector("[data-memory-trim-confirm]")?.getAttribute("data-memory-trim-confirm") === "chrome"
        && trimCalls.length === 0,
      "点击释放先弹出二次确认，未确认时不调用释放命令",
    );
    await act(async () => { sysCard.querySelector<HTMLButtonElement>("[data-action='cancel-trim-memory']")!.click(); });
    check(!sysCard.querySelector("[data-memory-trim-confirm]") && trimCalls.length === 0, "取消确认不触发释放");
    await act(async () => { sysCard.querySelector<HTMLButtonElement>("[data-action='trim-all-memory']")!.click(); });
    await act(async () => { sysCard.querySelector<HTMLButtonElement>("[data-action='confirm-trim-memory']")!.click(); });
    await until(() => Boolean(sysCard.querySelector("[data-memory-top-notice]")));
    check(
      trimCalls.length === 1 && trimCalls[0] === null && Boolean(sysCard.querySelector("[data-memory-top-notice]")?.textContent?.includes("312 MB")),
      "确认整理后台内存后调用释放命令并展示释放结果",
    );
    mockTrimSupported = false;
    await act(async () => { sysCard.querySelector<HTMLButtonElement>("[data-action='refresh-memory-top']")!.click(); });
    await until(() => !sysCard.querySelector("[data-action='trim-all-memory']"));
    check(!sysCard.querySelector("[data-action='trim-app-memory']"), "macOS 模式下仅展示只读 Top 5 列表，不显示释放按钮");
    check(
      [...sysCard.querySelectorAll("[data-memory-protected-tag]")].map((tag) => tag.textContent).join() === "自身",
      "macOS 模式下浮屿那一行仍标「自身」",
    );
    mockTrimSupported = true;
    await act(async () => { sysCard.querySelector<HTMLButtonElement>("[data-action='close-memory-top']")!.click(); });
    check(Boolean(sysCard.querySelector("[data-action='open-memory-top']")), "返回按钮切回 CPU / 内存双环视图");

    const lockBtn = card("todos")!.querySelector<HTMLButtonElement>("[data-action='lock']")!;
    await act(async () => { lockBtn.click(); });
    check(
      stored().locked === true
        && stage.querySelector(".desktop-widgets-root")?.getAttribute("data-locked") === "true"
        && !card("todos")?.querySelector(".desktop-widget-card__drag") && [...card("todos")!.querySelectorAll(".island-widget-open")].map((button) => button.getBoundingClientRect()).every((area) => [card("todos")!.querySelector("[data-action='lock']")!.getBoundingClientRect()].every((lock) => area.right <= lock.left || area.left >= lock.right)),
      "锁定位置后隐藏拖动与移除手柄，解锁按钮不压住右上角的按钮",
    );
    const unlockBtn = card("todos")!.querySelector<HTMLButtonElement>("[data-action='lock']")!;
    await act(async () => { unlockBtn.click(); });
    check(
      stored().locked === false && Boolean(card("todos")?.querySelector(".desktop-widget-card__drag")),
      "解锁后恢复拖动与移除手柄",
    );

    const opacitySlider = narrow.querySelector<HTMLInputElement>("input[type='range']")!;
    const setRange = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
    await act(async () => {
      setRange.call(opacitySlider, "64");
      opacitySlider.dispatchEvent(new Event("input", { bubbles: true }));
      opacitySlider.dispatchEvent(new Event("change", { bubbles: true }));
    });
    const cardBg = stage.querySelector<HTMLElement>(".desktop-widgets-root")?.style.getPropertyValue("--desktop-card-bg") ?? "";
    check(stored().opacity === 64 && cardBg.includes("0.64"), "调整卡片不透明度实时同步到画布背景变量");

    await until(() => narrow.querySelectorAll(".settings-select select option, .select-control__trigger").length > 0);
    const selectTrigger = narrow.querySelector<HTMLButtonElement>(".select-control__trigger");
    if (selectTrigger) {
      await act(async () => { selectTrigger.click(); });
      const secondOption = [...document.querySelectorAll<HTMLButtonElement>(".select-control__option")].find((btn) =>
        btn.textContent?.includes("DISPLAY2"),
      );
      check(Boolean(secondOption), "目标显示器下拉列出副屏选项");
      await act(async () => { secondOption!.click(); });
      check(
        stored().monitorKey === "1920,0:2560x1440"
          && enabledCalls.some((call) => call.enabled && call.monitorKey === "1920,0:2560x1440"),
        "切换目标屏持久化 monitorKey 并同步调用原生命令",
      );
    }

    const weatherRemoveBtn = card("weather")!.querySelector<HTMLButtonElement>("[data-action='remove']")!;
    await act(async () => { weatherRemoveBtn.click(); });
    const removedToast = stage.querySelector<HTMLElement>("[data-desktop-widgets-toast='removed']");
    check(!card("weather") && !stored().widgets.some((item) => item.id === "weather") && Boolean(removedToast?.textContent?.includes("桌面组件")), "点击卡片移除按钮可从画布移除组件并弹出加回入口轻提示");
    await act(async () => { removedToast?.querySelector<HTMLButtonElement>("[data-action='toast-dismiss']")?.click(); });
    await act(async () => {
      await emit(DESKTOP_WIDGETS_VISIBILITY_EVENT, { visible: false, occluded: true, suspended: false });
    });
    await until(() => !isPanelOpen());
    check(!isPanelOpen(), "收到遮挡隐藏事件后暂停 panelAwake 刷新");
    await act(async () => {
      await emit(DESKTOP_WIDGETS_VISIBILITY_EVENT, { visible: true, occluded: false, suspended: false });
    });
    await until(() => isPanelOpen());
    check(isPanelOpen(), "回到桌面后即时恢复 panelAwake 刷新");
    await runDesktopWidgetContainerChecks({ stage, stored, rectHistory, check });

    const checkNoOverflow = (localeLabel: string) => {
      const rows = [...narrow.querySelectorAll<HTMLElement>(".settings-row")];
      const overflow = rows.find((row) => row.scrollWidth > row.clientWidth + 1);
      check(rows.length >= 6 && !overflow, `${localeLabel}窄窗口（340px）桌面组件设置行无水平溢出`);
    };
    checkNoOverflow("中文");

    await act(async () => {
      localStorage.setItem(LOCALE_STORAGE_KEY, "en");
      window.dispatchEvent(new StorageEvent("storage", { key: LOCALE_STORAGE_KEY, newValue: "en" }));
    });
    await until(() => narrow.textContent?.includes("Show widgets on desktop"));
    checkNoOverflow("英文");

    await act(async () => {
      localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
      window.dispatchEvent(new StorageEvent("storage", { key: LOCALE_STORAGE_KEY, newValue: "zh-CN" }));
    });
    await until(() => narrow.textContent?.includes("在桌面上显示组件"));

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

await run();
followLightAudit();
