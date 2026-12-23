import { loadPinyin } from "../../../src/desktop/ui/lib/pinyin/pinyin";
import "../../../src/desktop/ui/styles/tokens.css";
import { act, StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";
import { askV1, searchV1, type SearchQueryItem } from "@fuyu/plugin-services";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { windowServices } from "../../../src/desktop/ui/features/plugin-kernel/services";
import { SearchPanel } from "../../../src/desktop/ui/features/search/SearchPanel";
import { SEARCH_FALLBACKS_KEY } from "../../../src/desktop/ui/features/search/fallbackStorage";
import type { MarketFocusTarget } from "../../../src/desktop/ui/features/search/marketTarget";
import { SEARCH_PINS_KEY, SEARCH_USAGE_KEY } from "../../../src/desktop/ui/features/search/storage";

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
localStorage.removeItem(SEARCH_USAGE_KEY);
localStorage.removeItem(SEARCH_PINS_KEY);
localStorage.removeItem(SEARCH_FALLBACKS_KEY);
const copied: string[] = [];
Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (text: string) => void copied.push(text) } });

const label = (zh: string, en: string) => ({ "zh-CN": zh, en });
const source = (id: string, zh: string, en: string, order: number, keyword: string | null = null) => ({
  id, label: label(zh, en), icon: null, keyword, keywordTaken: false, order, kind: "catalog" as const, lastError: null, lastMs: null,
});
const SOURCES = [
  source("launcher", "应用", "Apps", 10),
  source("commands", "命令", "Commands", 40),
  source("todos", "待办", "Todos", 60),
  { ...source("files", "文件", "Files", 70, "f"), kind: "query" as const },
  { ...source("calc", "计算", "Calculator", 80), kind: "query" as const },
  { ...source("actions", "动作", "Actions", 50), kind: "both" as const },
  source("market", "插件市场", "Plugin market", 75, "m"),
];
const CATALOG = [
  { source: "launcher", id: "wechat", title: "微信", icon: "app-window", dedupe: "/apps/wechat" },
  { source: "launcher", id: "code", title: "Visual Studio Code", icon: "app-window" },
  { source: "commands", id: "weather#now", title: "查看天气", subtitle: "天气 · Alt+W", icon: "zap" },
  { source: "todos", id: "t1", title: "写周报", subtitle: "工作" },
  { source: "actions", id: "local/github01", title: "用 GitHub 搜", subtitle: "在 GitHub 上搜代码 · gh …", icon: "globe", keyword: "gh", dedupe: "action:local/github01" },
  { source: "actions", id: "local/shout002", title: "大写", subtitle: "喊 …", icon: "wand", keyword: "喊", dedupe: "action:local/shout002" },
  { source: "market", id: "category:developer", title: "插件市场 · 开发", subtitle: "3 个插件", icon: "store", keywords: ["开发", "developer", "插件市场", "market"] },
  { source: "market", id: "plugin:@fuyu/stock", title: "自选股", subtitle: "在岛上看自选股", icon: "store", keywords: ["股票", "stock", "插件市场"] },
  { source: "launcher", id: "extra1", title: "备忘录 1", icon: "app-window" },
  { source: "launcher", id: "extra2", title: "备忘录 2", icon: "app-window" },
  { source: "launcher", id: "extra3", title: "备忘录 3", icon: "app-window" },
  { source: "launcher", id: "extra4", title: "备忘录 4", icon: "app-window" },
  { source: "launcher", id: "extra5", title: "备忘录 5", icon: "app-window" },
  { source: "launcher", id: "extra6", title: "备忘录 6", icon: "app-window" },
  { source: "launcher", id: "extra7", title: "备忘录 7", icon: "app-window" },
  { source: "launcher", id: "extra8", title: "备忘录 8", icon: "app-window" },
];
let releaseMemo: () => void = () => undefined;
const queries: Array<{ text: string; source: string | null }> = [];
const runs: string[] = [];
const actionInputs: string[] = [];
const provider = windowServices.provide(searchV1, {
  open: async () => ({ opened: true as const }),
  sources: async () => ({ sources: SOURCES }),
  catalog: async () => ({ sources: SOURCES, items: CATALOG }),
  query: async ({ seq, text, source: scoped }) => {
    if (!text) return { seq, items: [], pending: [] };
    queries.push({ text, source: scoped ?? null });
    if (text === "make it loud") return { seq, items: [{ source: "actions", id: "local/shout002", title: "大写", subtitle: "喊 …", icon: "wand", score: 0.65, dedupe: "action:local/shout002" }], pending: [] };
    if (/^\d+\s*\+\s*\d+$/.test(text)) return { seq, items: [{ source: "calc", id: "sum", title: `${text} = 2`, score: 1, icon: "calculator" }], pending: [] };
    if (text === "备忘录") {
      releaseMemo = () => provider.emit("results", { seq, source: "files", items: [{ source: "files", id: "/docs/memo", title: "备忘录", score: 1, icon: "file" }] });
      return { seq, items: [], pending: ["files"] };
    }
    if (text.startsWith("rep")) {
      window.setTimeout(() => {
        const items: SearchQueryItem[] = [{ source: "files", id: "/docs/report.pdf", title: "report.pdf", subtitle: "/docs", score: 0.9, icon: "file" }];
        provider.emit("results", { seq, source: "files", items });
      }, 300);
      return { seq, items: [], pending: ["files"] };
    }
    return { seq, items: [], pending: [] };
  },
  run: async ({ source: from, id, text }) => {
    runs.push(`${from}:${id}`);
    if (id === pageOpener) leaveSearch(true);
    if (from === "actions") actionInputs.push(text ?? "");
    if (from === "actions" && id === "local/shout002" && /\d/.test(text ?? "")) return { keepOpen: true, message: "「大写」用不了这段文字", page: null, copy: null };
    if (from === "actions" && id === "local/shout002") return { keepOpen: true, message: null, page: null, copy: null };
    if (from === "calc") return { keepOpen: false, message: null, page: null, copy: "2" };
    if (from === "todos") return { keepOpen: false, message: null, page: "todo", copy: null };
    return { keepOpen: false, message: null, page: null, copy: null };
  },
}, { owner: "search" });

const collapsed: string[] = [];
const opened: string[] = [];
const asked: string[] = [];
const marketTargets: MarketFocusTarget[] = [];
windowServices.provide(askV1, {
  open: async ({ text }) => {
    asked.push(text ?? "");
    return { opened: true as const };
  },
}, { owner: "ask" });
let reopen: () => void = () => undefined;
let leaveSearch: (left: boolean) => void = () => undefined;
let pageOpener: string | null = null;

function Page({ frame }: { frame: string }) {
  const [openedAt, setOpenedAt] = useState(1);
  const [left, setLeft] = useState(false);
  if (frame === "dark") {
    reopen = () => setOpenedAt((value) => value + 1);
    leaveSearch = setLeft;
  }
  return (
    <div style={{ height: "100%" }}>
      <SearchPanel
        visible={!left}
        openedAt={openedAt}
        query=""
        collapse={() => collapsed.push(frame)}
        openPage={(page) => opened.push(page)}
        openMarket={(target) => marketTargets.push(target ?? {})}
      />
    </div>
  );
}

const pages = document.getElementById("pages")!;
for (const light of [true, false]) {
  const wrap = document.createElement("div");
  wrap.innerHTML = `<p class="caption">${light ? "浅色岛" : "深色岛"}</p>`;
  const stage = document.createElement("main");
  stage.className = `stage${light ? " island-light" : ""}`;
  stage.id = light ? "light" : "dark";
  const island = document.createElement("section");
  island.className = "island";
  island.style.setProperty("--island-ink-rgb", light ? "24, 24, 30" : "241, 240, 246");
  island.style.setProperty("--island-background-color", light ? "#f2f2f5" : "#000000");
  const host = document.createElement("div");
  island.append(host);
  stage.append(island);
  wrap.append(stage);
  pages.append(wrap);
  await act(async () => { createRoot(host).render(<StrictMode><I18nProvider><Page frame={stage.id} /></I18nProvider></StrictMode>); });
}

const results = document.getElementById("results")!;
const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const $ = (selector: string) => document.querySelector<HTMLElement>(`#dark ${selector}`);
const input = () => $(".search-panel__input") as HTMLInputElement;
const titles = () => [...document.querySelectorAll<HTMLElement>("#dark .search-panel__title")].map((item) => item.textContent);
const status = () => $(".search-panel__status")?.textContent ?? "";
const selected = () => $(".search-panel__row--selected .search-panel__title")?.textContent ?? null;
const pause = (ms: number) => act(async () => { await new Promise((done) => setTimeout(done, ms)); });
async function until(condition: () => boolean, ms = 3000) {
  for (let waited = 0; waited < ms && !condition(); waited += 50) await pause(50);
  return condition();
}
const type = (value: string) => act(async () => {
  const field = input();
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, value);
  field.dispatchEvent(new Event("input", { bubbles: true }));
});
const key = (name: string) => act(async () => {
  const event = new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true });
  input().dispatchEvent(event);
  return event.defaultPrevented;
});

try {
  check(await until(() => document.activeElement === input()), "打开后光标在搜索框里");
  check(status() === "输入几个字开始搜，拼音首字母也行" && titles().length === 0, "没用过任何结果时空框只给提示");
  check($(".search-panel__hint")?.textContent?.includes("回车执行"), "底部写明按键");

  check(await act(async () => loadPinyin()), "拼音库加载完成");
  await type("wx");
  check(await until(() => titles()[0] === "微信"), "拼音首字母 wx 找到微信");
  await type("weixin");
  check(await until(() => titles()[0] === "微信"), "全拼 weixin 找到微信");
  await type("vsc");
  check(await until(() => titles()[0] === "Visual Studio Code"), "英文单词首字母 vsc 找到 Visual Studio Code");
  await type("tianqi");
  check(await until(() => titles()[0] === "查看天气") && $(".search-panel__source")?.textContent === "命令", "插件命令按拼音找到，右侧写来源");

  await type("wx");
  await until(() => titles()[0] === "微信");
  await key("Enter");
  check(await until(() => runs.includes("launcher:wechat")) && collapsed.includes("dark") && input().value === "", "回车执行选中的结果，执行完清空并收起岛");
  check(JSON.parse(localStorage.getItem(SEARCH_USAGE_KEY) ?? "{}").version === 1, "用过的结果记进 fuyu-search-usage");
  await act(async () => { reopen(); });
  check(await until(() => titles()[0] === "微信") && $(".search-panel__heading")?.textContent === "最近用过", "再打开时空框列出最近用过的");

  await type("rep");
  check(await until(() => status() === "还在找…"), "慢的来源没回来前写还在找");
  check(await until(() => titles().includes("report.pdf")), "慢的来源晚到的结果补进列表");

  await type("备忘录");
  await until(() => titles().includes("备忘录 2") && queries.some((query) => query.text === "备忘录"));
  await key("ArrowDown");
  const pickedMemo = selected();
  await act(async () => { releaseMemo(); });
  check(await until(() => titles()[0] === "备忘录") && pickedMemo !== null && selected() === pickedMemo, "晚到的结果排到前面时选中的还是原来那条");

  await type("f rep");
  check(await until(() => $(".search-panel__scope")?.textContent === "只搜文件") && await until(() => queries.some((query) => query.text === "rep" && query.source === "files")), "来源关键字 f 只搜文件，前面出现范围标签");

  await type("1+1");
  check(await until(() => titles()[0] === "1+1 = 2"), "算式直接给出结果");
  await key("Enter");
  check(await until(() => copied.includes("2")), "回车把计算结果复制到剪贴板");

  await type("zhoubao");
  await until(() => titles()[0] === "写周报");
  await key("Enter");
  check(await until(() => opened.includes("todo")), "待办结果打开待办页");

  await type("");
  check(await until(() => titles().length === 2 && titles()[0] === "写周报"), "最近用过的按时间排，新的在前");
  const first = selected();
  await key("ArrowDown");
  check(selected() !== first && selected() === titles()[1], "↓ 选下一条");
  await key("ArrowUp");
  check(selected() === first, "↑ 回到上一条");

  const collapsedBefore = collapsed.length;
  await type("gh tauri");
  check(await until(() => titles()[0] === "用 GitHub 搜" && titles().length === 1), "动作的触发词 gh 加空格只列这个动作");
  await key("Enter");
  check(await until(() => actionInputs[actionInputs.length - 1] === "tauri") && collapsed.length === collapsedBefore + 1, "回车把触发词后面的文字交给动作运行，跑完收起");
  await type("喊 hello");
  check(await until(() => titles()[0] === "大写"), "中文触发词也认");
  await type("make it loud");
  check(await until(() => titles().includes("大写")), "输入的文字对得上动作的 accepts.match 时动作出现在结果里");
  const shown = collapsed.length;
  await until(() => selected() === "大写");
  await key("Enter");
  check(await until(() => actionInputs[actionInputs.length - 1] === "make it loud") && collapsed.length === shown && input().value === "make it loud", "动作还要问参数或确认时搜索页不收起，交给岛上的动作页");
  await type("喊 Hello 42");
  await until(() => titles()[0] === "大写");
  await key("Enter");
  check(await until(() => status() === "「大写」用不了这段文字") && collapsed.length === shown, "文字不合动作的要求时在底部说明，不收起");

  await type("zzzzqq");
  check(status() === "还在找…", "刚敲完字、来源还没答时写还在找，不先说没有找到");
  check(await until(() => status() === "没有找到「zzzzqq」"), "没有结果时写明");
  check(await key("Escape") && input().value === "", "有字时 Esc 先清空，不收起岛");
  check(!(await key("Escape")), "空框再按 Esc 交给岛收起");

  const pinnedTitles = () => [...document.querySelectorAll<HTMLElement>("#dark .search-pinned__title")].map((item) => item.textContent);
  const pinnedSlots = () => [...document.querySelectorAll<HTMLElement>("#dark .search-pinned__slot")].map((item) => item.textContent);

  await type("wx");
  await until(() => titles()[0] === "微信");
  await act(async () => {
    $(".search-panel__row")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 40, clientY: 60 }));
  });
  check(await until(() => document.querySelectorAll("#dark .search-menu__item").length === 2), "右键结果行弹出菜单");
  await act(async () => {
    [...document.querySelectorAll<HTMLButtonElement>("#dark .search-menu__item")].find((button) => button.textContent?.includes("固定"))?.click();
  });
  check(JSON.parse(localStorage.getItem(SEARCH_PINS_KEY) ?? "{}").items?.length === 1, "右键固定写入 fuyu-search-pins");

  await type("vsc");
  await until(() => titles()[0] === "Visual Studio Code");
  await act(async () => {
    $(".search-panel__pin")!.click();
  });
  check($(".search-panel__pin")?.getAttribute("aria-pressed") === "true", "行内按钮可固定第二项");

  await type("");
  check(await until(() => pinnedTitles().length === 2 && pinnedTitles()[0] === "微信" && pinnedTitles()[1] === "Visual Studio Code"), "空框下展示快捷固定栏，依次列出已固定项");
  check(pinnedSlots().join(",") === "1,2", "固定栏标出 1~9 槽位编号");

  await type("wx");
  check(await until(() => pinnedTitles().length === 0), "输入关键词时隐藏快捷固定栏");
  await type("");
  check(await until(() => pinnedTitles().length === 2), "清空后快捷固定栏重新出现");

  let leakedAltDigit = 0;
  const leakSpy = () => { leakedAltDigit += 1; };
  window.addEventListener("keydown", leakSpy);
  const runsBeforeAlt1 = runs.length;
  await act(async () => {
    input().dispatchEvent(new KeyboardEvent("keydown", { key: "1", code: "Digit1", altKey: true, bubbles: true, cancelable: true }));
  });
  window.removeEventListener("keydown", leakSpy);
  check(await until(() => runs.length === runsBeforeAlt1 + 1 && runs[runs.length - 1] === "launcher:wechat"), "Alt+1 直接执行第 1 个固定项");
  check(leakedAltDigit === 0, "命中已固定槽位时拦截事件冒泡，不触发岛屿切页");

  const shelfItems = [...document.querySelectorAll<HTMLLIElement>("#dark .search-pinned__item")];
  await act(async () => {
    const dt = new DataTransfer();
    shelfItems[1].dispatchEvent(new DragEvent("dragstart", { bubbles: true, cancelable: true, dataTransfer: dt }));
    shelfItems[0].dispatchEvent(new DragEvent("dragover", { bubbles: true, cancelable: true, dataTransfer: dt }));
    shelfItems[0].dispatchEvent(new DragEvent("drop", { bubbles: true, cancelable: true, dataTransfer: dt }));
    shelfItems[1].dispatchEvent(new DragEvent("dragend", { bubbles: true, cancelable: true, dataTransfer: dt }));
  });
  check(await until(() => pinnedTitles()[0] === "Visual Studio Code" && pinnedTitles()[1] === "微信"), "拖拽重排更新固定栏顺序");
  check(JSON.parse(localStorage.getItem(SEARCH_PINS_KEY) ?? "{}").items?.[0]?.id === "code", "拖拽后的顺序持久化到 fuyu-search-pins");

  const runsBeforeAlt1AfterDrag = runs.length;
  await act(async () => {
    input().dispatchEvent(new KeyboardEvent("keydown", { key: "1", code: "Digit1", altKey: true, bubbles: true, cancelable: true }));
  });
  check(await until(() => runs.length === runsBeforeAlt1AfterDrag + 1 && runs[runs.length - 1] === "launcher:code"), "重排后 Alt+1 执行新的第 1 项");

  await act(async () => {
    document.querySelectorAll<HTMLLIElement>("#dark .search-pinned__item")[0].dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 40, clientY: 60 }));
  });
  await act(async () => {
    [...document.querySelectorAll<HTMLButtonElement>("#dark .search-menu__item")].find((button) => button.textContent?.includes("右移"))?.click();
  });
  check(await until(() => pinnedTitles()[0] === "微信" && pinnedTitles()[1] === "Visual Studio Code"), "固定栏右键菜单支持右移重排");

  for (let i = 1; i <= 7; i += 1) {
    await type(`备忘录 ${i}`);
    await until(() => titles()[0] === `备忘录 ${i}`);
    await act(async () => { $(".search-panel__pin")!.click(); });
  }
  await type("备忘录 8");
  await until(() => titles()[0] === "备忘录 8");
  await act(async () => { $(".search-panel__pin")!.click(); });
  check(await until(() => status() === "最多固定 9 项，请先取消一项"), "超过 9 项固定时给出上限提示");

  await type("");
  await until(() => pinnedTitles().length === 9);
  while (document.querySelectorAll("#dark .search-pinned__unpin").length > 0) {
    await act(async () => { document.querySelector<HTMLButtonElement>("#dark .search-pinned__unpin")!.click(); });
    await pause(20);
  }
  check(await until(() => pinnedTitles().length === 0 && JSON.parse(localStorage.getItem(SEARCH_PINS_KEY) ?? "{}").items?.length === 0), "点击取消固定按钮清空固定栏并更新存储");

  await type("m dev");
  check(await until(() => $(".search-panel__scope")?.textContent === "只搜插件市场" && titles()[0] === "插件市场 · 开发"), "触发词 m 直达插件市场分类");
  await key("Enter");
  check(await until(() => marketTargets[marketTargets.length - 1]?.category === "developer"), "回车打开设置窗口插件市场对应分类");

  await type("zixuangu");
  check(await until(() => titles()[0] === "自选股"), "拼音搜到插件市场里的插件");
  await key("Enter");
  check(await until(() => marketTargets[marketTargets.length - 1]?.detail === "@fuyu/stock"), "回车直达插件市场详情");

  await type("zzzzqq");
  check(await until(() => titles().includes("交给岛上快问「zzzzqq」") && titles().includes("在插件市场搜「zzzzqq」")), "无结果时自动展示默认兜底搜索项");
  await key("ArrowDown");
  await key("Enter");
  check(await until(() => asked[asked.length - 1] === "zzzzqq"), "兜底搜索支持键盘选定并交给岛上快问");

  await type("zzzzqq");
  await until(() => titles().includes("在插件市场搜「zzzzqq」"));
  await key("ArrowDown");
  await key("ArrowDown");
  await key("Enter");
  check(await until(() => marketTargets[marketTargets.length - 1]?.query === "zzzzqq"), "兜底搜索支持带搜索词直达插件市场");

  await type("GitHub");
  await until(() => titles()[0] === "用 GitHub 搜");
  await act(async () => {
    $(".search-fallback__action")!.click();
  });
  check(
    JSON.parse(localStorage.getItem(SEARCH_FALLBACKS_KEY) ?? "{}").items?.some((item: { id?: string }) => item.id === "local/github01"),
    "结果行一键加入兜底搜索并持久化到 fuyu-search-fallbacks",
  );
  await type("zzzzqq");
  check(await until(() => titles().includes("用 GitHub 搜")), "自定义加入的动作出现在兜底搜索列表里");
  await act(async () => {
    const rows = [...document.querySelectorAll<HTMLLIElement>("#dark .search-fallback__row")];
    rows.find((row) => row.textContent?.includes("用 GitHub 搜"))?.querySelector<HTMLButtonElement>(".search-fallback__action")?.click();
  });
  check(await until(() => !titles().includes("用 GitHub 搜")), "兜底行按钮可移出自定义兜底项");

  const collapsedBeforePage = collapsed.length;
  const runsBeforePage = runs.length;
  pageOpener = "weather#now";
  await type("tianqi");
  await until(() => titles()[0] === "查看天气");
  await key("Enter");
  await until(() => runs.length === runsBeforePage + 1);
  await act(async () => { await new Promise((resolve) => setTimeout(resolve, 100)); });
  check(runs[runs.length - 1] === "commands:weather#now" && collapsed.length === collapsedBeforePage, "命令自己把岛切到别的页面后，搜索不再把岛收起");
  pageOpener = null;
  await act(async () => { leaveSearch(false); });

  await type("wx");
  await until(() => titles()[0] === "微信");
  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
}
