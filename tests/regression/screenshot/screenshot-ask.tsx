import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { createServiceProxy } from "@fuyu/plugin-base/client";
import { aiV1, todosV1, type AiMessage, type AiStatus } from "@fuyu/plugin-services";
import "../../../src/desktop/ui/styles/tokens.css";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { windowServices } from "../../../src/desktop/ui/features/plugin-kernel/services";
import { ScreenshotOverlay } from "../../../src/desktop/ui/windows/screenshot/ScreenshotOverlay";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
localStorage.setItem("fuyu-screenshot-settings", JSON.stringify({ askAi: true, shortcutPanel: "off", version: 2 }));
localStorage.removeItem("fuyu-screenshot-ask-consent");
const copied: string[] = [];
Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (text: string) => void copied.push(text) } });

const WIDTH = window.innerWidth;
const HEIGHT = window.innerHeight;
const word = (text: string, x: number) => ({ text, x, y: 50, width: 30, height: 14 });
let words: unknown[] = [[word("Retry", 50), word("later", 90)], [word("错误", 50), word("代码", 80)]];
const calls: string[] = [];
const cancelled: unknown[] = [];
mockIPC((command, payload) => {
  calls.push(command);
  if (command === "screenshot_cancel") cancelled.push(payload);
  switch (command) {
    case "screenshot_session": return { id: 1, mode: "region", width: WIDTH, height: HEIGHT, underPointer: true };
    case "screenshot_frame": return new Uint8Array(WIDTH * HEIGHT * 4).map((_, index) => (index % 4 === 3 ? 255 : 128)).buffer;
    case "screenshot_targets": return [];
    case "screenshot_read_qr": return [];
    case "screenshot_find_words": return words;
    default: return null;
  }
}, { shouldMockEvents: true });
mockWindows("screenshot-0");

let status: AiStatus = { engine: "deepseek", ready: false, local: false, images: false };
const statusEngines: unknown[] = [];
const asked: Array<{ system?: string; messages: AiMessage[]; engine?: unknown }> = [];
const signals: Array<AbortSignal | undefined> = [];
const sleep = (ms: number) => new Promise((done) => setTimeout(done, ms));
windowServices.provide(aiV1, {
  status: async ({ engine }) => {
    statusEngines.push(engine ?? null);
    return status;
  },
  ask: async ({ messages, system, engine }, caller) => {
    asked.push({ system, messages, engine: engine ?? null });
    signals.push(caller.signal);
    if (messages[messages.length - 1].text === "说到一半") {
      caller.progress({ piece: "前半段" });
      await sleep(50);
      throw Object.assign(new Error("cut"), { code: "engine-failed", data: { reason: "ai.cutOff", args: { service: "DeepSeek" } } });
    }
    if (messages[messages.length - 1].text === "坏掉") throw Object.assign(new Error("no key"), { code: "no-secret" });
    const answer = "**重试**：稍后再试。";
    for (const piece of [answer.slice(0, 4), answer.slice(4)]) {
      caller.progress({ piece });
      await sleep(150);
    }
    return { text: answer, engine: status.engine, local: status.local };
  },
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

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <I18nProvider>
      <ScreenshotOverlay />
    </I18nProvider>
  </StrictMode>,
);

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const wait = (ms: number) => act(async () => { await sleep(ms); });
async function until(condition: () => unknown, ms = 3000) {
  for (let waited = 0; waited < ms && !condition(); waited += 40) await wait(40);
  return Boolean(condition());
}
const overlay = () => document.querySelector<HTMLElement>(".screenshot-overlay")!;
const pointer = (type: string, x: number, y: number) =>
  act(async () => { overlay().dispatchEvent(new PointerEvent(type, { bubbles: true, clientX: x, clientY: y, button: 0, pointerId: 1, isPrimary: true })); });
const select = async () => {
  await pointer("pointerdown", 40, 40);
  await pointer("pointermove", 140, 120);
  await pointer("pointermove", 240, 200);
  await pointer("pointerup", 240, 200);
};
const unselect = () => act(async () => { overlay().dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 150, clientY: 150 })); });
const askButton = () => document.querySelector<HTMLButtonElement>('.screenshot-overlay__toolbar button[aria-label="问 AI"]');
const panel = () => document.querySelector<HTMLElement>(".screenshot-ask");
const $ = (selector: string) => panel()?.querySelector<HTMLElement>(selector) ?? null;
const text = () => panel()?.textContent ?? "";
const box = () => $(".screenshot-ask__input") as HTMLTextAreaElement | null;
const press = (target: HTMLElement | null, key: string) => act(async () => { target?.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true })); });
const click = (element: HTMLElement | null | undefined) => act(async () => { element?.click(); });
const buttonNamed = (label: string) => [...(panel()?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((item) => item.textContent === label) ?? null;
const typeInto = (target: HTMLTextAreaElement | null, value: string) => act(async () => {
  if (!target) return;
  Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(target, value);
  target.dispatchEvent(new Event("input", { bubbles: true }));
});
const reopen = async () => {
  if (panel()) await click(askButton());
  await click(askButton());
};
const answered = () => until(() => $('.screenshot-ask__turn:last-child')?.dataset.state === "done");
const count = (command: string) => calls.filter((call) => call === command).length;

async function runChecks() {
  try {
    check(await until(() => calls.includes("screenshot_overlay_ready")), "截图窗口准备好了");
    await select();
    check(askButton(), "设置里打开后，选区工具栏有「问 AI」");
    check(!panel(), "点之前不弹面板，什么都不发");

    await click(askButton());
    check(await until(() => text().includes("还没配置模型")), "没配好模型时说明原因");
    check(!box() && askButton()?.getAttribute("aria-pressed") === "true", "这时没有输入框，按钮显示按下");
    await click(buttonNamed("去 AI 服务设置"));
    check(calls.includes("open_settings_window") && calls.includes("screenshot_cancel"), "「去 AI 服务设置」打开设置并结束截图");
    check(JSON.stringify(cancelled) === JSON.stringify([{ session: 1 }]), "只结束这一次截图");
    check(JSON.parse(localStorage.getItem("fuyu-settings-focus") ?? "{}").section === "aiServices", "设置窗口打开在「AI 服务」页");

    status = { engine: "deepseek", ready: true, local: false, images: false };
    await reopen();
    check(await until(() => text().includes("会附上本机识别出的")), "模型不能看图时先在本机识字");
    check(text().includes("会附上本机识别出的 16 字"), "并说出会附上多少字");
    check(await until(() => document.activeElement === box()), "识别完焦点在输入框上");
    check(buttonNamed("转成表格") && buttonNamed("转成 LaTeX"), "还没问的时候有「转成表格」「转成 LaTeX」两个预设问题");
    const finishesBefore = count("screenshot_finish");
    await press(box(), "Enter");
    check(await until(() => asked.length === 1), "空着回车就问默认的问题");
    const first = asked[0];
    check(first.messages.length === 1 && first.messages[0].text?.includes("<screenshot-text>\nRetry later\n错误代码\n</screenshot-text>") && first.messages[0].text?.endsWith("这张截图里是什么？讲一下要点。"), "只发识别出的文字和问题");
    check(!first.messages[0].images && first.system?.includes("cannot see the picture") === true, "不带图，系统提示说明看不到图");
    check(count("screenshot_finish") === finishesBefore, "输入框里的回车不会把截图复制走");
    check(await until(() => $(".screenshot-ask__answer")?.textContent === "**重试"), "回答逐字出现");
    check(await answered(), "答完");
    check($(".screenshot-ask__answer strong")?.textContent === "重试", "回答按 Markdown 显示");
    check(!buttonNamed("转成表格"), "问过之后预设问题收起来，只留追问");
    check($(".ai-source-badge")?.textContent === "云端", "标出云端");

    await click(buttonNamed("复制"));
    check(await until(() => copied[0] === "**重试**：稍后再试。" && text().includes("已复制")), "复制回答");
    await click(buttonNamed("存为待办"));
    check(await until(() => text().includes("已存为待办")) && (todoAdds[0] as { title?: string }).title === "重试：稍后再试。", "存为待办，标题去掉 Markdown 记号");

    check($(".screenshot-ask__icon--send")?.hasAttribute("disabled"), "追问时空着不能发");
    await typeInto(box(), "那怎么办");
    await click($(".screenshot-ask__icon--send"));
    check(await until(() => asked.length === 2) && await answered(), "可以追问");
    const second = asked[1].messages;
    check(second.length === 3 && second[0].text?.includes("Retry later") && second[1].role === "assistant" && second[2].text === "那怎么办", "追问带着识别出的文字和上一轮");

    const cancelsBefore = count("screenshot_cancel");
    await press(box(), "Escape");
    check(!panel() && document.querySelector(".screenshot-overlay__toolbar") && count("screenshot_cancel") === cancelsBefore, "Esc 只关面板，截图还在");

    words = [];
    await reopen();
    check(await until(() => text().includes("什么都没发")), "没认出文字、模型又不能看图时说明原因");
    check(!box(), "这时没有输入框");

    status = { engine: "openai", ready: true, local: false, images: true };
    words = [[word("Hello", 50)]];
    await reopen();
    check(await until(() => text().includes("把这张截图发给 OpenAI？")), "第一次往云端发图先问，说清发给谁");
    check(!box(), "答应之前不能问");
    await click(buttonNamed("只发文字"));
    check(await until(() => text().includes("会附上本机识别出的 5 字")), "可以只发文字");
    check(localStorage.getItem("fuyu-screenshot-ask-consent") === null, "只发文字不记同意");
    await reopen();
    check(await until(() => text().includes("把这张截图发给 OpenAI？")), "下次还会问");
    await click(buttonNamed("发送截图"));
    check(await until(() => text().includes("会附上选区截图")), "同意后附上选区截图");
    check(JSON.parse(localStorage.getItem("fuyu-screenshot-ask-consent") ?? "[]").includes("openai"), "同意按服务记下");
    await typeInto(box(), "这是什么");
    await press(box(), "Enter");
    check(await until(() => asked.length === 3) && await answered(), "带图问");
    const picture = asked[2].messages[0];
    check(picture.text === "这是什么" && picture.images?.length === 1 && picture.images[0].startsWith("data:image/jpeg;base64,"), "第一条消息带着选区截图");
    check(asked[2].system?.includes("The picture in the first message") === true, "系统提示说明图在第一条消息里");

    await reopen();
    check(await until(() => text().includes("会附上选区截图")) && !text().includes("发给 OpenAI"), "同一个服务不再问");
    await click(buttonNamed("转成表格"));
    check(await until(() => asked.length === 4) && await answered(), "点预设问题直接发问");
    check(asked[3].messages[0].text === "把截图里的表格转成 Markdown 表格，表头照原样，只输出表格。" && asked[3].messages[0].images?.length === 1, "发的是预设的问题，照样带着选区截图");
    await reopen();
    localStorage.setItem("fuyu-translation-settings", JSON.stringify({
      provider: "deepseek",
      models: { deepseek: "deepseek-chat", openai: "gpt-4o" },
      imageModels: ["openai:gpt-4o"],
      overrides: { vision: { provider: "openai", model: "gpt-4o" } },
    }));
    status = { engine: "openai", ready: true, local: false, images: true };
    const statusBeforeOverride = statusEngines.length;
    await reopen();
    check(
      await until(() => statusEngines.length > statusBeforeOverride)
        && JSON.stringify(statusEngines[statusEngines.length - 1]) === JSON.stringify({ engine: "openai", model: "gpt-4o" }),
      "设了看图覆盖时，截图问 AI 按看图覆盖查询状态",
    );
    await click(buttonNamed("转成表格"));
    check(
      await until(() => asked.length === 5)
        && await answered()
        && JSON.stringify(asked[4].engine) === JSON.stringify({ engine: "openai", model: "gpt-4o" }),
      "设了看图覆盖时，截图问 AI 按看图覆盖发送请求",
    );
    localStorage.removeItem("fuyu-translation-settings");
    await reopen();

    status = { engine: "custom", ready: true, local: true, images: true };
    await reopen();
    check(await until(() => text().includes("会附上选区截图")) && !text().includes("发给"), "本机模型直接发图，不用确认");
    check($(".ai-source-badge")?.textContent === "本地", "标出本地");
    await typeInto(box(), "坏掉");
    await press(box(), "Enter");
    check(await until(() => text().includes("还没配置模型")), "回答出错时说明原因");

    await typeInto(box(), "说到一半");
    await press(box(), "Enter");
    check(await until(() => text().includes("没有答完")) && $(".screenshot-ask__turn:last-child .screenshot-ask__answer")?.textContent === "前半段", "答到一半出错时说明原因，已经出来的内容还在");
    await typeInto(box(), "再讲讲");
    await press(box(), "Enter");
    await until(() => $(".screenshot-ask__turn:last-child")?.dataset.state === "asking");

    await click($(".screenshot-ask__icon[aria-label='关闭']"));
    check(!panel(), "右上角可以关掉面板");
    check(signals[signals.length - 1]?.aborted === true, "关掉面板时停掉还没答完的请求");

    const hostCalls: Array<{ service?: string; method?: string; params?: { text?: string; direction?: string; engine?: { engine?: string } } }> = [];
    const host = createServiceProxy(async (_method, params) => {
      const call = params as (typeof hostCalls)[number];
      hostCalls.push(call);
      return { text: "词典译文", engine: "ecdict" };
    });
    host.update([{ name: "translator/v1", plugin: "ai-services", methods: ["translate", "rewrite", "engines"], events: ["changed"] }]);
    const leaveHost = windowServices.attach(host);
    localStorage.setItem("fuyu-translation-settings", JSON.stringify({ provider: "ecdict" }));
    words = [[word("Hello", 50)]];
    const inPlace = () => document.querySelector<HTMLButtonElement>('.screenshot-overlay__toolbar button[aria-label^="原位翻译"], .screenshot-overlay__toolbar button[aria-label="显示原图对照"]');
    await click(inPlace());
    check(await until(() => inPlace()?.getAttribute("aria-label") === "显示原图对照"), "选了插件的翻译引擎时原位翻译也能用");
    const sent = hostCalls.find((call) => call.method === "translate")?.params;
    check(sent?.text === "Hello" && sent.engine?.engine === "ecdict" && sent.direction === "auto" && !calls.includes("translate_text"), "转给插件宿主里选中的引擎，不把原文说成一定是英文");
    leaveHost();
    localStorage.removeItem("fuyu-translation-settings");

    await unselect();
    localStorage.setItem("fuyu-screenshot-settings", JSON.stringify({ askAi: false, shortcutPanel: "off", version: 2 }));
    await select();
    check(document.querySelector(".screenshot-overlay__toolbar") && !askButton(), "设置里关着时工具栏没有「问 AI」");
    localStorage.setItem("fuyu-screenshot-settings", JSON.stringify({ askAi: true, shortcutPanel: "off", version: 2 }));
    await unselect();
    await select();
    status = { engine: "deepseek", ready: true, local: false, images: false };
    words = [[word("Done", 50)]];
    await click(askButton());
    check(await until(() => text().includes("会附上本机识别出的 4 字")), "最后停在一个准备好的面板上");
    const bar = document.querySelector(".screenshot-overlay__toolbar")!.getBoundingClientRect();
    const sheet = panel()!.getBoundingClientRect();
    check(sheet.top >= bar.bottom || sheet.bottom <= bar.top || sheet.left >= bar.right || sheet.right <= bar.left, "工具栏比选区宽时面板让开工具栏");
    check(sheet.right <= WIDTH && sheet.bottom <= HEIGHT, "面板在屏幕里");

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

void runChecks();
