import "../../../src/desktop/ui/styles/tokens.css";
import { act, StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import { aiV1, askV1, searchV1, textActionsV1, todosV1, translatorV1, type AiMessage } from "@fuyu/plugin-services";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { windowServices } from "../../../src/desktop/ui/features/plugin-kernel/services";
import { TextActionsPanel } from "../../../src/desktop/ui/features/text-actions/TextActionsPanel";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const copied: string[] = [];
Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (text: string) => void copied.push(text) } });

const builtin = (id: string) => ({ id, kind: "builtin", enabled: true, background: [], config: {} });
mockIPC((command) => {
  if (command === "get_builtin_plugins") return ["todos", "search", "ask", "text-actions"].map(builtin);
  return null;
}, { shouldMockEvents: true });

let ready = false;
const asked: Array<{ system?: string; messages: AiMessage[]; signal?: AbortSignal }> = [];
const sleep = (ms: number) => new Promise((done) => setTimeout(done, ms));
windowServices.provide(aiV1, {
  status: async () => ({ engine: "custom", ready, local: ready, images: false }),
  ask: async ({ messages, system }, caller) => {
    asked.push({ system, messages, signal: caller.signal });
    if (messages[0].text === "坏掉的") throw Object.assign(new Error("no key"), { code: "no-secret" });
    if (messages[0].text === "说到一半") {
      caller.progress({ piece: "前半段" });
      await sleep(50);
      throw Object.assign(new Error("cut"), { code: "engine-failed", data: { reason: "ai.cutOff", args: { service: "DeepSeek" } } });
    }
    const answer = system?.includes("总结") ? "- 第一点\n- 第二点" : "**RAG** 是检索增强生成。";
    for (const piece of [answer.slice(0, 3), answer.slice(3)]) {
      caller.progress({ piece });
      await sleep(250);
    }
    return { text: answer, engine: "custom", local: true };
  },
}, { owner: "translation" });

const translated: string[] = [];
windowServices.provide(translatorV1, {
  translate: async ({ text }) => {
    translated.push(text);
    return { text: "Retrieval-augmented generation", engine: "custom" };
  },
  rewrite: async () => { throw new Error("unused"); },
  engines: async () => ({ engines: [] }),
}, { owner: "translation" });

const todoAdds: unknown[] = [];
windowServices.provide(todosV1, {
  list: async () => ({ date: "2026-12-01", todos: [], scheduled: [], activeTodoId: null }),
  days: async () => ({ days: [] }),
  add: async (params) => { todoAdds.push(params); return { id: "t1", title: params.title, completed: false, createdAt: 1 }; },
  update: async () => { throw new Error("unused"); },
  remove: async ({ id }) => ({ id }),
  note: async () => ({ date: "2026-12-01", note: "" }),
  setNote: async () => ({ date: "2026-12-01", note: "" }),
}, { owner: "todos" });

const searched: unknown[] = [];
windowServices.provide(searchV1, {
  open: async (params) => { searched.push(params); return { opened: true as const }; },
  sources: async () => ({ sources: [] }),
  catalog: async () => ({ sources: [], items: [] }),
  query: async ({ seq }) => ({ seq, items: [], pending: [] }),
  run: async () => ({ keepOpen: false, message: null, page: null, copy: null }),
}, { owner: "search" });

const askedOpen: unknown[] = [];
windowServices.provide(askV1, { open: async (params) => { askedOpen.push(params); return { opened: true as const }; } }, { owner: "ask" });

const pluginRuns: unknown[] = [];
windowServices.provide(textActionsV1, {
  open: async () => ({ opened: true as const }),
  actions: async ({ locale }) => ({
    actions: [
      { id: "shout", label: locale === "en" ? "Shout" : "喊出来", note: "全部大写", icon: "wand" },
      { id: "log", label: "记一笔", note: null, icon: "wand" },
    ],
  }),
  run: async (params) => {
    pluginRuns.push(params);
    return { text: params.id === "shout" ? params.text.toUpperCase() : null };
  },
}, { owner: "text-actions" });

const settingsOpened: string[] = [];
let show: (text: string, isUnsaved?: boolean) => void = () => undefined;

function Page({ frame }: { frame: string }) {
  const [opened, setOpened] = useState({ at: 1, text: "RAG is retrieval-augmented generation", isUnsaved: false });
  if (frame === "dark") show = (text, isUnsaved = false) => setOpened({ at: Date.now(), text, isUnsaved });
  return (
    <div style={{ height: "100%" }}>
      <TextActionsPanel visible openedAt={opened.at} text={opened.text} isUnsaved={opened.isUnsaved} openTranslationSettings={() => settingsOpened.push(frame)} />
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
const $$ = (selector: string) => [...document.querySelectorAll<HTMLElement>(`#dark ${selector}`)];
const root = () => $(".text-actions");
const status = () => $(".text-actions__status")?.textContent ?? "";
const labels = () => $$(".text-actions__action").map((item) => item.querySelector("span")?.textContent ?? "");
const pause = (ms: number) => act(async () => { await sleep(ms); });
async function until(condition: () => boolean, ms = 3000) {
  for (let waited = 0; waited < ms && !condition(); waited += 50) await pause(50);
  return condition();
}
const key = (name: string, repeat = false) => act(async () => {
  const event = new KeyboardEvent("keydown", { key: name, repeat, bubbles: true, cancelable: true });
  root()?.dispatchEvent(event);
  return event.defaultPrevented;
});
const click = (element: HTMLElement | null | undefined) => act(async () => { element?.click(); });
const action = (label: string) => $$(".text-actions__action").find((item) => item.querySelector("span")?.textContent === label) ?? null;
const reopen = (text: string, isUnsaved = false) => act(async () => { show(text, isUnsaved); });
const done = () => until(() => $(".text-actions__result")?.dataset.state === "done");

try {
  check(await until(() => document.activeElement === root()), "打开后焦点在动作条上，数字键能用");
  check($(".text-actions__quote")?.textContent === "RAG is retrieval-augmented generation", "显示选中的文字");
  check(await until(() => labels().join(",") === "翻译,存为待办,搜索,问 AI,喊出来,记一笔"), "没配好模型时不出解释、总结、改写");
  check($(".text-actions__setup")?.textContent?.includes("配好模型") === true, "并提示去 AI 服务设置配模型");
  await click($(".text-actions__setup .text-actions__link"));
  check(settingsOpened.includes("dark"), "提示里的按钮打开翻译设置");

  ready = true;
  await reopen("RAG is retrieval-augmented generation");
  check(await until(() => labels().join(",") === "翻译,解释,总结,改写,存为待办,搜索,问 AI,喊出来,记一笔"), "配好模型后出全部动作，插件动作排在后面");
  check($$(".text-actions__key").map((item) => item.textContent).join("") === "123456789", "前九个动作标着数字键");
  check(action("喊出来")?.title === "全部大写", "插件动作的说明是悬停提示");

  await click(action("解释"));
  check(await until(() => $(".text-actions__working")?.textContent === "正在处理…" || ($(".text-actions__answer")?.textContent ?? "").length > 0), "点了之后先显示正在处理");
  check(await until(() => $(".text-actions__answer")?.textContent === "**R"), "回答逐字出现");
  check(!$(".text-actions__copy"), "答完之前没有复制按钮");
  check(await done(), "解释答完");
  check($(".text-actions__answer strong")?.textContent === "RAG", "回答按 Markdown 显示");
  check($(".ai-source-badge")?.textContent === "本地", "结果标出本地模型");
  check($(".text-actions__result-label")?.textContent === "解释" && action("解释")?.getAttribute("aria-pressed") === "true", "结果标着是哪个动作");
  const sent = asked[asked.length - 1];
  check(sent.messages.length === 1 && sent.messages[0].text === "RAG is retrieval-augmented generation" && sent.system?.includes("解释") === true, "解释只发选中的文字和解释的提示词");
  await click($(".text-actions__copy"));
  check(await until(() => copied[0] === "**RAG** 是检索增强生成。" && status() === "已复制"), "复制结果");

  check(await key("1"), "数字键 1 触发翻译");
  check(await done() && $(".text-actions__plain")?.textContent === "Retrieval-augmented generation" && !$(".ai-source-badge"), "翻译结果是纯文本，没有本地 / 云端标识");
  check(translated[0] === "RAG is retrieval-augmented generation", "翻译拿到选中的文字");

  await key("3");
  check(await done() && $$(".text-actions__answer li").length === 2, "数字键 3 是总结");

  check(await key("Escape"), "有结果时 Esc 先清掉结果");
  check(!$(".text-actions__result"), "结果清掉了");
  check(!(await key("Escape")), "没有结果时 Esc 交给岛收起");

  await click(action("存为待办"));
  check(await until(() => status() === "已存为待办"), "存为待办后提示");
  check(JSON.stringify(todoAdds[0]) === JSON.stringify({ title: "RAG is retrieval-augmented generation" }), "待办标题是选中的文字");
  await key("5");
  await key("5", true);
  await key("5", true);
  check(await until(() => todoAdds.length >= 2), "数字键 5 存为待办");
  await pause(100);
  check(todoAdds.length === 2, "按住数字键不放只存一条");
  await click(action("搜索"));
  check(await until(() => JSON.stringify(searched[0]) === JSON.stringify({ query: "RAG is retrieval-augmented generation" })), "搜索把文字交给统一搜索");
  await click(action("问 AI"));
  check(await until(() => JSON.stringify(askedOpen[0]) === JSON.stringify({ text: "RAG is retrieval-augmented generation" })), "问 AI 把文字填进快问");

  await click(action("喊出来"));
  check(await done() && $(".text-actions__plain")?.textContent === "RAG IS RETRIEVAL-AUGMENTED GENERATION", "插件动作返回的文字显示在下面");
  check(JSON.stringify(pluginRuns[0]) === JSON.stringify({ id: "shout", text: "RAG is retrieval-augmented generation", locale: "zh" }), "插件动作拿到文字和界面语言");
  await click(action("记一笔"));
  check(await until(() => status() === "已完成" && !$(".text-actions__result")), "插件动作没返回文字时只提示已完成");

  await reopen("坏掉的");
  check(await until(() => labels().includes("解释") && !$(".text-actions__result")), "换一段文字时结果清空");
  await click(action("解释"));
  check(await until(() => $(".text-actions__failure--setup")?.textContent?.includes("还没配置模型") === true), "缺密钥时在结果里给出配置引导");

  await reopen("说到一半");
  await until(() => labels().includes("解释"));
  await click(action("解释"));
  check(await until(() => $(".text-actions__failure")?.textContent?.includes("没有答完") === true) && $(".text-actions__answer")?.textContent === "前半段", "答到一半出错时说明原因，已经出来的内容还在");

  await reopen("RAG is retrieval-augmented generation");
  await until(() => labels().includes("解释"));
  await click(action("解释"));
  await until(() => Boolean($(".text-actions__answer")));
  await key("Escape");
  check(asked[asked.length - 1].signal?.aborted === true, "清掉还没答完的结果时停掉请求");

  await reopen("   ");
  check(await until(() => $(".text-actions__empty")?.textContent?.includes("没取到选中的文字") === true) && !$(".text-actions__bar"), "没取到文字时说明原因，不出动作");

  await reopen("", true);
  check(await until(() => $(".text-actions__empty")?.textContent === "没有取选中的文字：会弄丢剪贴板里的内容"), "剪贴板存不下来时说明没有取，不说没选中");

  await reopen("RAG is retrieval-augmented generation");
  await click(action("解释"));
  check(await done(), "最后停在一个答完的结果上");
  check(await until(() => status() === ""), "提示过一会儿自己消失");
  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
}
