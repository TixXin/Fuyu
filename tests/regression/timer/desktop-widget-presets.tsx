import { act } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/base.css";
import { TodosGate } from "../../../src/desktop/ui/features/todos/TodosGate";
import { DESKTOP_WIDGETS_STORAGE_KEY, type DesktopWidgetItem, type DesktopWidgetsSettings } from "../../../src/desktop/ui/features/desktop-widgets/types";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
import { followLightAudit } from "../shared/followLightAudit";
import { until } from "../shared/pollUntil";
import { desktopWallpapers, runGlassChecks } from "./desktop-widget-glass-checks";

const params = new URLSearchParams(location.search);
const automated = params.has("test");
Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: automated });

const RealDate = Date;
const FIXED_NOW = new RealDate(2026, 11, 22, 10, 0, 0).getTime();
globalThis.Date = class extends RealDate {
  constructor(...args: [] | [string | number | Date]) {
    super(...((args.length === 0 ? [FIXED_NOW] : args) as [number]));
  }

  static override now() {
    return FIXED_NOW;
  }
} as DateConstructor;

const MONITOR = { key: "0,0:1280x720", name: "DISPLAY1", width: 1280, height: 720, scaleFactor: 1, isPrimary: true };

const WALLPAPER = `data:image/svg+xml,${encodeURIComponent(
  `<svg xmlns="http://www.w3.org/2000/svg" width="1280" height="720"><defs>
<linearGradient id="a" x2="1" y2="0"><stop offset="0" stop-color="#101a33"/><stop offset=".34" stop-color="#27427a"/><stop offset=".62" stop-color="#e8895f"/><stop offset="1" stop-color="#fff4df"/></linearGradient>
</defs><rect width="1280" height="720" fill="url(#a)"/>
<circle cx="560" cy="150" r="130" fill="#ff6f91"/><circle cx="1120" cy="470" r="170" fill="#ffffff"/>
<circle cx="150" cy="560" r="190" fill="#2fb5a8"/><circle cx="820" cy="560" r="150" fill="#7a5cff"/></svg>`,
)}`;

desktopWallpapers.value = {
  fit: "fill",
  color: "#101a33",
  monitors: [{ x: 0, y: 0, width: MONITOR.width * window.devicePixelRatio, height: MONITOR.height * window.devicePixelRatio, image: WALLPAPER }],
};

type Preset = "ios-solid" | "ios-glass";

const LOOKS = {
  "ios-solid": { preset: "ios-solid", material: "solid", opacity: 100 },
  "ios-glass": { preset: "ios-glass", material: "liquid-glass", opacity: 26, blur: 20 },
} as const;

const styled = (preset: Preset, widgetId: string, rest: Omit<DesktopWidgetItem, "id" | "widgetId">): DesktopWidgetItem => ({
  id: `${widgetId}#${preset}`,
  widgetId,
  appearance: LOOKS[preset],
  ...rest,
});

const column = (preset: Preset, x: number): DesktopWidgetItem[] => [
  styled(preset, "todos", { size: "m", x, y: 32 }),
  styled(preset, "system-status", { size: "s", x: x + 336, y: 32 }),
  styled(preset, "month-calendar", { size: "l", x, y: 224 }),
  styled(preset, "timer", { size: "s", x: x + 336, y: 224 }),
  styled(preset, "next-meeting", { size: "m", x: x + 160, y: 512 }),
  styled(preset, "narrow-probe", { size: "s", x, y: 512, width: 128, height: 96 }),
];

const GALLERY: DesktopWidgetItem[] = [...column("ios-solid", 32), ...column("ios-glass", 688)];

const OLD_CARDS: DesktopWidgetItem[] = [
  { id: "todos", size: "m", x: 32, y: 32 },
  { id: "system-status", size: "s", x: 368, y: 32, appearance: { material: "liquid-glass", opacity: 60, blur: 12 } },
];

const withWidgets = (widgets: DesktopWidgetItem[]): DesktopWidgetsSettings => ({
  enabled: true, monitorKey: MONITOR.key, locked: false, opacity: 84, widgets,
});

const themeSettings = (theme: "dark" | "light") => JSON.stringify({ ...DEFAULT_SETTINGS, islandMotion: "none", themeMode: theme });

localStorage.clear();
localStorage.setItem(LOCALE_STORAGE_KEY, params.get("locale") ?? "zh-CN");
localStorage.setItem("fuyu-settings", themeSettings(params.get("theme") === "light" ? "light" : "dark"));
localStorage.setItem(DESKTOP_WIDGETS_STORAGE_KEY, JSON.stringify(withWidgets(automated ? OLD_CARDS : GALLERY)));

localStorage.setItem("fuyu-todos", JSON.stringify([
  { id: "t1", title: "整理本周的设计评审意见", completed: false, createdAt: FIXED_NOW },
  { id: "t2", title: "Reply to the beta feedback thread", completed: false, createdAt: FIXED_NOW },
  ...(automated ? [] : [{ id: "t3", title: "预约牙医", completed: true, createdAt: FIXED_NOW }]),
]));

mockIPC((command) => {
  switch (command) {
    case "get_plugin_host_connection":
      return { enabled: false, port: null, token: null, generation: 0 };
    case "list_plugin_views":
      return { views: [], status: [] };
    case "get_builtin_plugins":
      return [];
    case "get_wallpapers":
      return desktopWallpapers.value;
    case "list_desktop_widget_monitors":
      return [MONITOR];
    case "get_system_stats":
      return { cpu: 0.24, memory: { used: 16.6 * 2 ** 30, total: 32 * 2 ** 30 }, network: { down: 128_000, up: 32_000 }, battery: null };
    case "get_calendar_snapshot":
      return { events: [], syncedAt: 0, sources: [] };
    default:
      return null;
  }
}, { shouldMockEvents: true });
mockWindows("desktop-widgets", "main");

const [{ DesktopWidgetsApp }, { ensureDesktopBuiltins }, { desktopWidgetSlot }] = await Promise.all([
  import("../../../src/desktop/ui/windows/desktop-widgets/DesktopWidgetsApp"),
  import("../../../src/desktop/ui/windows/island/slots/desktopBuiltins"),
  import("../../../src/desktop/ui/windows/desktop-widgets/desktopWidgetSlot"),
]);
await ensureDesktopBuiltins(["todos", "system-status", "month-calendar", "timer", "next-meeting"]);
desktopWidgetSlot.add({
  id: "narrow-probe",
  label: "Narrow",
  sizes: ["s"],
  defaultSize: "s",
  component: ({ width, height }) => (
    <div className="narrow-probe" style={{ width, height, fontSize: 13, fontWeight: 600 }}>
      128 × 96
    </div>
  ),
});
desktopWidgetSlot.add({
  id: "plain-probe",
  label: "Plain",
  sizes: ["m"],
  defaultSize: "m",
  allowCustomBackdrop: false,
  component: () => <div>Plain</div>,
});

const stage = document.getElementById("stage")!;
const results = document.getElementById("results")!;
stage.style.backgroundImage = `url("${WALLPAPER}")`;
const root = createRoot(stage);
const mount = () => root.render(
  <I18nProvider>
    <TodosGate>
      <DesktopWidgetsApp monitorKey={MONITOR.key} />
    </TodosGate>
  </I18nProvider>,
);

const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}

const stored = () => JSON.parse(localStorage.getItem(DESKTOP_WIDGETS_STORAGE_KEY) ?? "{}") as DesktopWidgetsSettings;
const appearanceOf = (id: string) => stored().widgets.find((item) => item.id === id)?.appearance;
const card = (id: string) => stage.querySelector<HTMLElement>(`[data-instance='${id}']`);
const must = <T,>(value: T | null | undefined, label: string): T => {
  if (value === null || value === undefined) throw new Error(`missing ${label}`);
  return value;
};

async function write(key: string, value: string) {
  await act(async () => {
    localStorage.setItem(key, value);
    window.dispatchEvent(new StorageEvent("storage", { key, newValue: value }));
  });
}

async function press(scope: HTMLElement, selector: string) {
  const button = must(scope.querySelector<HTMLButtonElement>(selector), selector);
  await act(async () => { button.click(); });
}

async function slide(scope: HTMLElement, label: string, value: number) {
  const input = must(scope.querySelector<HTMLInputElement>(`input[type='range'][aria-label='${label}']`), label);
  const setValue = must(Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set, "value setter");
  await act(async () => {
    setValue.call(input, String(value));
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

const canvas = document.createElement("canvas");
canvas.width = 1;
canvas.height = 1;
const paint = must(canvas.getContext("2d", { willReadFrequently: true }), "2d context");

function luminance(color: string, backdrop: string) {
  paint.fillStyle = backdrop;
  paint.fillRect(0, 0, 1, 1);
  paint.fillStyle = color;
  paint.fillRect(0, 0, 1, 1);
  const [r, g, b] = [...paint.getImageData(0, 0, 1, 1).data].map((channel) => {
    const value = channel / 255;
    return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function solidContrast(node: HTMLElement) {
  const style = getComputedStyle(node);
  const values = [luminance(style.color, style.backgroundColor), luminance(style.backgroundColor, "#808080")].sort((a, b) => b - a);
  return (values[0] + 0.05) / (values[1] + 0.05);
}

const guardOf = (id: string) =>
  Number(card(id)?.querySelector<HTMLElement>(".desktop-widget-backdrop__guard")?.style.opacity ?? 0);

async function checkOldCards() {
  const plain = must(card("todos"), "todos");
  const glass = must(card("system-status"), "system-status");
  check(
    !plain.dataset.preset && !glass.dataset.preset
      && [plain, glass].every((node) => getComputedStyle(node).borderTopLeftRadius === "18px" && getComputedStyle(node.querySelector(".desktop-widget-card__clip")!).padding === "12px 14px")
      && !stage.querySelector(".desktop-widget-backdrop__rim, .desktop-widget-backdrop__guard"),
    "老数据的卡片不套预设，圆角、内边距和玻璃层次不变",
  );
  check(
    appearanceOf("todos") === undefined && JSON.stringify(appearanceOf("system-status")) === JSON.stringify(OLD_CARDS[1].appearance),
    "打开画布不改写老数据的外观",
  );
}

async function checkPicking() {
  const node = must(card("todos"), "todos");
  await press(node, "[data-action='appearance']");
  const popover = must(node.querySelector<HTMLElement>(".desktop-widget-popover"), "popover");
  const chips = [...popover.querySelectorAll<HTMLButtonElement>("button[aria-pressed]")];
  check(
    chips.slice(0, 2).map((chip) => chip.textContent).join("|") === "iOS 实底|iOS 玻璃"
      && chips.every((chip) => (chip.getAttribute("aria-pressed") === "true") === (chip.dataset.material === "solid")),
    "两套 iOS 预设排在外观浮层最前面，默认都没选中",
  );

  await press(node, "[data-preset='ios-solid']");
  check(
    node.dataset.preset === "ios-solid" && JSON.stringify(appearanceOf("todos")) === JSON.stringify({ material: "solid", preset: "ios-solid", opacity: 100 })
      && Number.parseFloat(getComputedStyle(node).borderTopLeftRadius) >= 22,
    "一键套用 iOS 实底：换成大圆角实底并存下来",
  );
  await slide(node, "不透明度", 72);
  check(node.dataset.preset === "ios-solid" && appearanceOf("todos")?.opacity === 72, "套用 iOS 实底后仍可用不透明度滑条微调，预设不掉");

  await press(node, "[data-preset='ios-glass']");
  await until(() => node.querySelector(".desktop-widget-backdrop__wallpaper"));
  check(
    node.dataset.preset === "ios-glass" && node.dataset.material === "liquid-glass" && appearanceOf("todos")?.opacity === 26
      && Boolean(node.querySelector(".desktop-widget-backdrop__rim")),
    "一键套用 iOS 玻璃：液态玻璃加上边缘高光",
  );
  const tint = must(node.querySelector<HTMLElement>(".desktop-widget-backdrop__glass-tint"), "tint");
  await slide(node, "不透明度", 60);
  const at60 = getComputedStyle(tint).backgroundColor;
  await slide(node, "不透明度", 90);
  check(at60 !== getComputedStyle(tint).backgroundColor, "iOS 玻璃的不透明度滑条在高档位也有效果");
  await slide(node, "背景模糊", 36);
  check(
    node.dataset.preset === "ios-glass" && appearanceOf("todos")?.blur === 36
      && must(node.querySelector<HTMLElement>(".desktop-widget-backdrop__wallpaper"), "wallpaper").style.filter.includes("blur(36px)"),
    "iOS 玻璃的背景模糊滑条照常生效",
  );

  await press(node, "[data-preset='ios-solid']");
  await press(node, "[data-material='solid']");
  check(
    !node.dataset.preset && JSON.stringify(appearanceOf("todos")) === JSON.stringify({ material: "solid" })
      && getComputedStyle(node).borderTopLeftRadius === "18px",
    "点回「经典」就回到原来的外观，不留预设的不透明度",
  );
  await press(node, "[data-action='appearance']");
}

async function checkOwnLook() {
  const node = must(card("system-status"), "system-status");
  const own = JSON.stringify(OLD_CARDS[1].appearance);
  await press(node, "[data-action='appearance']");
  await press(node, "[data-preset='ios-glass']");
  await slide(node, "不透明度", 90);
  await press(node, "[data-preset='ios-solid']");
  await press(node, "[data-material='liquid-glass']");
  check(JSON.stringify(appearanceOf("system-status")) === own, "调过的卡片试完预设点回原材质，自己的不透明度和模糊还在");
  await press(node, "[data-preset='ios-glass']");
  await press(node, "[data-action='appearance']");
  await press(node, "[data-action='appearance']");
  await press(node, "[data-material='liquid-glass']");
  check(JSON.stringify(appearanceOf("system-status")) === JSON.stringify({ material: "liquid-glass" }), "关掉外观浮层以后，以当时的预设为准，不再还原");
  await press(node, "[data-action='appearance']");
}

const fillAlpha = (node: HTMLElement) => Number(/, ([\d.]+)\)$/.exec(getComputedStyle(node).backgroundColor)?.[1] ?? 1);

async function checkRestrictedCard() {
  await write(DESKTOP_WIDGETS_STORAGE_KEY, JSON.stringify(withWidgets([
    { id: "plain-probe", size: "m", x: 32, y: 32, appearance: LOOKS["ios-glass"] },
  ])));
  const node = must(await until(() => card("plain-probe")), "plain-probe");
  await press(node, "[data-action='appearance']");
  check(
    !node.dataset.preset && !node.querySelector("[data-preset='ios-glass']") && Boolean(node.querySelector("[data-preset='ios-solid']")),
    "不许换背景的组件只给 iOS 实底，存着的 iOS 玻璃退回普通实底",
  );
  const slider = must(node.querySelector<HTMLInputElement>("input[aria-label='不透明度']"), "opacity slider");
  check(fillAlpha(node) === 0.84 && slider.value === "84", "退回的实底用全局不透明度，不留 iOS 玻璃的 26%");
  await slide(node, "不透明度", 26);
  check(fillAlpha(node) === 0.26 && slider.value === "26", "退回实底后自己调成 26% 照样算数");
}

async function checkGallery(theme: "dark" | "light") {
  const name = theme === "dark" ? "深色" : "浅色";
  await write("fuyu-settings", themeSettings(theme));
  await until(() => stage.querySelector(".desktop-widgets-root")?.classList.contains("island-light") === (theme === "light"));
  const cards = GALLERY.map((item) => must(card(item.id), item.id));
  const contrast = Math.min(...cards.filter((node) => node.dataset.preset === "ios-solid").map(solidContrast));
  check(contrast >= 7, `${name}：iOS 实底上的文字对比度不低于 7:1`);
  const overflowing = cards.filter((node) => {
    const body = must(node.querySelector<HTMLElement>(".desktop-widget-card__body"), "body");
    return body.scrollWidth > body.clientWidth + 1 || body.scrollHeight > body.clientHeight + 1;
  });
  check(overflowing.length === 0, `${name}：两套预设从 128×96 到 320×272 内容都不溢出${overflowing.map((node) => ` ${node.dataset.instance}`).join("")}`);
  const dim = guardOf("month-calendar#ios-solid");
  const glass = guardOf("timer#ios-glass");
  check(dim === 0 && (theme === "dark" ? glass >= 0.3 : glass === 0), `${name}：iOS 玻璃按背后壁纸的明暗补底色`);
}

async function checkNarrowPopover(locale: string) {
  const node = must(card("narrow-probe#ios-glass"), "narrow card");
  await press(node, "[data-action='appearance']");
  const popover = must(node.querySelector<HTMLElement>(".desktop-widget-popover"), "popover");
  const chips = [...popover.querySelectorAll<HTMLElement>("[data-preset]")];
  const edge = popover.getBoundingClientRect().right;
  check(
    chips.length === 2 && popover.scrollWidth <= popover.clientWidth && chips.every((chip) => chip.getBoundingClientRect().right <= edge),
    `${locale}：最窄的卡片里预设按钮不横向溢出`,
  );
  await press(node, "[data-action='appearance']");
}

async function run() {
  try {
    await act(async () => { mount(); });
    await until(() => card("todos") && card("system-status")?.querySelector(".desktop-widget-backdrop__wallpaper"));
    await checkOldCards();
    await checkPicking();
    await checkOwnLook();
    await checkRestrictedCard();
    await runGlassChecks({ check, card, solidContrast, showCards: (cards) => write(DESKTOP_WIDGETS_STORAGE_KEY, JSON.stringify(withWidgets(cards))), writeSettings: (value) => write("fuyu-settings", value) });
    await write(DESKTOP_WIDGETS_STORAGE_KEY, JSON.stringify(withWidgets(GALLERY)));
    await until(() => stage.querySelectorAll("[data-preset='ios-glass'] .desktop-widget-backdrop__wallpaper").length === GALLERY.length / 2);
    await checkGallery("light");
    await checkGallery("dark");
    await checkNarrowPopover("中文");
    await write(LOCALE_STORAGE_KEY, "en");
    await checkNarrowPopover("英文");
    await write(LOCALE_STORAGE_KEY, "zh-CN");
    const audited = GALLERY.filter((item) => item.widgetId !== "month-calendar");
    await write(DESKTOP_WIDGETS_STORAGE_KEY, JSON.stringify(withWidgets(audited)));
    await until(() => stage.querySelectorAll(".desktop-widget-card").length === audited.length);
    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

if (automated) {
  await run();
  followLightAudit({ themeMode: "light" });
} else {
  mount();
  results.textContent = "";
}
