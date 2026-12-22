import assert from "node:assert/strict";
import test from "node:test";
import { createEngineRegistry } from "../../../src/desktop/ui/utils/aiEngines.mjs";
import { fromRust, serviceCode, unwrapTranslatorError } from "../../../src/desktop/ui/utils/aiErrors.mjs";
import { isLoopbackCustomBaseUrl, registerTranslationEngine } from "../../../src/desktop/ui/lib/ai-services/providers.ts";
import { DEFAULT_SETTINGS, normalizeTranslationSettings, parseImageModelKey, purposeEngineChoice, reasoningEffortFor, reasoningEffortOf, reasoningEffortParam, resolvePurposeEngine, withPurposeOverride, withReasoningEffort } from "../../../src/desktop/ui/lib/ai-services/storage.ts";
import { buildPurposeProviderOptions, buildVisionModelOptions } from "../../../src/desktop/ui/lib/ai-services/purposeOptions.ts";
import { requestTranslationHandoffOpen, saveTranslationHandoff, takeTranslationHandoff } from "../../../src/desktop/ui/lib/translation-handoff/storage.ts";

test("settings saved before providers existed keep DeepSeek and their shortcut and direction", () => {
  assert.deepEqual(normalizeTranslationSettings({ shortcut: "Ctrl+Q", direction: "en-zh" }), {
    shortcut: "Ctrl+Q",
    direction: "en-zh",
    provider: "deepseek",
    customBaseUrl: "",
    models: {},
    selectionShortcut: "Ctrl+Alt+T",
    pasteClipboardOnOpen: true,
    autoTranslate: false,
    keepOpenWithContent: false,
    imageModels: [],
    reasoningEfforts: {},
    overrides: {},
    customProfiles: [],
    activeCustomProfileId: null,
    disabledProviders: [],
  });
  assert.deepEqual(normalizeTranslationSettings(null), DEFAULT_SETTINGS);
  assert.equal(DEFAULT_SETTINGS.provider, "siliconflow");
  assert.equal(normalizeTranslationSettings({ shortcut: "Alt+Space" }).shortcut, "Ctrl+Shift+F");
  assert.equal(normalizeTranslationSettings({ shortcut: "Alt+C" }).shortcut, "Ctrl+Shift+F");
});

test("provider, custom base URL and per-provider models are kept when valid", () => {
  const settings = normalizeTranslationSettings({
    provider: "custom",
    customBaseUrl: "http://localhost:11434/v1",
    models: { custom: "qwen3:8b", volcengine: "ep-123", "Not Valid": "x", openai: 4 },
  });
  assert.equal(settings.provider, "custom");
  assert.equal(settings.customBaseUrl, "http://localhost:11434/v1");
  assert.deepEqual(settings.models, { custom: "qwen3:8b", volcengine: "ep-123" });
  assert.equal(normalizeTranslationSettings({ provider: "Not Valid" }).provider, "deepseek");
  assert.equal(normalizeTranslationSettings({ provider: "siliconflow" }).provider, "siliconflow");
  assert.deepEqual(normalizeTranslationSettings({ models: "x" }).models, {});
  assert.equal(reasoningEffortParam("default"), null);
  assert.equal(reasoningEffortParam("none"), "none");
});

test("reasoning effort is kept per service and model, and the old single value moves to the service in use", () => {
  assert.deepEqual(normalizeTranslationSettings({}).reasoningEfforts, {});
  const legacy = normalizeTranslationSettings({ provider: "custom", models: { custom: " qwen3:8b " }, reasoningEffort: "none" });
  assert.deepEqual(legacy.reasoningEfforts, { "custom:qwen3:8b": "none" });
  assert.equal(reasoningEffortOf(legacy, "custom", "qwen3:8b"), "none");
  assert.equal(reasoningEffortOf(legacy, "custom", "llama3"), "default", "another model of the same service does not inherit it");
  assert.equal(reasoningEffortFor(legacy, "deepseek", null), null, "another service sends nothing");
  assert.deepEqual(normalizeTranslationSettings({ provider: "deepseek", reasoningEffort: "high" }).reasoningEfforts, { "deepseek:": "high" }, "a blank model is the service's default model");
  for (const old of ["default", "xhigh", 3]) assert.deepEqual(normalizeTranslationSettings({ reasoningEffort: old }).reasoningEfforts, {});
  assert.deepEqual(normalizeTranslationSettings({ reasoningEffort: "high", reasoningEfforts: { "openai:gpt": "low" } }).reasoningEfforts, { "openai:gpt": "low" }, "once the new field exists the old value is ignored");
  assert.deepEqual(normalizeTranslationSettings({ reasoningEfforts: { "openai:gpt": "low", "kimi:x": "default", "kimi:y": "xhigh", nocolon: "high", "a:b": 1 } }).reasoningEfforts, { "openai:gpt": "low" });
  assert.deepEqual(normalizeTranslationSettings({ reasoningEfforts: ["openai:gpt"] }).reasoningEfforts, {});

  let settings = withReasoningEffort(DEFAULT_SETTINGS, "siliconflow", "", "low");
  settings = withReasoningEffort(settings, "openai", "gpt-5", "high");
  assert.equal(reasoningEffortFor(settings, "siliconflow", null), "low");
  assert.equal(reasoningEffortFor(settings, "openai", "gpt-5"), "high");
  settings = withReasoningEffort(settings, "siliconflow", "", "default");
  assert.deepEqual(settings.reasoningEfforts, { "openai:gpt-5": "high" }, "going back to default removes the entry");
  assert.deepEqual(normalizeTranslationSettings(JSON.parse(JSON.stringify(settings))).reasoningEfforts, settings.reasoningEfforts, "saved values read back the same");
});

test("clipboard fill stays on, auto-translate stays off unless switched, and empty shortcuts stay off while missing ones get defaults", () => {
  const settings = normalizeTranslationSettings({ pasteClipboardOnOpen: false, autoTranslate: true, shortcut: "", selectionShortcut: "" });
  assert.equal(settings.pasteClipboardOnOpen, false);
  assert.equal(settings.autoTranslate, true);
  assert.equal(settings.shortcut, "");
  assert.equal(settings.selectionShortcut, "");
  assert.equal(normalizeTranslationSettings({ shortcut: "   ", selectionShortcut: "  " }).shortcut, "");
  assert.equal(normalizeTranslationSettings({ shortcut: "   ", selectionShortcut: "  " }).selectionShortcut, "");
  assert.equal(normalizeTranslationSettings({}).shortcut, "Ctrl+Shift+F");
  assert.equal(normalizeTranslationSettings({}).selectionShortcut, "Ctrl+Alt+T");
  assert.equal(normalizeTranslationSettings({ shortcut: null, selectionShortcut: 123 }).shortcut, "Ctrl+Shift+F");
  assert.equal(normalizeTranslationSettings({ shortcut: null, selectionShortcut: 123 }).selectionShortcut, "Ctrl+Alt+T");
  assert.equal(normalizeTranslationSettings({ autoTranslate: "yes" }).autoTranslate, false);
});

test("loopback custom base URLs allow keyless translation while remote or malformed URLs still require a key", () => {
  assert.equal(isLoopbackCustomBaseUrl("http://localhost:11434/v1"), true);
  assert.equal(isLoopbackCustomBaseUrl("http://127.0.0.1:8080"), true);
  assert.equal(isLoopbackCustomBaseUrl("http://[::1]:11434/v1"), true);
  assert.equal(isLoopbackCustomBaseUrl("https://localhost:8443/v1"), true);
  assert.equal(isLoopbackCustomBaseUrl("https://api.example.com/v1"), false);
  assert.equal(isLoopbackCustomBaseUrl("http://192.168.1.5:11434/v1"), false);
  assert.equal(isLoopbackCustomBaseUrl("http://user:pass@localhost:11434/v1"), false);
  assert.equal(isLoopbackCustomBaseUrl("http://localhost:11434/v1?key=1"), false);
  assert.equal(isLoopbackCustomBaseUrl(""), false);
  assert.equal(isLoopbackCustomBaseUrl("localhost:11434"), false);
});

test("the window takes a quick result only right after the island asked to open it", () => {
  const values = new Map();
  const previous = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
  Object.defineProperty(globalThis, "localStorage", {
    configurable: true,
    value: { getItem: (key) => values.get(key) ?? null, setItem: (key, value) => values.set(key, String(value)), removeItem: (key) => values.delete(key) },
  });
  try {
    saveTranslationHandoff("hello", "你好");
    assert.equal(takeTranslationHandoff(), null, "an ordinary open stays blank");
    requestTranslationHandoffOpen();
    const now = Date.now();
    assert.equal(takeTranslationHandoff(now + 6_000), null, "a stale open request is ignored");
    requestTranslationHandoffOpen();
    assert.deepEqual(takeTranslationHandoff(), { source: "hello", output: "你好" });
    assert.equal(takeTranslationHandoff(), null, "it is consumed once");
    assert.equal(values.has("fuyu-translation-handoff"), false, "the text is gone once it was taken");
    saveTranslationHandoff("secret", "机密");
    assert.equal(takeTranslationHandoff(Date.now() + 61_000), null);
    assert.equal(values.has("fuyu-translation-handoff"), false, "an old text is dropped instead of kept");
  } finally {
    if (previous) Object.defineProperty(globalThis, "localStorage", previous);
    else delete globalThis.localStorage;
  }
});

test("an engine a plugin adds stays chosen before the plugin starts, and other unknown values fall back", async () => {
  for (const provider of [undefined, "", 7, "Not An Engine", "../x"]) assert.equal(normalizeTranslationSettings({ provider }).provider, "deepseek");
  assert.deepEqual(normalizeTranslationSettings({ provider: "ollama", models: { ollama: "llama3.3" }, disabledProviders: ["ecdict"] }).models, { ollama: "llama3.3" });
  assert.deepEqual(normalizeTranslationSettings({ provider: "ollama", disabledProviders: ["ecdict", "Not An Engine"] }).disabledProviders, ["ecdict"]);
  const dispose = registerTranslationEngine({
    engine: "ollama",
    label: { "zh-CN": "本地 Ollama", en: "Local Ollama" },
    defaultModel: "qwen3:8b",
    translate: ({ text, direction, model }) => `[${direction}:${model}] ${text}`,
  });
  try {
    const normalized = normalizeTranslationSettings({ provider: "ollama", models: { ollama: "llama3.3" } });
    assert.equal(normalized.provider, "ollama");
    assert.deepEqual(normalized.models, { ollama: "llama3.3" });
  } finally {
    dispose();
  }
  assert.equal(normalizeTranslationSettings({ provider: "ollama" }).provider, "ollama");

  const registry = createEngineRegistry();
  let notified = 0;
  registry.subscribe(() => {
    notified += 1;
  });
  const off = registry.register({
    engine: "local-llm",
    hasSecret: () => true,
    translate: ({ text }) => ({ text: text.toUpperCase() }),
  });
  assert.equal(notified, 1);
  assert.deepEqual(await registry.get("local-llm").translate({ text: "hello" }), { text: "HELLO", engine: "local-llm" });
  assert.equal(registry.get("local-llm").rewrite, null);
  off();
  assert.equal(notified, 2);
  assert.equal(registry.get("local-llm"), null);
});

test("purpose overrides normalize safely, preserve legacy data, and resolve translate / ask / vision independently", () => {
  assert.deepEqual(normalizeTranslationSettings({ provider: "siliconflow" }).overrides, {});
  const normalized = normalizeTranslationSettings({
    provider: "siliconflow",
    models: { siliconflow: "Qwen/Qwen3-8B", deepseek: "deepseek-chat", openai: "gpt-4o" },
    imageModels: ["openai:gpt-4o", "custom:qwen2.5vl:7b"],
    overrides: {
      translate: { provider: " ecdict ", model: " v1 " },
      ask: { provider: "deepseek", model: "" },
      vision: { provider: "openai", model: "gpt-4o" },
    },
  });
  assert.deepEqual(normalized.overrides, {
    translate: { provider: "ecdict", model: "v1" },
    ask: { provider: "deepseek", model: "" },
    vision: { provider: "openai", model: "gpt-4o" },
  });
  assert.deepEqual(resolvePurposeEngine(normalized, "translate"), { provider: "ecdict", model: "v1" });
  assert.deepEqual(resolvePurposeEngine(normalized, "ask"), { provider: "deepseek", model: "deepseek-chat" });
  assert.deepEqual(resolvePurposeEngine(normalized, "vision"), { provider: "openai", model: "gpt-4o" });
  assert.deepEqual(purposeEngineChoice(normalized, "vision"), { engine: "openai", model: "gpt-4o" });

  const askOnly = withPurposeOverride(normalized, "vision", null);
  assert.equal(askOnly.overrides.vision, undefined);
  assert.deepEqual(resolvePurposeEngine(askOnly, "vision"), { provider: "siliconflow", model: "Qwen/Qwen3-8B" });
  assert.deepEqual(purposeEngineChoice(askOnly, "vision"), { engine: "siliconflow", model: "Qwen/Qwen3-8B" });

  const none = withPurposeOverride(askOnly, "ask", null);
  assert.equal(purposeEngineChoice(none, "vision"), undefined);

  const rejected = normalizeTranslationSettings({
    overrides: {
      ask: { provider: "ecdict", model: "" },
      vision: { provider: "ecdict", model: "v1" },
      translate: { provider: "", model: "x" },
    },
  });
  assert.deepEqual(rejected.overrides, {});
  assert.deepEqual(parseImageModelKey("custom:qwen2.5vl:7b"), { provider: "custom", model: "qwen2.5vl:7b" });
  assert.equal(parseImageModelKey("broken"), null);
});

test("purpose option builders list only configured providers and vision-marked models", () => {
  const engines = [
    { engine: "deepseek", hasSecret: true },
    { engine: "openai", hasSecret: true },
    { engine: "siliconflow", hasSecret: false },
    { engine: "custom", hasSecret: false },
    { engine: "ecdict", hasSecret: true, label: { "zh-CN": "ECDICT", en: "ECDICT" } },
  ];
  const label = (id) => ({ deepseek: "DeepSeek", openai: "OpenAI", custom: "Custom", ecdict: "ECDICT" }[id] ?? id);

  const translateOptions = buildPurposeProviderOptions({
    engines,
    customBaseUrl: "http://127.0.0.1:11434/v1",
    allowPluginEngines: true,
    providerLabel: label,
  });
  assert.deepEqual(translateOptions.map((item) => item.value), ["deepseek", "openai", "custom", "ecdict"]);

  const askOptions = buildPurposeProviderOptions({
    engines,
    customBaseUrl: "https://api.example.com/v1",
    allowPluginEngines: false,
    providerLabel: label,
  });
  assert.deepEqual(askOptions.map((item) => item.value), ["deepseek", "openai"]);

  const settings = normalizeTranslationSettings({
    provider: "deepseek",
    customBaseUrl: "http://localhost:11434/v1",
    imageModels: ["openai:gpt-4o", "siliconflow:Qwen2.5-VL", "custom:qwen2.5vl:7b"],
  });
  const visionOptions = buildVisionModelOptions({ settings, engines, providerLabel: label });
  assert.deepEqual(visionOptions, [
    { value: "openai:gpt-4o", label: "OpenAI · gpt-4o" },
    { value: "custom:qwen2.5vl:7b", label: "Custom · qwen2.5vl:7b" },
  ]);
});

test("aiErrors maps Rust error codes to service codes and unwraps them back for UI display", () => {
  assert.equal(serviceCode("translation.noKey"), "no-secret");
  assert.equal(serviceCode("translation.noAddress"), "no-address");
  assert.equal(serviceCode("ai.empty"), "empty-text");
  assert.equal(serviceCode("translation.tooLong"), "bad-params");
  assert.equal(serviceCode("translation.http"), "engine-failed");
  assert.equal(serviceCode(null), "failed");
  const wrapped = fromRust({ code: "translation.noKey", message: "missing key", data: { args: { provider: "openai" }, detail: "401" } });
  assert.equal(wrapped.code, "no-secret");
  assert.deepEqual(unwrapTranslatorError(wrapped), { code: "translation.noKey", message: "missing key", args: { provider: "openai" }, detail: "401" });
  const plain = new Error("network");
  assert.equal(unwrapTranslatorError(plain), plain);
});
