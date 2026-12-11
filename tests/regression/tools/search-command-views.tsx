import "../../../src/desktop/ui/styles/tokens.css";
import { actionCalls, closed, viewCalls } from "./searchViewMocks";
import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider, LOCALE_STORAGE_KEY, preloadI18n } from "../../../src/desktop/ui/i18n";
import { isMacOS } from "../../../src/desktop/ui/lib/platform";
import { SearchPanel } from "../../../src/desktop/ui/features/search/SearchPanel";
import { SEARCH_FALLBACKS_KEY } from "../../../src/desktop/ui/features/search/fallbackStorage";
import { SEARCH_PINS_KEY, SEARCH_USAGE_KEY } from "../../../src/desktop/ui/features/search/storage";

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
for (const key of [SEARCH_USAGE_KEY, SEARCH_PINS_KEY, SEARCH_FALLBACKS_KEY]) localStorage.removeItem(key);
const copied: string[] = [];
Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (text: string) => void copied.push(text) } });

const FRAMES = [
  { id: "dark", light: false, width: 560, locale: "zh-CN", caption: "深色岛 · 中文" },
  { id: "light", light: true, width: 560, locale: "en", caption: "Light island · English" },
  { id: "narrow", light: false, width: 340, locale: "zh-CN", caption: "窄窗口 · 中文" },
] as const;

const pages = document.getElementById("pages")!;
for (const frame of FRAMES) {
  localStorage.setItem(LOCALE_STORAGE_KEY, frame.locale);
  await preloadI18n(frame.locale, null);
  const wrap = document.createElement("div");
  wrap.innerHTML = `<p class="caption">${frame.caption}</p>`;
  const stage = document.createElement("main");
  stage.className = `stage${frame.light ? " island-light" : ""}`;
  stage.id = frame.id;
  const island = document.createElement("section");
  island.className = "island";
  island.style.width = `${frame.width}px`;
  island.style.setProperty("--island-ink-rgb", frame.light ? "24, 24, 30" : "241, 240, 246");
  island.style.setProperty("--island-background-color", frame.light ? "#f2f2f5" : "#000000");
  const host = document.createElement("div");
  island.append(host);
  stage.append(island);
  wrap.append(stage);
  pages.append(wrap);
  await act(async () => {
    createRoot(host).render(<StrictMode><I18nProvider><SearchPanel visible openedAt={1} query="" collapse={() => undefined} openPage={() => undefined} /></I18nProvider></StrictMode>);
  });
}
localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");

const results = document.getElementById("results")!;
const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const pause = (ms: number) => act(async () => { await new Promise((done) => setTimeout(done, ms)); });
async function until(condition: () => boolean, ms = 3000) {
  for (let waited = 0; waited < ms && !condition(); waited += 50) await pause(50);
  return condition();
}

function frameOf(id: string) {
  const $ = (selector: string) => document.querySelector<HTMLElement>(`#${id} ${selector}`);
  const all = (selector: string) => [...document.querySelectorAll<HTMLElement>(`#${id} ${selector}`)];
  const input = () => $(".search-panel__input") as HTMLInputElement;
  const type = (value: string) => act(async () => {
    const field = input();
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, value);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
  const key = (name: string, mod = false, shift = false) => act(async () => {
    const target = (document.activeElement && $(".search-view")?.contains(document.activeElement) ? document.activeElement : null) ?? $(".search-view") ?? input();
    target.dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true, metaKey: mod && isMacOS, ctrlKey: mod && !isMacOS, shiftKey: shift }));
  });
  const titles = () => all(".search-panel__title").map((item) => item.textContent ?? "");
  const open = async (title: string, query: string) => {
    await type(query);
    await until(() => titles()[0] === title);
    await key("Enter");
    return until(() => $(".search-view .search-view__list, .search-view .search-view__grid-scroll, .search-view .search-view__scroll") !== null && !$(".search-view__loading"));
  };
  const status = () => $(".search-view .search-panel__status")?.textContent ?? "";
  const fits = (selector: string) => {
    const over = all(selector).filter((node) => node.scrollWidth > node.clientWidth + 1);
    if (over.length > 0) messages.push(`overflow ${selector}: ${over.map((node) => `${node.scrollWidth}>${node.clientWidth}`).join(", ")}`);
    return over.length === 0;
  };
  return { $, all, input, type, key, titles, open, status, fits };
}

try {
  const dark = frameOf("dark");
  check(await dark.open("列表视图", "列表"), "视图命令回车打开视图，而不是执行 run");
  check(viewCalls[0]?.command === "list" && viewCalls[0].query === "", "打开视图时向插件要 list 命令的视图，搜索框文字不带过去");
  check(dark.all(".search-view__heading").map((node) => node.textContent).join("|") === "最近|更多", "列表按节画出标题");
  check(dark.$(".search-view__tone--success")?.textContent === "OK" && dark.$(".search-view__tone--warning") !== null, "右侧附件按 tone 上色");
  check(dark.$(".search-view__hint-actions")?.textContent === `${isMacOS ? "⌘" : "Ctrl+"}K 动作`, "底部提示动作面板的快捷键");

  await dark.key("ArrowDown");
  check(dark.$(".search-panel__row--selected .search-panel__title")?.textContent === "Beta", "↓ 跨节选下一条");
  await dark.type("second");
  check(await until(() => dark.titles().join() === "Beta"), "宿主按关键词过滤条目");
  await dark.type("");

  await dark.key("k", true);
  check(await until(() => dark.$(".search-view__actions") !== null), "Ctrl/⌘+K 打开动作面板");
  check(dark.all(".search-view__action-title").length === 4 && dark.$(".search-view__action--destructive")?.textContent?.includes("删除"), "动作面板列出选中项的全部动作，危险动作标红");
  await act(async () => { dark.$(".search-view__actions-list")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true })); });
  check(await until(() => actionCalls.some((call) => call.action === "open" && (call.item as { id: string }).id === "alpha")), "动作面板回车执行主动作，带上选中项");
  check(dark.$(".search-view__actions") === null, "执行后动作面板关上");

  await dark.key("c", true);
  check(await until(() => copied.includes("name:alpha")) && !actionCalls.some((call) => call.action === "copy"), "带 copy 的快捷键由宿主直接复制，不发给插件");
  check(await until(() => dark.status() === "已复制"), "复制后底部提示");

  await dark.key("k", true);
  await until(() => dark.$(".search-view__actions") !== null);
  await act(async () => { dark.all(".search-view__action").find((node) => node.textContent?.includes("删除"))!.click(); });
  check(await until(() => dark.$(".search-view__confirm") !== null) && !actionCalls.some((call) => call.action === "delete"), "带 confirm 的动作先弹确认");
  await act(async () => { dark.$(".search-view__button--destructive")!.click(); });
  check(await until(() => actionCalls.some((call) => call.action === "delete")), "确认后才发给插件");

  await dark.key("d", true);
  check(await until(() => dark.$(".search-view__markdown h5")?.textContent === "条目 alpha"), "push 打开详情视图，画出 Markdown");
  check(dark.$(".search-view__meta-label")?.textContent === "编号" && dark.$(".search-view__title")?.textContent === "详情 alpha", "详情带元数据和导航标题");
  await dark.key("Enter");
  check(await until(() => dark.$(".search-view__markdown")?.textContent?.includes("流式追加的一段") === true), "viewUpdated 的 appendMarkdown 流式接在正文后面");
  await dark.key("Escape");
  check(await until(() => dark.titles().includes("Alpha")) && closed.length > 0, "Esc 退一层回到列表，并通知插件关掉那一层");
  await dark.key("Escape");
  check(await until(() => dark.$(".search-view") === null && document.activeElement === dark.input()), "栈底再按 Esc 回到统一搜索");

  check(await dark.open("网格视图", "网格"), "打开网格视图");
  check(dark.all(".search-view__cell").length === 5 && dark.$(".search-view__grid-scroll")?.style.getPropertyValue("--search-view-columns") === "4", "网格按列数画出每一格");
  const swatches = dark.all(".search-view__swatch");
  check(swatches[0].style.getPropertyValue("--search-view-swatch") === "#e5484d" && swatches[2].style.getPropertyValue("--search-view-swatch") === "", "颜色格只认普通颜色值，url() 不画");
  await dark.key("ArrowRight");
  await dark.key("Enter");
  check(!actionCalls.some((call) => call.action === "pick"), "没有动作的格回车什么也不做");
  await dark.key("ArrowLeft");
  await dark.key("Enter");
  check(await until(() => actionCalls.some((call) => call.action === "pick")), "← → 在格子间移动，回车执行主动作");
  await dark.key("Escape");

  check(await dark.open("表单视图", "表单"), "打开表单视图");
  check(dark.all(".search-view__field").length === 6 && (dark.$("#search-view-field-count") as HTMLInputElement).value === "2", "表单画出六种字段，带上初始值");
  await act(async () => { dark.$(".search-view__submit")!.click(); });
  check(await until(() => dark.status() === "请先填写「名字」") && dark.$(".search-view__field--invalid") !== null && !actionCalls.some((call) => call.action === "save"), "必填项空着时宿主先拦下");
  await act(async () => {
    const field = dark.$("#search-view-field-name") as HTMLInputElement;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, "小明");
    field.dispatchEvent(new Event("input", { bubbles: true }));
    field.focus();
  });
  await dark.key("Enter", true);
  const saved = () => actionCalls.find((call) => call.action === "save");
  check(await until(() => saved() !== undefined) && JSON.stringify(saved()!.values) === JSON.stringify({ name: "小明", kind: "a", count: 2, note: "", done: false, day: "" }), "Ctrl/⌘+Enter 提交全部字段的值");
  check(await until(() => dark.status() === "已保存 小明"), "动作结果的 message 显示在底部");
  await dark.key("Escape");

  await dark.type("zzzzqq");
  check(await until(() => dark.titles().includes("列表视图")), "没有结果时 fallback 命令列在底部");
  await act(async () => { dark.all(".search-fallback__row").find((row) => row.textContent?.includes("列表视图"))!.click(); });
  check(await until(() => viewCalls.some((call) => call.query === "zzzzqq" && (call.args as { query?: string } | undefined)?.query === "zzzzqq")), "fallback 命令收到当前输入");
  check(await until(() => (dark.$(".search-view .search-panel__input") as HTMLInputElement | null)?.value === "zzzzqq"), "视图的搜索框带着这段文字");
  await dark.key("Escape");

  const light = frameOf("light");
  check(await light.open("列表视图", "列表"), "英文岛打开列表");
  check(light.$(".search-view__back")?.getAttribute("aria-label") === "Back" && light.$(".search-view__heading")?.textContent === "Recent", "英文界面用英文文案和插件给的英文标题");
  await light.key("k", true);
  check(await until(() => light.$(".search-view__actions-title")?.textContent === "Actions"), "英文动作面板");
  await light.key("Escape");

  const narrow = frameOf("narrow");
  check(await narrow.open("列表视图", "列表"), "窄窗口打开列表");
  check(narrow.fits(".search-panel__row") && narrow.fits(".search-view__bar") && narrow.fits(".search-view__hint"), "窄窗口里长标题和附件不撑破行");
  await narrow.key("Escape");
  check(await narrow.open("带详情的列表", "详情"), "窄窗口打开带详情的列表");
  check(narrow.$(".search-view__side h4")?.textContent === "详情标题" && narrow.$(".search-view__side")!.getBoundingClientRect().top >= narrow.$(".search-view__list")!.getBoundingClientRect().bottom - 1 && narrow.fits(".search-view__side") && narrow.fits(".search-view__meta-row"), "详情栏在窄窗口里排到下面，不横向溢出");
  await narrow.key("Escape");
  check(await narrow.open("网格视图", "网格"), "窄窗口打开网格");
  check(narrow.fits(".search-view__grid") && narrow.fits(".search-view__cell"), "窄窗口网格自动减列，不横向溢出");
  await narrow.key("Escape");
  check(await narrow.open("表单视图", "表单"), "窄窗口打开表单");
  check(narrow.fits(".search-view__form") && narrow.fits(".search-view__form-footer"), "窄窗口表单不横向溢出");

  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
}
