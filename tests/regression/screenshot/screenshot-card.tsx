import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { agentsV1, screenshotActionsV1, translatorV1, type AgentSessionEntry } from "@fuyu/plugin-services";
import { requestTranslationHandoffOpen, takeTranslationHandoff } from "../../../src/desktop/ui/lib/translation-handoff/storage";
import { windowServices } from "../../../src/desktop/ui/features/plugin-kernel/services";
import "../../../src/desktop/ui/features/file-shelf/plugin/services.ts";
import { ScreenshotNotice, ScreenshotNoticeActions } from "../../../src/desktop/ui/features/screenshot/ScreenshotNotice";
import { useScreenshotNotice } from "../../../src/desktop/ui/features/screenshot/useScreenshotNotice";
import { useScreenshotCard } from "../../../src/desktop/ui/features/screenshot/useScreenshotCard";
import { useScreenshotText } from "../../../src/desktop/ui/features/screenshot/useScreenshotText";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });

const calls: { command: string; payload: unknown }[] = [];
let ocrStatus: unknown = null;
mockIPC((command, payload) => {
  calls.push({ command, payload });
  switch (command) {
    case "add_file_shelf_paths": return { items: [] };
    case "screenshot_keep": return "C:\\kept\\Fuyu.png";
    case "ocr_language_status": return ocrStatus;
    default: return null;
  }
}, { shouldMockEvents: true });
mockWindows("main");

const SESSION: AgentSessionEntry = { key: "claude:s1", provider: "claude", sessionId: "s1", cwd: "E:\\Projects\\demo", title: "demo", phase: "running", light: "working", updatedAt: 0, remoteHost: null, listed: true, unseen: false };
const REMOTE: AgentSessionEntry = { ...SESSION, key: "claude:r1", sessionId: "r1", remoteHost: "box" };
let sessions: AgentSessionEntry[] = [SESSION, REMOTE];
const focused: unknown[] = [];
const agents = windowServices.provide(agentsV1, {
  sessions: async () => ({ sessions, others: [] }),
  usage: async () => ({ claude: null, codex: null }),
  focus: async (params) => {
    focused.push(params);
    return { found: true };
  },
  remoteHosts: async () => ({ hosts: [] }),
}, { owner: "agents" });
const setSessions = (next: AgentSessionEntry[]) => {
  sessions = next;
  agents.emit("changed", { count: next.length });
};

const translated: unknown[] = [];
let translatorOff = false;
windowServices.provide(translatorV1, {
  translate: async (params) => {
    translated.push(params);
    if (translatorOff) throw Object.assign(new Error("off"), { code: "not-ready" });
    return { text: "Hello\n  world", engine: "deepseek" as const };
  },
  rewrite: async () => ({ text: "", engine: "deepseek" as const }),
  engines: async () => ({ engines: [] }),
}, { owner: "translation" });

const hostRuns: unknown[] = [];
windowServices.provide(screenshotActionsV1, {
  list: async () => ({
    actions: [{ id: "todos.note", label: { "zh-CN": "放进今日笔记", en: "Add to today's note" }, icon: "notebook" as const, order: 30, disabled: false, keeps: true }],
  }),
  run: async (params) => {
    hostRuns.push(params);
    return { message: "已放进今日笔记", dismiss: false };
  },
}, { owner: "screenshot" });

function Peek() {
  const peek = useScreenshotText();
  return <span className="peek">{peek ?? ""}</span>;
}

function Harness() {
  const card = useScreenshotCard(8);
  const notice = useScreenshotNotice(card, true);
  return (
    <div style={{ position: "relative", width: 360, height: 38, borderRadius: 19, overflow: "hidden" }}>
      <div style={{ display: "flex", alignItems: "center", gap: 8, height: 38, padding: "0 18px", background: "#000" }}>
        {notice.taken && <ScreenshotNotice key={notice.taken.path} notice={notice} />}
        <ScreenshotNoticeActions notice={notice} />
      </div>
      <Peek />
    </div>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <I18nProvider>
      <Harness />
    </I18nProvider>
  </StrictMode>,
);

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const wait = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const called = (command: string) => calls.filter((call) => call.command === command);
const card = () => document.querySelector<HTMLElement>(".screenshot-notice");
const button = (label: string) => document.querySelector<HTMLButtonElement>(`.screenshot-notice__actions button[aria-label="${label}"]`);
const PATH = "C:\\Users\\me\\AppData\\Roaming\\com.tixxin.fuyu\\screenshots\\Fuyu_2026-11-12_10-30-15.png";
const THUMB = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

async function runChecks() {
  try {
    await wait(50);
    check(!card(), "Nothing shows before a screenshot");

    await act(async () => { await emit("screenshot-taken", { path: PATH, thumbnail: THUMB, saved: false, source: { app: "Google Chrome", title: "Pull requests", url: "https://github.com/pulls" } }); });
    check(card()?.textContent?.includes("截图已复制") && document.querySelector(".screenshot-notice__thumb"), "A copied screenshot shows the notice with its thumbnail");

    await wait(20);
    await act(async () => { button("放进今日笔记")!.click(); });
    await wait(20);
    check(
      JSON.stringify(called("screenshot_keep")[0]?.payload) === JSON.stringify({ path: PATH }) &&
        JSON.stringify(hostRuns[0]) === JSON.stringify({ id: "todos.note", context: { path: "C:\\kept\\Fuyu.png", saved: false, thumbnail: THUMB, source: { app: "Google Chrome", title: "Pull requests", url: "https://github.com/pulls" }, locale: "zh-CN" } }) &&
        card()?.textContent?.includes("已放进今日笔记"),
      "A host plugin's action shows on the card; one that keeps the picture gets the kept copy, the source and the locale",
    );

    await act(async () => { button("放进文件中转")!.click(); });
    await wait(10);
    check(JSON.stringify(called("add_file_shelf_paths")[0]?.payload) === JSON.stringify({ paths: [PATH] }) && card()?.textContent?.includes("已放进文件中转"), "The shelf button puts the file on the file shelf and says so");

    const input = () => document.querySelector<HTMLInputElement>(".screenshot-notice__input");
    const press = async (key: string) => {
      await act(async () => { input()!.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true })); });
      await wait(20);
    };
    await act(async () => { button("发给 Agent")!.click(); });
    await wait(10);
    check(input() && document.activeElement === input() && input()!.placeholder === "写一句话，回车发送（可不写）" && button("发送")?.getAttribute("aria-pressed") === "true" && !called("screenshot_paste_to_front").length, "Send to an agent first opens a box for a note, without sending yet");
    await press("Escape");
    check(!input() && card()?.textContent?.includes("已放进文件中转"), "Esc closes the box and keeps the card");
    await act(async () => { button("发给 Agent")!.click(); });
    await wait(10);
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input(), " 这个按钮没对齐，修一下 ");
      input()!.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await press("Enter");
    check(JSON.stringify(focused[0]) === JSON.stringify({ provider: "claude", sessionId: "s1", cwd: "E:\\Projects\\demo", title: "demo" }), "With one local agent session, Enter brings that session forward through agents/v1");
    check(
      JSON.stringify(called("screenshot_paste_to_front")[0]?.payload) === JSON.stringify({ path: PATH, text: `这个按钮没对齐，修一下\n来源：Google Chrome — Pull requests\nhttps://github.com/pulls\n"${PATH}"` }) && !card(),
      "…pastes the note, where the screenshot came from and the file into it, and closes the card",
    );

    await act(async () => { await emit("screenshot-taken", { path: `${PATH}3`, thumbnail: THUMB, saved: false, source: null }); });
    await act(async () => { button("发给 Agent")!.click(); });
    await wait(10);
    await press("Enter");
    check(JSON.stringify(called("screenshot_paste_to_front")[1]?.payload) === JSON.stringify({ path: `${PATH}3` }) && !card(), "With no note and no source, Enter sends just the file, as before");

    await act(async () => { setSessions([]); });
    await wait(10);
    await act(async () => { await emit("screenshot-taken", { path: `${PATH}2`, thumbnail: null, saved: true }); });
    await wait(10);
    check(card()?.textContent?.includes("截图已保存") && button("发给 Agent")?.disabled, "A saved one says so; without a session, sending is off");

    await act(async () => { await emit("screenshot-taken", { path: `${PATH}2`, thumbnail: null, saved: true, uncopied: true }); });
    check(card()?.textContent?.includes("截图已保存，但没复制上"), "Saved but not copied: the card says both");

    await act(async () => { button("关闭")!.click(); });
    check(!card(), "Close takes the card away");

    const peek = () => document.querySelector(".peek")?.textContent;
    await act(async () => { await emit("screenshot-text", " abc\n def "); });
    check(peek() === "已复制识别的文字：abc def", "Recognized text shows on one line");
    for (const [payload, line] of [
      [{ missed: "copy", kept: true, text: null }, "截图没复制上，剪贴板可能正被别的程序占着；图在截图历史里"],
      [{ missed: "copy", kept: false, text: null }, "截图没复制上，剪贴板可能正被别的程序占着；请再截一次"],
      [{ missed: "save", kept: true, text: null }, "长截图没保存成，请检查保存位置和磁盘空间；图在截图历史里"],
      [{ missed: "copyAfterSave", kept: true, text: null }, "截图已保存，但没复制上"],
      [{ missed: "text", kept: false, text: " 一段\n文字 " }, "认出的文字没复制上，剪贴板可能正被别的程序占着；点这里查看"],
    ] as const) {
      await act(async () => { await emit("screenshot-undelivered", payload); });
      check(peek() === line, `What could not be delivered is said on the island: ${payload.missed}, kept ${payload.kept}`);
    }
    requestTranslationHandoffOpen();
    check(takeTranslationHandoff()?.source === "一段\n文字", "Text that was not copied can still be opened from that line");
    const english = "The quick brown foxjumps ove r the lazy dog";
    await act(async () => { await emit("screenshot-text", english); });
    await wait(10);
    check(peek() === `已复制识别的文字：${english}` && called("ocr_language_status").length === 1, "English text asks which recognizers Windows has; when nothing is missing it shows as usual");
    ocrStatus = { installed: [{ tag: "zh-Hans-CN", name: "中文(简体，中国)" }], latin: null, latinMissing: true };
    await act(async () => { await emit("screenshot-text", english); });
    await wait(10);
    check(peek()?.startsWith("已复制。英文可能认错：Windows 没装英语的文字识别"), "With only a Chinese recognizer, the island says why the English may be wrong");
    await act(async () => { await emit("screenshot-text", english); });
    await wait(10);
    check(peek() === `已复制识别的文字：${english}` && called("ocr_language_status").length === 2, "It says so once; after that the text shows as usual without asking again");
    await act(async () => { await emit("screenshot-text", " "); });
    await wait(10);
    check(peek() === "截图里没有识别到文字", "A picture without text says so while Windows can read text");
    ocrStatus = { installed: [], latin: null, latinMissing: false };
    for (const event of ["screenshot-text", "screenshot-translate"]) {
      await act(async () => { await emit(event, ""); });
      await wait(10);
      check(peek()?.startsWith("认不了字：Windows 没装文字识别的语言"), `With no recognizer at all, ${event} says what is missing instead of blaming the picture`);
    }
    await act(async () => { await emit("screenshot-translate", "你好"); });
    await wait(10);
    check(JSON.stringify(translated[0]) === JSON.stringify({ text: "你好" }) && peek() === "Hello world", "Translate sends the text to translator/v1 without a direction and shows the answer on one line");
    translatorOff = true;
    await act(async () => { await emit("screenshot-translate", "再见"); });
    await wait(10);
    check(peek() === "AI 服务当前不可用，暂时无法翻译截图", "With AI services unavailable, translating says so");

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

void runChecks();
