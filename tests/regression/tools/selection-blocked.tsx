import "../../../src/desktop/ui/styles/tokens.css";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { translatorV1 } from "@fuyu/plugin-services";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { windowServices } from "../../../src/desktop/ui/features/plugin-kernel/services";
import { useQuickTranslation } from "../../../src/desktop/ui/features/translation/useQuickTranslation";
import { until } from "../shared/pollUntil";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
localStorage.clear();
const commands: string[] = [];
mockIPC((command) => { commands.push(command); return null; }, { shouldMockEvents: true });

const translated: string[] = [];
let finish: (text: string) => void = () => undefined;
windowServices.provide(translatorV1, {
  translate: ({ text }) => {
    translated.push(text);
    return new Promise((resolve) => { finish = (result) => resolve({ text: result, engine: "deepseek" }); });
  },
  rewrite: async () => { throw new Error("unused"); },
  engines: async () => ({ engines: [{ engine: "deepseek", hasSecret: true }] }),
}, { owner: "translation" });

function Peek() {
  return <p id="peek">{useQuickTranslation(true) ?? ""}</p>;
}

const results = document.getElementById("results")!;
const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const peek = () => document.getElementById("peek")?.textContent ?? "";
const send = (event: string, payload: unknown) => act(async () => { await emit(event, payload); });
const BLOCKED = "那个窗口以管理员身份运行，读不到选中的文字";

try {
  await act(async () => { createRoot(document.getElementById("page")!).render(<I18nProvider><Peek /></I18nProvider>); });
  await act(async () => { await new Promise((done) => setTimeout(done, 50)); });

  await send("translation-selection-blocked", null);
  check(peek() === BLOCKED, `目标窗口以管理员身份运行时说明读不到（${peek()}）`);
  check(translated.length === 0 && !commands.includes("read_translation_clipboard"), "没有去翻译剪贴板里的旧文字");

  await send("translation-selection", "hello");
  await until(() => translated.length === 1);
  await send("translation-selection-blocked", null);
  await act(async () => { finish("你好"); await new Promise((done) => setTimeout(done, 50)); });
  check(peek() === BLOCKED, `上一次的译文晚到时不盖住这次的提示（${peek()}）`);

  await send("translation-selection-blocked", "unsaved");
  check(peek() === "没有取选中的文字：会弄丢剪贴板里的内容", `剪贴板存不下来时说明没有取，不和没选中混在一起（${peek()}）`);
  check(translated.length === 1, "这时也没有去翻译剪贴板里的旧文字");
  await send("translation-selection-blocked", "elevated");
  check(peek() === BLOCKED, "带原因的管理员提示不变");

  const handedOver = () => JSON.parse(localStorage.getItem("fuyu-translation-handoff") ?? "null") as { source: string; output: string } | null;
  await send("translation-selection", "first");
  await until(() => translated.length === 2);
  const finishFirst = finish;
  await send("translation-selection", "second");
  await until(() => translated.length === 3);
  await act(async () => { finish("第二段"); await new Promise((done) => setTimeout(done, 50)); });
  await act(async () => { finishFirst("第一段"); await new Promise((done) => setTimeout(done, 50)); });
  check(peek() === "第二段" && handedOver()?.source === "second" && handedOver()?.output === "第二段", `先翻的那段晚到时，点开仍是岛上显示的这一段（${handedOver()?.source}）`);

  await send("translation-selection", "");
  check(peek() === "没有可翻译的文字", "普通窗口没有文字时仍是原来的提示");

  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
}
