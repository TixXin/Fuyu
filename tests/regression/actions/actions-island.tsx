import "../../../src/desktop/ui/styles/tokens.css";
import { act, StrictMode, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import { actionsV1, todosV1, type ActionEntry, type ActionRunParams, type ActionRunResult } from "@fuyu/plugin-services";
import { I18nProvider, LOCALE_STORAGE_KEY, useLocale, type LocaleCode } from "../../../src/desktop/ui/i18n";
import { windowServices } from "../../../src/desktop/ui/features/plugin-kernel/services";
import "../../../src/desktop/ui/features/clipboard/plugin/services";
import { ActionNotice, ActionNoticeActions } from "../../../src/desktop/ui/features/actions/island/ActionNotice";
import { ActionsPageView } from "../../../src/desktop/ui/features/actions/island/ActionsPageView";
import { ActionsWidget } from "../../../src/desktop/ui/features/actions/island/ActionsWidget";
import { saveMirror } from "../../../src/desktop/ui/features/actions/storage";
import { togglePlace, usePicks } from "../../../src/desktop/ui/features/actions/island/picksStore";
import { useActionRuns } from "../../../src/desktop/ui/features/actions/island/useActionRuns";
import { useIslandEntries } from "../../../src/desktop/ui/features/actions/island/useIslandEntries";

const KEYS = [LOCALE_STORAGE_KEY, "fuyu-actions", "fuyu-actions-island"];
const saved = KEYS.map((key) => [key, localStorage.getItem(key)] as const);
window.addEventListener("beforeunload", () => {
  for (const [key, value] of saved) {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  }
});
localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
const DELETED = ["local/gone0001", "local/gone0002", "local/gone0003", "local/gone0004"];
localStorage.setItem("fuyu-actions-island", JSON.stringify({ dock: DELETED, widget: DELETED }));
Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });

const builtin = (id: string) => ({ id, kind: "builtin", enabled: true, background: [], config: {} });
const clipboardWrites: string[] = [];
const historyAdds: string[] = [];
let copyFails = false;
mockIPC((command, args) => {
  const text = (args as { text?: string } | undefined)?.text ?? "";
  if (command === "get_builtin_plugins") return ["actions", "clipboard", "todos"].map(builtin);
  if (command === "copy_message_text") {
    if (copyFails) throw new Error("Could not open the clipboard");
    clipboardWrites.push(text);
  }
  if (command === "add_clipboard_history_text") historyAdds.push(text);
  return null;
}, { shouldMockEvents: true });

const doc = (id: string, zh: string, en: string, icon?: string) => ({ format: 1, id, title: { "zh-CN": zh, en }, ...(icon ? { icon } : {}), steps: [{ type: "show" as const, text: "x" }] });
const DOCS = [
  doc("local/params01", "翻译成外语", "Translate it", "languages"),
  doc("local/aifail01", "AI 总结", "Summarize with AI", "emoji:✨"),
  doc("local/runcmd01", "拉代码", "Pull code", "text:git"),
  doc("local/secret01", "发到服务器", "Send to server"),
  doc("local/plain001", "今天日期", "Today's date"),
];
localStorage.setItem("fuyu-actions", JSON.stringify(DOCS.map((item) => ({ id: item.id, doc: item }))));

const summary = (id: string) => ({ id, kind: "local" as const, risk: "low" as const, input: "none" as const, surfaces: ["island" as const], domains: [], plugins: [], ai: false, commands: [], secrets: [], sentences: [] });
const ENTRIES: ActionEntry[] = DOCS.map((item) => ({ id: item.id, doc: item, summary: summary(item.id), available: true, enabled: true, imported: null, revoked: null, missingSecrets: [], command: null }));

const base = (call: ActionRunParams): ActionRunResult => ({ runId: call.runId ?? "x", actionId: call.id, state: "done", output: null, shown: [], ai: null, error: null });
const runs: ActionRunParams[] = [];
const secretsSet: unknown[] = [];
const todoAdds: unknown[] = [];

async function run(call: ActionRunParams): Promise<ActionRunResult> {
  runs.push(call);
  const result = base(call);
  if (call.id === "local/params01") {
    if (!call.params) return { ...result, state: "needs-params", params: [
      { id: "lang", label: { "zh-CN": "目标语言", en: "Target language" }, type: "select", options: ["en", "ja"], value: "ja" },
      { id: "count", label: "条数", type: "number", value: 3 },
      { id: "loud", label: { "zh-CN": "大写", en: "Upper case" }, type: "boolean", value: false },
    ] };
    if (!call.confirmed) return { ...result, state: "needs-confirm", confirm: { risk: "medium", reason: "first", content: "shown-1", sentences: [{ "zh-CN": "会把你的文字发给 api.example.com", en: "Sends your text to api.example.com" }], commands: [], typed: [] } };
    return { ...result, output: "你好", shown: [{ text: { "zh-CN": "结果：你好\n第二行", en: "Result: hello" }, actions: ["copy", "todo"] }], ai: { local: true } };
  }
  if (call.id === "local/aifail01") return { ...result, state: "failed", error: { step: 2, type: "ai", code: "ai-not-set", message: "AI is not set up" } };
  if (call.id === "local/runcmd01") return { ...result, output: "Already up to date.", shown: [{ text: { "zh-CN": "拉好了", en: "Pulled" }, actions: ["paste"] }] };
  if (call.id === "local/secret01") return { ...result, state: "failed", error: { step: 1, type: "http", code: "http-status", message: "401 Unauthorized" } };
  return result;
}

let stateUnreadable = false;
const impl = {
  list: async () => {
    if (stateUnreadable) throw Object.assign(new Error("unreadable"), { code: "state-unreadable" });
    return { actions: ENTRIES, broken: [] };
  },
  get: async () => ENTRIES[0],
  save: async () => ENTRIES[0],
  remove: async () => ({ removed: true }),
  setEnabled: async () => ENTRIES[0],
  setRevoked: async () => ENTRIES[0],
  run,
  cancel: async () => ({ canceled: true }),
  secrets: async () => ({ names: ["token"], missing: ["token"] }),
  setSecret: async (params: unknown) => { secretsSet.push(params); return { names: ["token"], missing: [] }; },
  removeSecret: async () => ({ names: ["token"], missing: ["token"] }),
  listSchedules: async () => ({ schedules: [] }),
  saveSchedule: async () => ({}),
  removeSchedule: async () => ({ removed: false }),
  runSchedule: async () => base({ id: "local/plain001" }),
};
const provider = windowServices.provide(actionsV1, impl as never, { owner: "actions" });
windowServices.provide(todosV1, {
  list: async () => ({ date: "2026-12-01", todos: [], scheduled: [], activeTodoId: null }),
  days: async () => ({ days: [] }),
  add: async (params) => { todoAdds.push(params); return { id: "t1", title: params.title, completed: false, createdAt: 1 }; },
  update: async () => { throw new Error("unused"); },
  remove: async ({ id }) => ({ id }),
  note: async () => ({ date: "2026-12-01", note: "" }),
  setNote: async () => ({ date: "2026-12-01", note: "" }),
}, { owner: "todos" });

const opened: string[] = [];
const settings: string[] = [];
const switches: Record<string, (locale: LocaleCode) => void> = {};

function Harness({ frame }: { frame: string }) {
  const island = useActionRuns(() => opened.push(frame));
  const picks = usePicks();
  const { entries, unreadable } = useIslandEntries(true);
  const { setLocale } = useLocale();
  useEffect(() => { switches[frame] = setLocale; }, [frame, setLocale]);
  const notice = { running: island.running, card: island.card, onOpen: island.openPage, onCancel: island.cancel, onClose: island.dismissCard, onSettings: (target: string) => settings.push(target), hold: island.holdCard, release: island.releaseCard };
  return (
    <>
      <div className="notice-row"><ActionNotice {...notice} /><ActionNoticeActions {...notice} /></div>
      <section className="island"><ActionsPageView island={island} entries={entries} unreadable={unreadable} picks={picks} onToggle={(place, id) => void togglePlace(place, id)} onSettings={(target) => settings.push(target)} /></section>
      <div className="widget"><ActionsWidget size="m" width={248} height={120} onRun={island.start} onManage={island.openPage} /></div>
    </>
  );
}

const pages = document.getElementById("pages")!;
for (const light of [true, false]) {
  const wrap = document.createElement("div");
  wrap.innerHTML = `<p class="caption">${light ? "浅色岛" : "深色岛"}</p>`;
  const stage = document.createElement("main");
  stage.className = `stage${light ? " island-light" : ""}`;
  stage.id = light ? "light" : "dark";
  stage.style.setProperty("--island-ink-rgb", light ? "24, 24, 30" : "241, 240, 246");
  stage.style.setProperty("--island-background-color", light ? "#f2f2f5" : "#000000");
  wrap.append(stage);
  pages.append(wrap);
  await act(async () => { createRoot(stage).render(<StrictMode><I18nProvider><Harness frame={stage.id} /></I18nProvider></StrictMode>); });
}

const results = document.getElementById("results")!;
const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const sleep = (ms: number) => new Promise((done) => setTimeout(done, ms));
const $ = (selector: string, frame = "dark") => document.querySelector<HTMLElement>(`#${frame} ${selector}`);
const $$ = (selector: string, frame = "dark") => [...document.querySelectorAll<HTMLElement>(`#${frame} ${selector}`)];
const text = (selector: string, frame = "dark") => $(selector, frame)?.textContent ?? "";
async function until(condition: () => boolean, ms = 3000) {
  for (let waited = 0; waited < ms && !condition(); waited += 50) await act(async () => { await sleep(50); });
  return condition();
}
const click = (element: HTMLElement | null | undefined) => act(async () => { element?.click(); });
const type = (element: HTMLElement | null, value: string) => act(async () => {
  const input = element as HTMLInputElement;
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, value);
  input.dispatchEvent(new Event("input", { bubbles: true }));
});
const row = (title: string, frame = "dark") => $$(".actions-page__row", frame).find((item) => item.querySelector(".actions-page__title")?.textContent === title) ?? null;
const button = (label: string, frame = "dark") => $$(".action-prompt__button", frame).find((item) => item.textContent === label) ?? null;
const emit = (event: Parameters<typeof provider.emit<"run">>[1]) => act(async () => { provider.emit("run", event); await sleep(20); });

try {
  check(await until(() => $$(".actions-page__row").length === 5), "动作页列出能放到岛上的动作");
  check(text(".actions-page__count") === "侧边翼 0/4" && !$(".actions-page__row button:disabled"), "删掉的动作不占侧边翼的名额");
  check(text(".actions-widget__empty") === "还没选动作" && !!button("选动作"), "面板组件没选动作时提示去选");

  stateUnreadable = true;
  await act(async () => { provider.emit("changed", { ids: [] }); await sleep(20); });
  check(await until(() => text(".actions-page__empty") === "暂时读不到动作的确认和设置，过一分钟再试") && $$(".actions-page__row").length === 0, "读不到动作状态时说明原因，不说成没有动作");
  stateUnreadable = false;
  await act(async () => { provider.emit("changed", { ids: [] }); await sleep(20); });
  check(await until(() => $$(".actions-page__row").length === 5 && !$(".actions-page__empty")), "能读了自己恢复");

  await click(row("翻译成外语")?.querySelector(".actions-page__run"));
  check(await until(() => !!$(".action-prompt[data-kind='params']")), "有参数的动作先弹参数表单");
  check(opened.includes("dark") && text(".action-prompt__title") === "运行「翻译成外语」前填几项", "并打开动作页，标题写着动作名");
  check(($("#action-param-lang") as HTMLSelectElement).value === "ja" && ($("#action-param-count") as HTMLInputElement).value === "3", "表单带上次的值");
  await type($("#action-param-count"), "三");
  await click(button("运行"));
  check(text(".action-prompt__error") === "这里要填数字" && runs.length === 1, "数字参数填错时不运行并提示");
  await type($("#action-param-count"), "5");
  await click($("#action-param-loud"));
  await click(button("运行"));
  check(await until(() => !!$(".action-prompt[data-kind='confirm']")), "中风险动作第一次运行要确认");
  check(JSON.stringify(runs[1].params) === JSON.stringify({ lang: "ja", count: 5, loud: true }) && runs[1].surface === "island", "带着填好的参数重跑");
  check(text(".action-prompt__title") === "第一次运行「翻译成外语」" && text(".action-prompt__sentences") === "会把你的文字发给 api.example.com", "确认框写明它会做什么");
  check(!$(".action-prompt__always"), "中风险的确认没有「以后不再问」");
  await click(button("运行"));
  check(await until(() => $(".action-card")?.dataset.kind === "done"), "确认后跑完显示结果卡");
  check(runs[2].confirmed === true && runs[2].content === "shown-1" && JSON.stringify(runs[2].params) === JSON.stringify(runs[1].params), "确认后重跑仍带着参数");
  check(text(".action-card__text") === "结果：你好\n第二行" && text(".ai-source-badge") === "本地", "结果卡显示 show 的文字并标出本地 AI");
  check(text(".action-notice__text") === "结果：你好", "收起条的横条只显示第一行");
  check($$(".action-card__buttons .action-prompt__button").map((item) => item.dataset.button).join(",") === "copy,todo", "结果卡只给 show 声明的按钮");
  await click($(".action-card [data-button='copy']"));
  check(await until(() => clipboardWrites[0] === "结果：你好\n第二行" && text(".action-card [data-button='copy']") === "已复制"), "复制经窗口里的 clipboard/v1 写进系统剪贴板");
  check(historyAdds[0] === "结果：你好\n第二行", "复制的结果也记进剪贴板历史");
  await click($(".action-notice__actions [data-button='copy']"));
  check(await until(() => clipboardWrites[1] === "结果：你好\n第二行" && $(".action-notice__actions [data-button='copy']")?.dataset.done === "true"), "收起条上的复制也写进系统剪贴板，按钮变成打勾");
  await click($(".action-notice__actions [data-button='todo']"));
  check(await until(() => JSON.stringify(todoAdds[0]) === JSON.stringify({ title: "结果：你好", note: "结果：你好\n第二行" })), "横条上的按钮把结果加为待办，第一行作标题");
  check(await until(() => text(".action-card [data-button='copy']") === "复制"), "「已复制」过一会儿变回去");
  copyFails = true;
  await click($(".action-card [data-button='copy']"));
  await click($(".action-notice__actions [data-button='copy']"));
  check(await until(() => text(".action-card [data-button='copy']") === "没做成" && $(".action-card [data-button='copy']")?.dataset.done === "false"
    && $(".action-notice__actions [data-button='copy']")?.dataset.done === "false" && $(".action-notice__actions [data-button='copy']")?.getAttribute("aria-label") === "没做成"),
    "写剪贴板失败时结果卡和收起条的按钮都显示没做成");
  copyFails = false;

  await click(row("AI 总结")?.querySelector(".actions-page__run"));
  check(await until(() => $(".action-card")?.dataset.kind === "failed"), "出错时显示出错卡");
  check(text(".action-card__where") === "第 2 步（ai）" && text(".action-card__why") === "还没设置 AI", "出错卡写明第几步、什么类型、为什么");
  await click(button("去设置 AI"));
  check(settings.includes("aiServices"), "没设置 AI 时给去设置的按钮，打开「AI 服务」页");

  await emit({ runId: "hk-1", actionId: "local/runcmd01", surface: "hotkey", state: "needs-confirm", result: { ...base({ id: "local/runcmd01", runId: "hk-1" }), state: "needs-confirm", input: "main", confirm: { risk: "high", reason: "command", content: "shown-1", sentences: [{ "zh-CN": "会在你的电脑上运行 git pull", en: "Runs git pull on this computer" }], commands: ["git pull origin main"], typed: [] } } });
  check(await until(() => $(".action-prompt[data-kind='confirm']")?.dataset.reason === "command"), "快捷键触发的高风险动作在岛上确认");
  check(text(".action-prompt__title") === "「拉代码」要在你的电脑上运行命令" && text(".action-prompt__command") === "git pull origin main", "高风险确认显示这次的完整命令行");
  await click($(".action-prompt__always input"));
  await click(button("运行"));
  const hot = runs[runs.length - 1];
  check(hot.id === "local/runcmd01" && hot.confirmed === "always" && hot.content === "shown-1" && hot.input === "main" && hot.surface === "hotkey", "勾了「以后不再问」带 always、原样的输入和入口重跑");
  check(await until(() => text(".action-card__text") === "拉好了"), "重跑的结果显示在岛上");

  await emit({ runId: "cb-1", actionId: "local/params01", surface: "clipboard", state: "needs-confirm", result: { ...base({ id: "local/params01", runId: "cb-1" }), state: "needs-confirm", input: "剪贴板", confirm: { risk: "medium", reason: "changed", content: "shown-1", sentences: [], commands: [], typed: [] } } });
  check(await until(() => text(".action-prompt__title") === "「翻译成外语」的内容变了，再确认一次"), "内容变过时再确认一次");
  await click(button("取消"));
  check(!$(".action-prompt"), "取消后确认框关掉");
  await emit({ runId: "pl-1", actionId: "local/plain001", surface: "island", state: "needs-confirm", result: { ...base({ id: "local/plain001", runId: "pl-1" }), state: "needs-confirm", confirm: { risk: "low", reason: "typing", content: "shown-2", sentences: [{ "zh-CN": "会把文字粘贴到当前窗口并按回车", en: "Pastes text into the active window and presses Enter" }], commands: [], typed: ["今天 12 月 21 日"], by: { plugin: "@ann/notes", name: { "zh-CN": "随手记", en: "Notes" }, changed: true } } } });
  check(await until(() => text(".action-prompt__title") === "「今天日期」要往当前窗口输入文字"), "插件让动作往当前窗口输入时先问");
  check(text(".action-prompt__risk") === "会往当前窗口输入" && text(".action-prompt__command") === "今天 12 月 21 日", "确认框写出这次要输入的文字");
  check(text(".action-prompt__label[data-by]") === "内容被「随手记」改过", "插件改过内容时写明是哪个插件");
  await click(button("取消"));

  const before = runs.length;
  await emit({ runId: "cb-2", actionId: "local/secret01", surface: "clipboard", state: "needs-secrets", result: { ...base({ id: "local/secret01", runId: "cb-2" }), state: "needs-secrets", input: "文字", secrets: ["token"] } });
  check(await until(() => !!$(".action-prompt[data-kind='secrets']")), "缺密钥时在岛上填");
  check(button("保存并运行")?.hasAttribute("disabled") === true, "没填完不能保存");
  await type($("#action-secret-token"), "abc");
  await click(button("保存并运行"));
  check(await until(() => runs.length === before + 1), "存好密钥后重跑");
  check(JSON.stringify(secretsSet[0]) === JSON.stringify({ id: "local/secret01", name: "token", value: "abc" }) && runs[runs.length - 1].input === "文字", "密钥按动作存，重跑带原样的输入");
  check(await until(() => text(".action-card__why") === "网站返回了错误" && text(".action-card__detail") === "401 Unauthorized"), "网站报错时写出状态");

  const beforeFile = runs.length;
  await emit({ runId: "fl-1", actionId: "local/runcmd01", surface: "hotkey", state: "needs-confirm", result: { ...base({ id: "local/runcmd01", runId: "fl-1" }), state: "needs-confirm", input: { type: "file", path: "C:/a.pdf" } as unknown as string, confirm: { risk: "medium", reason: "first", content: "shown-3", sentences: [], commands: [], typed: [] } } });
  check(await until(() => !!$(".action-prompt[data-kind='confirm']")), "收到文件的动作也在岛上确认");
  await click(button("运行"));
  check(await until(() => !!text(".action-card__why")?.includes("请回到原来的地方重新运行")) && runs.length === beforeFile, "带不了原来的文件时说明原因，不空着重跑");
  await emit({ runId: "off-1", actionId: "local/runcmd01", surface: "hotkey", state: "failed", result: { ...base({ id: "local/runcmd01", runId: "off-1" }), state: "failed", error: { step: 1, type: "run", code: "turned-off", message: "raw" } } });
  check(await until(() => text(".action-card__why") === "已停用，后面的步骤没有运行"), "运行中被停用时说明后面的步骤没有运行");

  await emit({ runId: "cb-3", actionId: "local/plain001", surface: "clipboard", state: "done", result: { ...base({ id: "local/plain001", runId: "cb-3" }), shown: [{ text: { "zh-CN": "剪贴板自己显示", en: "x" }, actions: [] }] } });
  check(text(".action-card__text") !== "剪贴板自己显示", "剪贴板里跑完的结果不再在岛上重复显示");
  const stopped = (id: string, runId: string) => ({ runId, actionId: id, surface: "clipboard" as const, state: "failed" as const, result: { ...base({ id, runId }), state: "failed" as const, error: { step: 1, type: "copy", code: "turned-off", message: "raw" } } });
  const mirrored = localStorage.getItem("fuyu-actions") ?? "[]";
  const temporary = doc("local/tempor01", "临时动作", "Temporary");
  await act(async () => { saveMirror([...JSON.parse(mirrored), { id: temporary.id, doc: temporary }]); });
  await emit({ runId: "cb-4", actionId: temporary.id, surface: "clipboard", state: "running", step: 1 });
  await act(async () => { saveMirror(JSON.parse(mirrored)); });
  await emit(stopped(temporary.id, "cb-4"));
  check(await until(() => text(".action-card__why") === "已停用，后面的步骤没有运行" && text(".action-card__title") === "「临时动作」没跑完"), "剪贴板窗口里跑到一半被删掉的动作，在岛上说明，标题用原来的名字");
  await emit(stopped("local/unknown1", "cb-5"));
  check(await until(() => text(".action-card__title") === "「这个动作」没跑完"), "不知道名字时不显示编号");

  await emit({ runId: "sch-1", actionId: "local/secret01", surface: "schedule", state: "failed", notifyOnFailure: true, result: { ...base({ id: "local/secret01", runId: "sch-1" }), state: "failed", error: { step: 1, type: "http", code: "http-status", message: "503 Service Unavailable" } } });
  check(await until(() => text(".action-card__detail") === "503 Service Unavailable"), "定时动作开启失败提醒时在岛上弹出失败卡");
  await emit({ runId: "sch-2", actionId: "local/secret01", surface: "schedule", state: "failed", notifyOnFailure: false, result: { ...base({ id: "local/secret01", runId: "sch-2" }), state: "failed", error: { step: 1, type: "http", code: "http-status", message: "silent-failure" } } });
  check(text(".action-card__detail") !== "silent-failure", "定时动作关闭失败提醒时不上岛打扰");

  for (const title of ["翻译成外语", "AI 总结", "拉代码", "发到服务器"]) await click(row(title)?.querySelector("[aria-label='放到侧边翼']"));
  check(text(".actions-page__count") === "侧边翼 4/4", "侧边翼最多选 4 个");
  check(row("今天日期")?.querySelector("button[aria-label='侧边翼最多放 4 个动作']")?.hasAttribute("disabled") === true, "满了以后第 5 个不能再放");
  check(JSON.parse(localStorage.getItem("fuyu-actions-island") ?? "{}").dock.join() === "local/params01,local/aifail01,local/runcmd01,local/secret01", "选择存进 fuyu-actions-island，删掉的动作不再留着");

  await click(row("今天日期")?.querySelector("[aria-label='放进面板组件']"));
  await click(row("拉代码")?.querySelector("[aria-label='放进面板组件']"));
  check(await until(() => $$(".actions-widget__tile:not(.actions-widget__tile--manage)").length === 2 && $$(".actions-widget__tile:not(.actions-widget__tile--manage)", "light").length === 2), "面板组件按选的顺序放动作按钮，深浅两边都更新");
  const count = runs.length;
  await click($(".actions-widget__tile[aria-label='运行 今天日期']"));
  check(await until(() => runs.length === count + 1 && runs[count].id === "local/plain001" && runs[count].surface === "island"), "点组件上的按钮运行动作");

  await act(async () => { switches.dark("en"); await sleep(50); });
  check(await until(() => !!row("Pull code")), "English: the list shows English titles");
  await click(row("Pull code")?.querySelector(".actions-page__run"));
  check(await until(() => text(".action-card__title") === "Pull code" && text(".action-card__text") === "Pulled"), "English: the result card is in English");
  check(text(".actions-widget__label") === "Today's date" && text(".actions-page__count") === "Side dock 4/4", "English: widget and side dock count");
  await emit({ runId: "hk-2", actionId: "local/runcmd01", surface: "hotkey", state: "needs-confirm", result: { ...base({ id: "local/runcmd01", runId: "hk-2" }), state: "needs-confirm", confirm: { risk: "high", reason: "first", content: "shown-1", sentences: [{ "zh-CN": "会运行 git pull", en: "Runs git pull" }], commands: ["git pull"], typed: [] } } });
  check(await until(() => text(".action-prompt__title") === "Run \"Pull code\" for the first time" && text(".action-prompt__always") === "Don't ask again"), "English: the confirmation is in English");
  for (const frame of ["dark", "light"]) await click($(".action-notice__actions button:last-child", frame));
  check(await until(() => !$(".action-notice") && !$(".action-notice", "light")), "关掉横条后结果卡收起，快照停在确认框上");
  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
}
