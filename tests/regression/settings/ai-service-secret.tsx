import { act, useState } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import { translatorV1 } from "@fuyu/plugin-services";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import "../../../src/desktop/ui/windows/settings/LayoutEditor.css";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { AiServiceGroup } from "../../../src/desktop/ui/features/ai-services/AiServiceGroup";
import { windowServices } from "../../../src/desktop/ui/features/plugin-kernel/services";
import { loadSettings, type TranslationSettings } from "../../../src/desktop/ui/lib/ai-services/storage";
import { until } from "../shared/pollUntil";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
localStorage.clear();
type Test = { provider: string; pass: () => void; fail: (reason: Error) => void };
const tests: Test[] = [];
mockIPC((command, payload) => {
  const args = (payload ?? {}) as Record<string, unknown>;
  if (command === "has_translation_secret") return true;
  if (command === "translate_text") return new Promise<string>((done, reject) => { tests.push({ provider: String(args.provider), pass: () => done("你好"), fail: reject }); });
  return null;
}, { shouldMockEvents: true });
windowServices.provide(translatorV1, {
  translate: async () => { throw new Error("unused"); },
  rewrite: async () => { throw new Error("unused"); },
  engines: async () => ({ engines: ["deepseek", "openai"].map((engine) => ({ engine, hasSecret: true })) }),
}, { owner: "ai-services" });

let pick: (provider: "deepseek" | "openai") => void = () => undefined;
function Page() {
  const [settings, setSettings] = useState<TranslationSettings>(() => ({ ...loadSettings(), provider: "deepseek" }));
  pick = (provider) => setSettings((current) => ({ ...current, provider }));
  return <AiServiceGroup settings={settings} setSettings={setSettings} />;
}

const results = document.getElementById("results")!;
const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const page = document.getElementById("page")!;
const button = (label: string) => [...page.querySelectorAll("button")].find((item) => item.textContent?.trim() === label) ?? null;
const testButton = () => button("测试连接");
const alertText = () => page.querySelector("[role='alert']")?.textContent ?? "";
const notice = () => [...page.querySelectorAll("[role='status']")].map((item) => item.textContent).join("");
const choose = (provider: "deepseek" | "openai") => act(async () => { pick(provider); });

try {
  await act(async () => { createRoot(page).render(<I18nProvider><Page /></I18nProvider>); });
  check(await until(() => testButton() !== null), "存过密钥的服务商可以测试");
  await act(async () => { testButton()!.click(); });
  check(await until(() => tests.length === 1 && tests[0].provider === "deepseek" && testButton() === null), "测试时按钮写明正在测试");
  await choose("openai");
  check(await until(() => testButton() !== null && !(testButton() as HTMLButtonElement).disabled), "换到另一家时可以马上测它，不用等上一家");
  await act(async () => { tests[0].fail(new Error("DeepSeek 连不上")); });
  await act(async () => { await new Promise((done) => setTimeout(done, 100)); });
  check(alertText() === "", "上一家的失败不显示在这一家下面");

  await act(async () => { testButton()!.click(); });
  await until(() => tests.length === 2);
  await choose("deepseek");
  await act(async () => { tests[1].pass(); });
  await act(async () => { await new Promise((done) => setTimeout(done, 100)); });
  check(!notice().includes("连接正常"), "另一家测试通过也不算到这一家头上");

  await act(async () => { testButton()!.click(); });
  await until(() => tests.length === 3);
  await act(async () => { tests[2].fail(new Error("DeepSeek 连不上")); });
  check(await until(() => alertText().includes("DeepSeek 连不上")), "没换服务商时照常显示失败原因");

  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
}
