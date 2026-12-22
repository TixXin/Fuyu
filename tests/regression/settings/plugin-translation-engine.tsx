import { act } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import { createServiceProxy } from "@fuyu/plugin-base/client";
import { translatorV1 } from "@fuyu/plugin-services";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import "../../../src/desktop/ui/windows/settings/LayoutEditor.css";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { AiServiceGroup } from "../../../src/desktop/ui/features/ai-services/AiServiceGroup";
import "../../../src/desktop/ui/features/ai-services/plugin/services";
import { windowServices } from "../../../src/desktop/ui/features/plugin-kernel/services";
import { loadSettings, STORAGE_KEY } from "../../../src/desktop/ui/lib/ai-services/storage";
import { useTranslationSettings } from "../../../src/desktop/ui/lib/ai-services/useTranslationSettings";
import { until } from "../shared/pollUntil";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
localStorage.clear();
localStorage.setItem(STORAGE_KEY, JSON.stringify({ provider: "ecdict" }));
const native: string[] = [];
mockIPC((command) => {
  if (command === "has_translation_secret") return false;
  if (command === "translate_text") native.push(command);
  return null;
}, { shouldMockEvents: true });

const DICTIONARY = { engine: "ecdict", hasSecret: true, label: { "zh-CN": "离线词典", en: "Offline dictionary" }, defaultModel: "offline" };
let hostEngines: (typeof DICTIONARY)[] = [];
const asked: { method: string; params: unknown }[] = [];
const host = createServiceProxy(async (kind, params) => {
  if (kind !== "service.call") return null;
  const { service, method, params: given } = params as { service: string; method: string; params: { text?: string } | null };
  if (service !== translatorV1.name) throw new Error(`unexpected ${service}`);
  if (method === "engines") return { engines: [{ engine: "deepseek", hasSecret: true }, ...hostEngines] };
  asked.push({ method, params: given });
  return { text: `词典：${given?.text}`, engine: "ecdict" };
});
const online = () => host.update([{ name: translatorV1.name, plugin: "ai-services", methods: [], events: ["changed"] } as never]);

function Page() {
  const [settings, setSettings] = useTranslationSettings();
  return <AiServiceGroup settings={settings} setSettings={setSettings} />;
}

const results = document.getElementById("results")!;
const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const page = document.getElementById("page")!;
const chosen = () => page.querySelector<HTMLElement>("[aria-label='服务商'], [aria-label='翻译服务']")?.textContent ?? "";
const settle = () => act(async () => { await new Promise((done) => setTimeout(done, 50)); });
const translator = windowServices.get(translatorV1);

try {
  await act(async () => { createRoot(page).render(<I18nProvider><Page /></I18nProvider>); });
  await settle();
  check(loadSettings().provider === "ecdict", "插件还没启动时，选过的插件引擎不会被换掉");
  const alone = await translator.engines();
  check(alone.engines.length === 7 && alone.engines.every(({ hasSecret }) => !hasSecret), "插件宿主没连上时，内置的服务商照常列出");
  const refused = await translator.translate({ text: "apple" }).then(() => null, (error: { code?: string }) => error.code);
  check(refused === "not-ready", "这时用插件引擎翻译会说明没准备好");

  hostEngines = [DICTIONARY];
  await act(async () => { windowServices.attach(host); online(); });
  check(await until(() => chosen().includes("离线词典")), "插件登记的引擎出现在服务商里，用它自己的名字");
  const all = await translator.engines();
  check(all.engines.filter(({ engine }) => engine === "deepseek").length === 1 && all.engines.length === 8, "内置的服务商只列一次");
  const answer = await translator.translate({ text: "apple", direction: "en-zh" });
  check(answer.text === "词典：apple" && answer.engine === "ecdict" && native.length === 0, "用它翻译时交给插件，不发给别的服务");
  check(JSON.stringify(asked) === JSON.stringify([{ method: "translate", params: { text: "apple", direction: "en-zh", engine: { engine: "ecdict", model: null } } }]), "文字、方向和引擎原样交过去");

  hostEngines = [];
  await act(async () => { host.deliver({ service: translatorV1.name, event: "changed", data: {} }); });
  await settle();
  check(loadSettings().provider === "ecdict" && chosen().includes("ecdict"), "插件停用后仍显示选的是哪一个");

  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
}
