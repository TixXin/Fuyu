import "../../../src/desktop/ui/styles/tokens.css";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { todosV1 } from "@fuyu/plugin-services";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { windowServices } from "../../../src/desktop/ui/features/plugin-kernel/services";
import { useIslandVoiceInput } from "../../../src/desktop/ui/features/voice-input/useIslandVoiceInput";
import { until } from "../shared/pollUntil";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
mockIPC((command) => (command === "voice_input_state" ? { phase: "idle" } : null), { shouldMockEvents: true });

const added: string[] = [];
const noted: unknown[] = [];
let addTodo: (title: string) => Promise<void> = async () => undefined;
windowServices.provide(todosV1, {
  list: async () => ({ date: "2026-12-01", todos: [], scheduled: [], activeTodoId: null }),
  days: async () => ({ days: [] }),
  add: async (params) => {
    added.push(params.title);
    await addTodo(params.title);
    return { id: "t1", title: params.title, completed: false, createdAt: 1 };
  },
  update: async () => { throw new Error("unused"); },
  remove: async ({ id }) => ({ id }),
  note: async () => { throw new Error("unused"); },
  setNote: async (params) => {
    noted.push(params);
    return { date: "2026-12-01", note: "" };
  },
}, { owner: "todos" });

const openSettings = () => undefined;
const takeClickFocus = async () => undefined;
function Page() {
  const notice = useIslandVoiceInput({ openSettings, takeClickFocus });
  return <>{notice?.content}{notice?.actions}</>;
}

const results = document.getElementById("results")!;
const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const page = document.getElementById("page")!;
const input = () => page.querySelector<HTMLInputElement>(".voice-notice__input");
const note = () => page.querySelector(".voice-notice__text")?.textContent ?? "";
const press = (key: string, init: KeyboardEventInit = {}) => act(async () => {
  input()?.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init }));
});
const say = async (text: string) => {
  await act(async () => { await emit("voice-input-state", { phase: "result", text }); });
  await until(() => input()?.value === text);
};

try {
  await act(async () => { createRoot(page).render(<I18nProvider><Page /></I18nProvider>); });
  await act(async () => { await new Promise((done) => setTimeout(done, 50)); });

  await say("明天交周报");
  check(input()?.value === "明天交周报", "识别结果出现在可以改的草稿里");
  await press("Escape", { isComposing: true });
  check(input()?.value === "明天交周报", "输入法组字时按 Esc 只取消候选，草稿还在");
  await press("Escape");
  check(!input(), "不在组字时按 Esc 关掉草稿");

  await say(" 带伞 ");
  await act(async () => { page.querySelector<HTMLButtonElement>('button[aria-label="追加到今天的笔记"]')!.click(); });
  check(await until(() => note() === "已追加到今天的笔记"), "追加到笔记后提示");
  check(JSON.stringify(noted) === JSON.stringify([{ append: "带伞" }]), "只把新的一行交给待办去追加，不回写整篇笔记");

  let finish: () => void = () => undefined;
  addTodo = () => new Promise((done) => { finish = done; });
  await say("买牛奶");
  await press("Enter");
  await press("Enter", { repeat: true });
  await press("Enter");
  check(added.join(",") === "买牛奶", "还没存完时再按回车不会存第二条");
  check(input()?.readOnly === true, "还没存完时不能再改草稿，免得新改的字没存上");
  await act(async () => { finish(); });
  check(await until(() => note() === "已存为待办"), "存完后提示");

  addTodo = async () => { throw Object.assign(new Error("待办文件写不进去"), { code: "failed" }); };
  await say("订会议室");
  await press("Enter");
  check(await until(() => note() !== ""), "存不进去时说明原因");
  check(await until(() => input()?.value === "订会议室" && !input()?.readOnly, 5000), "说明之后草稿还在，可以再存一次");
  addTodo = async () => undefined;
  await press("Enter");
  check(await until(() => note() === "已存为待办"), "再按回车能存进去");

  addTodo = async () => { throw Object.assign(new Error("off"), { code: "not-ready" }); };
  await say("寄快递");
  await press("Enter");
  check(await until(() => note().includes("待办")), "待办关着时说明原因");
  check(await until(() => input()?.value === "寄快递", 5000), "待办关着时草稿也不会丢");

  let failClosedSave: (error: unknown) => void = () => undefined;
  addTodo = () => new Promise((_, reject) => { failClosedSave = reject; });
  await press("Enter");
  await press("Escape");
  check(!input(), "保存途中按 Esc 立刻关掉草稿");
  await act(async () => { failClosedSave(Object.assign(new Error("写失败"), { code: "failed" })); });
  check(note() !== "" && !input(), "关掉草稿后旧保存失败会说明原因");
  await say("改天再说");
  check(!input()?.readOnly, "新草稿不受旧保存影响，可以修改");
  await press("Escape");

  let failOldSave: (error: unknown) => void = () => undefined;
  addTodo = () => new Promise((_, reject) => { failOldSave = reject; });
  await say("上一条");
  await press("Enter");
  await say("下一条");
  await act(async () => { failOldSave(Object.assign(new Error("写失败"), { code: "failed" })); });
  check(input()?.value === "下一条" && note() === "", "旧保存失败不会冲掉新草稿");

  let finishStaleSave: () => void = () => undefined;
  addTodo = () => new Promise((done) => { finishStaleSave = done; });
  await say("旧待办");
  await press("Enter");
  await act(async () => { await emit("voice-input-state", { phase: "recording", startedAtMs: Date.now(), limitSeconds: 120 }); });
  check(await until(() => note() === "正在听"), "保存途中可以开始新一轮录音");
  await act(async () => { finishStaleSave(); });
  check(note() === "正在听", "上一轮草稿保存完成不会冲掉正在进行的录音");

  const state = (payload: Record<string, unknown>) => act(async () => { await emit("voice-input-state", payload); });
  const record = () => state({ phase: "recording", startedAtMs: Date.now(), limitSeconds: 120 });
  await say("还没存的草稿");
  await record();
  await state({ phase: "idle" });
  check(await until(() => input()?.value === "还没存的草稿"), "草稿没存时再录音又取消，草稿还在");
  await record();
  await state({ phase: "result", text: " " });
  check(!input() && note() !== "", "没听清时先说明");
  check(await until(() => input()?.value === "还没存的草稿", 5000), "没听清之后回到原来的草稿");
  await record();
  await state({ phase: "failed", error: { code: "voiceInput.micFailed", message: "Could not use the microphone." } });
  check(!input() && note() !== "", "录音出错时先说明原因");
  await act(async () => { page.querySelector<HTMLButtonElement>(".voice-notice__action[aria-label='关闭']")?.click(); });
  check(input()?.value === "还没存的草稿", "关掉错误提示后回到原来的草稿");
  await press("Escape");
  check(!input(), "在草稿上按 Esc 才真的关掉");
  await record();
  await state({ phase: "idle" });
  check(!input() && note() === "", "关掉过的草稿不会再冒出来");

  addTodo = async () => undefined;
  await say("准备评审报告");
  check(input()?.value === "准备评审报告" && page.querySelectorAll(".voice-notice__action").length === 4, "最后停在带操作按钮的草稿上");

  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
}
