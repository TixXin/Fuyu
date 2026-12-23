import "../../../src/desktop/ui/styles/tokens.css";
import { act, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { translatorV1 } from "@fuyu/plugin-services";
import { I18nProvider, useLocale } from "../../../src/desktop/ui/i18n";
import { windowServices } from "../../../src/desktop/ui/features/plugin-kernel/services";
import { TranslationPanel } from "../../../src/desktop/ui/features/translation/TranslationPanel";
import { useQuickTranslation } from "../../../src/desktop/ui/features/translation/useQuickTranslation";
import { until } from "../shared/pollUntil";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
localStorage.clear();
const PRIVATE_CONTENT = "482913";
mockIPC((command, args) => {
  if (command !== "read_translation_clipboard") return null;
  return (args as { automatic?: boolean } | undefined)?.automatic ? null : PRIVATE_CONTENT;
}, { shouldMockEvents: true });

let engineFailure: Error | null = null;
let answer: () => Promise<string> = async () => "Hello";
const provided = windowServices.provide(translatorV1, {
  translate: async () => ({ text: await answer(), engine: "deepseek" }),
  rewrite: async () => { throw new Error("unused"); },
  engines: async () => {
    if (engineFailure) throw engineFailure;
    return { engines: [{ engine: "deepseek", hasSecret: true }] };
  },
}, { owner: "translation" });

let changeLocale: (locale: "zh-CN" | "en") => void = () => undefined;
const openSettings = () => undefined;
function Peek() {
  const peek = useQuickTranslation(true);
  return <p id="peek">{peek ?? ""}</p>;
}
function Page() {
  const { setLocale } = useLocale();
  useEffect(() => { changeLocale = setLocale; }, [setLocale]);
  return <><TranslationPanel isOpen onOpenSettings={openSettings} /><Peek /></>;
}

const results = document.getElementById("results")!;
const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const $ = <T extends HTMLElement = HTMLElement>(selector: string) => document.querySelector<T>(selector);
const output = () => $(".translation-panel__output")?.textContent ?? "";
const alertText = () => $(".translation-panel__state--error strong")?.textContent ?? "";
const type = (value: string) => act(async () => {
  const field = $<HTMLTextAreaElement>(".translation-panel textarea")!;
  Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(field, value);
  field.dispatchEvent(new Event("input", { bubbles: true }));
});
const source = () => $<HTMLTextAreaElement>(".translation-panel textarea")?.value ?? "";
const submit = () => act(async () => { $(".translation-panel__primary")?.click(); });
const engineChanged = () => act(async () => { provided.emit("changed", {}); });

try {
  await act(async () => { createRoot(document.getElementById("page")!).render(<I18nProvider><Page /></I18nProvider>); });
  await until(() => $(".translation-panel__provider--no-key") === null);

  check(source() === "", "打开面板时不填入带隐私标记的剪贴板内容");
  await act(async () => { $(".translation-panel__pane--source .translation-panel__icon")?.click(); });
  check(await until(() => source() === PRIVATE_CONTENT), "用户自己点粘贴时照常填入");

  await type("nihao");
  await act(async () => {
    $(".translation-panel textarea")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", keyCode: 229, bubbles: true, cancelable: true }));
  });
  check(output() === "" && !$(".translation-panel__state--error"), "用输入法按回车上屏时不翻译");
  await type("你好");
  await submit();
  check(await until(() => output() === "Hello"), "翻译出结果");
  await act(async () => { $(".translation-panel__pane--result .translation-panel__icon")?.click(); });
  check(await until(() => $(".translation-panel__copied") !== null), "复制后标出已复制");
  answer = async () => "Hi there";
  await submit();
  check(await until(() => output() === "Hi there"), "重新翻译出新结果");
  check($(".translation-panel__copied") === null, "新结果还没复制过，不标已复制");

  engineFailure = Object.assign(new Error("插件宿主没有响应"), { code: "failed" });
  await engineChanged();
  check(await until(() => alertText() !== ""), "读不到引擎状态时给出原因");
  engineFailure = null;
  await engineChanged();
  check(await until(() => alertText() === "" && output() === "Hi there"), "引擎恢复后错误自己消失，原来的译文回来");

  answer = async () => { throw Object.assign(new Error("额度用完了"), { code: "failed" }); };
  await submit();
  check(await until(() => alertText() !== ""), "翻译失败时给出原因");
  await engineChanged();
  check(alertText() !== "", "翻译失败的原因不会因为引擎状态刷新而消失");

  answer = async () => "Selected text";
  await act(async () => { await emit("translation-selection", "选中的文字"); });
  check(await until(() => $("#peek")?.textContent === "Selected text"), "划词翻译在收起条上显示译文");
  await act(async () => { changeLocale("en"); });
  check(await until(() => $("#peek")?.textContent === ""), "显示期间换界面语言，译文不会一直留在收起条上");
  await act(async () => { $(".translation-panel__clear-top")?.click(); });

  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
}
