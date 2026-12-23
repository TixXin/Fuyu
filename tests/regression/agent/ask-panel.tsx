import "../../../src/desktop/ui/styles/tokens.css";
import { act, StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { aiV1, todosV1, type AiMessage } from "@fuyu/plugin-services";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { windowServices } from "../../../src/desktop/ui/features/plugin-kernel/services";
import { AskPanel } from "../../../src/desktop/ui/features/ask/AskPanel";
import { checkHalfAnswers, HALF, HALF_ANSWER } from "./askPanelHalfChecks";
import { checkLongPassage } from "./askPanelPassageChecks";
import { checkTyping } from "./askPanelTypingChecks";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const copied: string[] = [];
Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (text: string) => void copied.push(text) } });

const voiceCalls: Array<string | null> = [];
let micOpening: (() => Promise<void> | null) | null = null;
let lastRecording = 0;
let liveRecording: number | null = null;
mockIPC((command, payload) => {
  const args = (payload ?? {}) as Record<string, unknown>;
  if (command === "get_builtin_plugins") return [{ id: "voice-input", kind: "builtin", enabled: true, background: [], config: {} }, { id: "ask", kind: "builtin", enabled: true, background: [], config: {} }];
  if (command === "voice_input_model_status") return { installed: true, supported: true, downloading: false, sizeBytes: 1, downloadBytes: 0 };
  if (command === "voice_input_toggle") {
    voiceCalls.push(typeof args.purpose === "string" ? args.purpose : null);
    const recording = ++lastRecording;
    liveRecording = recording;
    const opened = micOpening?.();
    return opened ? opened.then(() => recording) : recording;
  }
  if (command === "voice_input_cancel") {
    voiceCalls.push(args.purpose === "ask" ? "cancel" : "cancel everything");
    if (typeof args.recording !== "number" || args.recording === liveRecording) liveRecording = null;
  }
  return null;
}, { shouldMockEvents: true });

let ready = false;
const asked: AiMessage[][] = [];
const signals: Array<AbortSignal | undefined> = [];
let answering: Promise<void> = Promise.resolve();
function pauseAnswers() {
  let resume = () => undefined as void;
  answering = new Promise<void>((done) => { resume = done; });
  return () => resume();
}
const sleep = (ms: number) => new Promise((done) => setTimeout(done, ms));
windowServices.provide(aiV1, {
  status: async () => ({ engine: ready ? "custom" : "deepseek", ready, local: ready, images: false }),
  ask: async ({ messages }, caller) => {
    asked.push(messages);
    signals.push(caller.signal);
    const question = messages[messages.length - 1].text ?? "";
    if (question === "失败") {
      await sleep(250);
      throw Object.assign(new Error("401"), { code: "engine-failed", data: { reason: "translation.status", args: { service: "DeepSeek", status: 401 } } });
    }
    if (question === HALF) {
      caller.progress({ piece: HALF_ANSWER });
      await sleep(50);
      throw Object.assign(new Error("cut"), { code: "engine-failed", data: { reason: "ai.cutOff", args: { service: "DeepSeek" } } });
    }
    const answer = question === "什么是 RAG" ? "检索增强生成。\n\n- 先查资料\n- 再回答" : `回答：${question}`;
    for (const piece of [answer.slice(0, 4), answer.slice(4)]) {
      caller.progress({ piece });
      await sleep(250);
    }
    await answering;
    return { text: answer, engine: "custom", local: true };
  },
}, { owner: "translation" });

const todoAdds: unknown[] = [];
const notes: unknown[] = [];
windowServices.provide(todosV1, {
  list: async () => ({ date: "2026-12-01", todos: [], scheduled: [], activeTodoId: null }),
  days: async () => ({ days: [] }),
  add: async (params) => { todoAdds.push(params); return { id: "t1", title: params.title, completed: false, createdAt: 1 }; },
  update: async () => { throw new Error("unused"); },
  remove: async ({ id }) => ({ id }),
  note: async () => ({ date: "2026-12-01", note: "" }),
  setNote: async (params) => { notes.push(params); return { date: "2026-12-01", note: "" }; },
}, { owner: "todos" });

const settingsOpened: string[] = [];
let setShown: (shown: boolean) => void = () => undefined;
let setMounted: (mounted: boolean) => void = () => undefined;
let setPrefill: (text: string) => void = () => undefined;

function Page({ frame }: { frame: string }) {
  const [visible, setVisible] = useState(true);
  const [mounted, setPageMounted] = useState(true);
  const [prefill, setText] = useState("");
  if (frame === "dark") {
    setShown = setVisible;
    setMounted = setPageMounted;
    setPrefill = setText;
  }
  return (
    <div style={{ height: "100%" }}>
      {mounted && <AskPanel visible={visible} openedAt={1} prefill={prefill} openTranslationSettings={() => settingsOpened.push(frame)} />}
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
const input = () => $(".ask-panel__input") as HTMLInputElement;
const status = () => $(".ask-panel__status")?.textContent ?? "";
const pause = (ms: number) => act(async () => { await sleep(ms); });
async function until(condition: () => boolean, ms = 3000) {
  for (let waited = 0; waited < ms && !condition(); waited += 50) await pause(50);
  return condition();
}
const edit = (field: HTMLInputElement, value: string) => act(async () => {
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, value);
  field.dispatchEvent(new Event("input", { bubbles: true }));
});
const type = (value: string) => edit(input(), value);
const press = (name: string, keyCode = 0) => act(async () => {
  const event = new KeyboardEvent("keydown", { key: name, keyCode, bubbles: true, cancelable: true });
  input().dispatchEvent(event);
  return event.defaultPrevented;
});
const key = (name: string) => press(name);
const click = (element: HTMLElement | null | undefined) => act(async () => { element?.click(); });
const button = (label: string) => $$("button").find((item) => item.textContent === label || item.getAttribute("aria-label") === label) ?? null;
const reopen = async () => {
  await act(async () => { setShown(false); });
  await act(async () => { setShown(true); });
};
const voiceState = (payload: Record<string, unknown>) => act(async () => { await emit("voice-input-state", payload); });

try {
  check(await until(() => document.activeElement === input()), "打开后光标在输入条里");
  check(await until(() => $(".ask-panel__failure--setup")?.textContent?.includes("还没配置模型") === true), "没配置模型时直接给出引导");
  await click(button("去 AI 服务设置"));
  check(settingsOpened.includes("dark"), "引导按钮打开 AI 服务设置");
  check(!$(".ai-source-badge"), "没配置时不显示本地 / 云端");

  ready = true;
  await reopen();
  check(await until(() => $(".ai-source-badge")?.textContent === "本地") && !$(".ask-panel__failure"), "配置好本机模型后输入条标出「本地」");
  check(input().placeholder === "问点什么，回车发送", "第一问的占位文字");

  await type("什么是 RAG");
  await key("Enter");
  check(input().value === "" && $(".ask-panel__question")?.textContent === "什么是 RAG", "回车发问，问题显示在对话里，输入条清空");
  check(await until(() => $(".ask-panel__thinking")?.textContent === "正在想…" || ($(".ask-panel__answer")?.textContent ?? "").length > 0), "发出后先显示正在想");
  check(await until(() => $(".ask-panel__answer")?.textContent === "检索增强"), "回答逐字出现");
  check(!$(".ask-panel__actions"), "回答完之前不出按钮");
  check(await until(() => $$(".ask-panel__action").length === 3), "回答完出现存为待办、存为今日笔记、复制");
  check($$(".ask-panel__answer li").length === 2, "回答按 Markdown 显示列表");

  await click(button("存为待办"));
  check(await until(() => status() === "已存为待办"), "存为待办后提示");
  check(JSON.stringify(todoAdds[0]) === JSON.stringify({ title: "检索增强生成。", note: "检索增强生成。\n\n- 先查资料\n- 再回答" }), "待办标题取回答第一行，全文进备注");
  await click(button("存为今日笔记"));
  check(await until(() => status() === "已存进今日笔记") && JSON.stringify(notes[0]) === JSON.stringify({ append: "什么是 RAG\n检索增强生成。\n\n- 先查资料\n- 再回答" }), "存为今日笔记追加问题和回答");
  await click(button("复制"));
  check(await until(() => copied[0] === "检索增强生成。\n\n- 先查资料\n- 再回答"), "复制回答全文");

  check(input().placeholder === "接着问，回车发送", "有回答后占位文字改成追问");
  await type("英文怎么说");
  await key("Enter");
  check(await until(() => $$(".ask-panel__action").length === 3 && $$(".ask-panel__question").length === 2), "追问的回答也出来了");
  check(asked[asked.length - 1].length === 3 && asked[asked.length - 1][1].role === "assistant", "追问带上前一轮的问答");

  await type("失败");
  await key("Enter");
  check(await until(() => $(".ask-panel__failure")?.textContent === "DeepSeek 返回 HTTP 401，请检查密钥、模型名称或额度。"), "出错时在这一轮下面写明原因");
  await type("再试");
  await key("Enter");
  check(await until(() => !$(".ask-panel__failure") && $$(".ask-panel__question").length === 3), "再问时出错的那轮被拿掉");
  await until(() => $$(".ask-panel__action").length === 3);
  check(!asked[asked.length - 1].some((message) => message.text === "失败"), "出错的那轮不发给模型");

  const mic = () => $(".ask-panel__icon[aria-label='语音提问'], .ask-panel__icon[aria-label='说完了']");
  check(await until(() => mic() !== null), "离线语音开着且有模型时出现麦克风");
  await click(mic());
  check(await until(() => voiceCalls[0] === "ask"), "点麦克风开始录音，标明是快问的");
  await voiceState({ phase: "recording", startedAtMs: 1, limitSeconds: 120, purpose: "ask" });
  check(await until(() => status() === "正在听，说完点一下" && mic()?.getAttribute("aria-pressed") === "true"), "录音中写明正在听");
  await voiceState({ phase: "result", text: "别人的语音" });
  check($$(".ask-panel__question").length === 3, "不是快问发起的语音结果不进对话");
  await click(mic());
  await voiceState({ phase: "transcribing", purpose: "ask" });
  check(await until(() => status() === "正在识别…"), "识别中写明");
  await voiceState({ phase: "result", text: " 明天天气 ", purpose: "ask" });
  check(await until(() => $$(".ask-panel__question").pop()?.textContent === "明天天气"), "识别结果直接作为问题发出");
  await until(() => $$(".ask-panel__action").length === 3);

  await checkTyping({ check, until, type, key, imeKey: (name) => press(name, 229), edit, click, voiceState, input, status, all: $$, asked, pauseAnswers });
  await checkLongPassage({ check, until, type, key, click, input, all: $$, asked, open: (text) => act(async () => { setPrefill(text); }) });

  await checkHalfAnswers({ check, until, type, key, click, edit, all: $$, asked, signals, pauseAnswers, setShown: (shown) => act(async () => { setShown(shown); }), settled: () => until(() => $$(".ask-panel__action").length === 3) });

  await type("草稿");
  check(await key("Escape") && input().value === "", "有字时 Esc 先清空");
  check(!(await key("Escape")), "空框再按 Esc 交给岛收起");
  await click(button("重新开始"));
  check(await until(() => $$(".ask-panel__turn").length === 0), "重新开始清空对话");
  check(await until(() => $(".ai-source-badge")?.textContent === "本地"), "重新开始后仍标出用的是本地模型");

  await type("什么是 RAG");
  await key("Enter");
  check(await until(() => input().placeholder === "回答中，回车加入追问队列"), "流式回答时占位文字提示可排队追问");
  await type("排队问题一");
  await key("Enter");
  await type("待删追问");
  await key("Enter");
  check($$(".ask-panel__queue-item").length === 2 && input().value === "", "流式回答期间回车加入追问队列并清空输入条");
  await click($$(".ask-panel__queue-item .ask-panel__mini-btn[aria-label='编辑排队追问']")[0]);
  const qEdit = $(".ask-panel__queue .ask-panel__edit-input") as HTMLInputElement;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(qEdit, "排队追问一");
    qEdit.dispatchEvent(new Event("input", { bubbles: true }));
    qEdit.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
  });
  await click($$(".ask-panel__queue-item .ask-panel__mini-btn[aria-label='取消排队']")[1]);
  check($$(".ask-panel__queue-item").length === 1 && $(".ask-panel__queue-text")?.textContent === "排队追问一", "排队条支持编辑与取消");
  check(
    await until(() => $$(".ask-panel__queue-item").length === 0 && $$(".ask-panel__question").length === 2 && $$(".ask-panel__action").length === 3),
    "当前轮回答完后自动按序发送排队追问",
  );
  check(
    $$(".ask-panel__question")[1]?.textContent === "排队追问一" && asked[asked.length - 1].length === 3,
    "自动接续的排队追问带上上一轮完整上下文",
  );

  await click($$(".ask-panel__question-edit")[0]);
  const tEdit = $(".ask-panel__edit--turn .ask-panel__edit-input") as HTMLInputElement;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(tEdit, "什么是 MCP");
    tEdit.dispatchEvent(new Event("input", { bubbles: true }));
    tEdit.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
  });
  check(
    await until(() => $$(".ask-panel__question").length === 1 && $(".ask-panel__question")?.textContent === "什么是 MCP" && $$(".ask-panel__action").length === 3),
    "编辑首轮问题后截断后续对话并重新请求",
  );
  check(asked[asked.length - 1].length === 1 && $(".ask-panel__answer")?.textContent?.includes("回答：什么是 MCP") === true, "编辑重发不再带已截断的旧轮次");

  await type("失败");
  await key("Enter");
  await type("失败后保留的追问");
  await key("Enter");
  check(await until(() => Boolean($(".ask-panel__failure")) && $$(".ask-panel__queue-item").length === 1), "当前轮失败时保留排队项，不静默误发");
  await click($(".ask-panel__queue-item .ask-panel__mini-btn[aria-label='立即发送']"));
  check(
    await until(() => {
      const questions = $$(".ask-panel__question");
      return $$(".ask-panel__queue-item").length === 0 && questions[questions.length - 1]?.textContent === "失败后保留的追问" && $$(".ask-panel__action").length === 3;
    }),
    "失败后可手动点立即发送排队追问",
  );

  await reopen();
  check(await until(() => $$(".ask-panel__turn").length === 0 && $$(".ask-panel__queue-item").length === 0), "收起再打开时对话与队列已清空");

  const cancels = () => voiceCalls.filter((call) => call === "cancel").length;

  let micOpened: () => void = () => undefined;
  let firstOpen = true;
  const pendingOpen = new Promise<void>((opened) => { micOpened = opened; });
  micOpening = () => {
    if (!firstOpen) return null;
    firstOpen = false;
    return pendingOpen;
  };
  await until(() => mic() !== null);
  await click(mic());
  await click(mic());
  let cancelsBefore = cancels();
  await act(async () => { setShown(false); });
  check(await until(() => cancels() === cancelsBefore + 1, 600), "麦克风打开中连点两次再收起快问，立即发出取消");
  micOpening = null;
  await act(async () => { setShown(true); });
  await until(() => document.activeElement === input());
  await click(mic());
  await voiceState({ phase: "recording", startedAtMs: 2, limitSeconds: 120, purpose: "ask" });
  check(await until(() => status() === "正在听，说完点一下"), "重开快问后可以立即开始新一轮录音");
  const reopened = liveRecording;
  await act(async () => { micOpened(); });
  await pause(100);
  check(reopened !== null && liveRecording === reopened && status() === "正在听，说完点一下", "上一轮延迟完成的打开不会误取消新一轮录音");
  await voiceState({ phase: "idle" });
  check(await until(() => status() === ""), "收到空闲事件后退出正在听状态");

  micOpening = null;
  cancelsBefore = cancels();
  await click(mic());
  await voiceState({ phase: "idle" });
  await act(async () => { setShown(false); });
  check(cancels() === cancelsBefore + 1, "开录的通知还没到就收起快问，也会停掉麦克风");
  await act(async () => { setShown(true); });
  await until(() => document.activeElement === input());

  let lateOpened: () => void = () => undefined;
  const lateOpen = new Promise<void>((opened) => { lateOpened = opened; });
  micOpening = () => lateOpen;
  await click(mic());
  await act(async () => { setShown(false); });
  cancelsBefore = cancels();
  await act(async () => { lateOpened(); });
  check(await until(() => cancels() === cancelsBefore + 1, 600), "收起后才打开成功的录音会再取消一次");
  await act(async () => { setShown(true); });
  await until(() => document.activeElement === input());

  let staleOpened: () => void = () => undefined;
  const staleOpen = new Promise<void>((opened) => { staleOpened = opened; });
  micOpening = () => staleOpen;
  await click(mic());
  await act(async () => { setMounted(false); });
  check(liveRecording === null, "切到别的岛页面就停掉快问的麦克风");
  micOpening = null;
  await act(async () => { setMounted(true); });
  await until(() => mic() !== null && document.activeElement === input());
  await click(mic());
  const remounted = liveRecording;
  await act(async () => { staleOpened(); });
  await pause(100);
  check(remounted !== null && liveRecording === remounted, "切走再切回快问，上一次迟到的打开不会取消新录音");
  await act(async () => { setShown(false); });
  await act(async () => { setShown(true); });
  await until(() => document.activeElement === input());

  let failOpen: (reason: unknown) => void = () => undefined;
  const failingOpen = new Promise<void>((_, reject) => { failOpen = reject; });
  micOpening = () => failingOpen;
  cancelsBefore = cancels();
  await click(mic());
  await act(async () => { setShown(false); });
  await act(async () => { failOpen({ code: "voiceInput.micFailed", message: "Could not use the microphone." }); });
  await pause(80);
  micOpening = null;
  await act(async () => { setShown(true); });
  await until(() => document.activeElement === input());
  check(status() === "" && cancels() === cancelsBefore + 1, "收起后上一轮打开失败不会在下次打开时残留报错，也不会多发取消");

  await type("什么是 RAG");
  await key("Enter");
  check(await until(() => $$(".ask-panel__action").length === 3), "最后停在一轮完整的回答上");
  check(await until(() => status() === ""), "提示过一会儿自己消失");
  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
}
