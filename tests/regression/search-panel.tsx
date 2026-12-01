import "../../src/styles/tokens.css";
import { act, StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";
import { searchV1, type SearchQueryItem } from "@fuyu/plugin-services";
import { I18nProvider } from "../../src/i18n";
import { windowServices } from "../../src/features/plugin-kernel/services";
import { SearchPanel } from "../../src/features/search/SearchPanel";
import { SEARCH_USAGE_KEY } from "../../src/features/search/storage";

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
localStorage.removeItem(SEARCH_USAGE_KEY);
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
];
const CATALOG = [
  { source: "launcher", id: "wechat", title: "微信", icon: "app-window", dedupe: "/apps/wechat" },
  { source: "launcher", id: "code", title: "Visual Studio Code", icon: "app-window" },
  { source: "commands", id: "weather#now", title: "查看天气", subtitle: "天气 · Alt+W", icon: "zap" },
  { source: "todos", id: "t1", title: "写周报", subtitle: "工作" },
  { source: "actions", id: "local/github01", title: "用 GitHub 搜", subtitle: "在 GitHub 上搜代码 · gh …", icon: "globe", keyword: "gh", dedupe: "action:local/github01" },
  { source: "actions", id: "local/shout002", title: "大写", subtitle: "喊 …", icon: "wand", keyword: "喊", dedupe: "action:local/shout002" },
];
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
let reopen: () => void = () => undefined;

function Page({ frame }: { frame: string }) {
  const [openedAt, setOpenedAt] = useState(1);
  if (frame === "dark") reopen = () => setOpenedAt((value) => value + 1);
  return (
    <div style={{ height: "100%" }}>
      <SearchPanel visible openedAt={openedAt} query="" collapse={() => collapsed.push(frame)} openPage={(page) => opened.push(page)} />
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
  check(await until(() => status() === "没有找到「zzzzqq」"), "没有结果时写明");
  check(await key("Escape") && input().value === "", "有字时 Esc 先清空，不收起岛");
  check(!(await key("Escape")), "空框再按 Esc 交给岛收起");

  await type("wx");
  await until(() => titles()[0] === "微信");
  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
}
