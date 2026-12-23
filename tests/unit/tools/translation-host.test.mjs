import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { aiV1, translatorV1 } from "@fuyu/plugin-services";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { fromRust, serviceCode } from "../../../src/desktop/ui/features/ai-services/host/index.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

function fakeRust(methods) {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const seen = [];
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", async (line) => {
    const message = JSON.parse(line);
    seen.push(message);
    if (message.id === undefined) return;
    const method = methods[message.method];
    if (!method) return write({ id: message.id, error: { code: "no-method", message: `Rust has no method ${message.method}` } });
    try {
      const result = await method(message.params, { progress: (data) => write({ method: "progress", params: { id: message.id, data } }) });
      if (result !== undefined) write({ id: message.id, result });
    } catch (error) {
      write({ id: message.id, error: { code: error.code, message: error.message, ...(error.data ? { data: error.data } : {}) } });
    }
  });
  const rpc = connect({ input: toHost, write: (text) => fromHost.write(text) });
  return { rpc, seen, asked: (method) => seen.filter((message) => message.method === method).map((message) => message.params) };
}

const rustError = (code, data) => Object.assign(new Error(`Rust failed with ${code}`), { code, data });

async function open(methods) {
  const dir = mkdtempSync(join(tmpdir(), "translation-host-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const rust = fakeRust(methods);
  const host = await startHost({ dir, builtins: BUILTINS, rpc: rust.rpc });
  cleanup.push(() => host.stop());
  await host.settle();
  let translator;
  let ai;
  await host.ctx.plugin({ name: "asker", apply: (ctx) => void ((translator = ctx.services.get(translatorV1)), (ai = ctx.services.get(aiV1))) });
  return { host, rust, translator, ai };
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function until(check, ms = 5000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (await check()) return true;
    await sleep(10);
  }
  return check();
}

const ownerOf = (ctx) => ctx?.[Symbol.for("cordis.entry")]?.options?.id ?? null;
const strayHooks = (host, prefix) => {
  const running = new Set(host.status().filter((plugin) => plugin.state === "running").map((plugin) => plugin.id));
  return Object.entries(host.ctx.events._hooks)
    .filter(([name]) => name.startsWith(prefix))
    .reduce((total, [, list]) => total + list.filter((hook) => !running.has(ownerOf(hook.ctx))).length, 0);
};
const strayTimers = (host) => {
  const running = new Set(host.status().filter((plugin) => plugin.state === "running").map((plugin) => plugin.id));
  return Object.entries(host.timers()).filter(([id]) => !running.has(id));
};

test("the ai-services plugin provides translator/v1 and hands the engine choice to Rust", async () => {
  const { host, rust, translator } = await open({
    "translator.translate": (params) => ({ text: "Hello", engine: params.provider ?? "deepseek", extra: "dropped" }),
  });
  const status = host.status().find((plugin) => plugin.id === "ai-services");
  assert.equal(status.state, "running");
  assert.equal(status.kind, "builtin");
  assert.equal(host.services().find((service) => service.name === "translator/v1")?.plugin, "ai-services");
  assert.equal(host.services().find((service) => service.name === "ai/v1")?.plugin, "ai-services");
  assert.deepEqual(await translator.translate({ text: "你好", direction: "auto" }), { text: "Hello", engine: "deepseek" });
  assert.deepEqual(await translator.translate({ text: "你好", direction: "zh-en", engine: { engine: "openai", model: "gpt" } }), { text: "Hello", engine: "openai" });
  for (const engine of [{ engine: "custom", baseUrl: "http://127.0.0.1:8080" }, { engine: "deepseek", baseUrl: "http://127.0.0.1:8080" }, { engine: "openai", baseUrl: null }, { engine: "openai", model: "gpt", secret: "x" }]) {
    await assert.rejects(translator.translate({ text: "你好", direction: "zh-en", engine }), { code: "bad-params" });
  }
  assert.deepEqual(await host.serviceHub.windowCall("service.call", { service: "translator/v1", method: "translate", params: { text: "hi", direction: "en-zh" } }, "main"), {
    text: "Hello",
    engine: "deepseek",
  });
  assert.deepEqual(rust.asked("translator.translate"), [
    { text: "你好", direction: "auto" },
    { text: "你好", direction: "zh-en", provider: "openai", model: "gpt" },
    { text: "hi", direction: "en-zh" },
  ]);
});

test("rewrite passes on the pieces Rust streams and nothing else", async () => {
  const { rust, translator } = await open({
    "translator.rewrite": (params, call) => {
      call.progress({ piece: "Dear " });
      call.progress({ other: true });
      call.progress({ piece: "team" });
      return { text: "Dear team", engine: "deepseek" };
    },
  });
  const pieces = [];
  const result = await translator.rewrite({ text: "hey all", task: "polish" }, { onProgress: (chunk) => pieces.push(chunk) });
  assert.deepEqual(result, { text: "Dear team", engine: "deepseek" });
  assert.deepEqual(pieces, [{ piece: "Dear " }, { piece: "team" }]);
  await translator.rewrite({ text: "hey all", task: "custom", prompt: "formal", engine: { engine: "openai", model: "gpt" } });
  assert.deepEqual(rust.asked("translator.rewrite"), [
    { text: "hey all", task: "polish", prompt: null },
    { text: "hey all", task: "custom", prompt: "formal", provider: "openai", model: "gpt" },
  ]);
});

test("ask sends the whole conversation to Rust and streams the answer back", async () => {
  const { rust, ai } = await open({
    "translator.ask": (params, call) => {
      if (params.messages.length > 1 && params.messages[1].text === "fail") throw rustError("ai.image", { args: { max: 4 } });
      call.progress({ piece: "四" });
      call.progress({ other: true });
      return { text: "四", engine: params.provider ?? "deepseek", local: params.provider === "custom" ? true : "yes" };
    },
  });
  const pieces = [];
  const answer = await ai.ask({ messages: [{ role: "user", text: "二加二" }] }, { onProgress: (chunk) => pieces.push(chunk) });
  assert.deepEqual(answer, { text: "四", engine: "deepseek", local: false });
  assert.deepEqual(pieces, [{ piece: "四" }]);
  const picture = { role: "user", images: ["data:image/png;base64,AA=="] };
  assert.deepEqual(await ai.ask({ messages: [picture], system: "Be terse.", engine: { engine: "custom", model: "qwen3" } }), { text: "四", engine: "custom", local: true });
  await assert.rejects(ai.ask({ messages: [{ role: "user", text: "x" }, { role: "user", text: "fail" }] }), { code: "bad-params", data: { reason: "ai.image", args: { max: 4 } } });
  await assert.rejects(ai.ask({ messages: [], engine: { engine: "openai", secret: "x" } }), { code: "bad-params" });
  assert.ok(!Object.hasOwn(translatorV1.methods, "ask"), "ask lives in ai/v1 so plugins that replace translator/v1 keep working");
  assert.deepEqual(rust.asked("translator.ask").slice(0, 2), [
    { messages: [{ role: "user", text: "二加二", images: [] }], system: null },
    { messages: [{ role: "user", text: "", images: ["data:image/png;base64,AA=="] }], system: "Be terse.", provider: "custom", model: "qwen3" },
  ]);
});

test("status says whether the chosen engine is set up and local, and plugin engines cannot answer", async () => {
  const { rust, ai, host } = await open({
    "translator.askStatus": (params) => (params.provider === "custom" ? { engine: "custom", ready: true, local: true, images: true } : { engine: "deepseek", ready: false, local: "no", images: "yes" }),
  });
  assert.deepEqual(await ai.status({}), { engine: "deepseek", ready: false, local: false, images: false });
  assert.deepEqual(await ai.status({ engine: { engine: "custom", model: "qwen3" } }), { engine: "custom", ready: true, local: true, images: true });
  await assert.rejects(ai.status({ engine: { engine: "custom", secret: "x" } }), { code: "bad-params" });
  assert.deepEqual(rust.asked("translator.askStatus"), [{}, { provider: "custom", model: "qwen3" }]);
  await host.ctx.plugin({
    name: "deepl",
    apply: (ctx) => {
      ctx.inject(["translator.engines"], (inner) => inner.translatorEngines.register({ engine: "deepl", translate: ({ text }) => ({ text, engine: "deepl" }) }));
    },
  });
  let status = null;
  for (let tries = 0; tries < 100 && status?.engine !== "deepl"; tries += 1) {
    status = await ai.status({ engine: { engine: "deepl" } });
    if (status.engine !== "deepl") await new Promise((resolve) => setTimeout(resolve, 10));
  }
  assert.deepEqual(status, { engine: "deepl", ready: false, local: false, images: false });
  assert.equal(rust.asked("translator.askStatus").length, 2);
});

test("Rust's error codes become translator/v1 codes and keep the original in data", async () => {
  const failures = {
    "no key": ["translation.noKey", { args: { service: "DeepSeek" } }],
    empty: ["translation.empty"],
    refused: ["translation.status", { args: { service: "DeepSeek", status: 401 } }],
    offline: ["net.unreachable", { args: { service: "DeepSeek" }, detail: "connection refused" }],
    long: ["translation.tooLong", { args: { max: 5000 } }],
    custom: ["translation.noAddress", { args: { service: "自定义接口" } }],
    shape: ["bad-params"],
    crash: ["panic"],
  };
  const { rust, translator } = await open({
    "translator.translate": ({ text }) => {
      const [code, data] = failures[text];
      throw rustError(code, data);
    },
  });
  const failed = (text) => translator.translate({ text, direction: "auto" }).then(() => assert.fail(`${text} should fail`), (error) => ({ code: error.code, data: error.data }));
  assert.deepEqual(await failed("no key"), { code: "no-secret", data: { reason: "translation.noKey", args: { service: "DeepSeek" } } });
  assert.deepEqual(await failed("empty"), { code: "empty-text", data: { reason: "translation.empty" } });
  assert.deepEqual(await failed("refused"), { code: "engine-failed", data: { reason: "translation.status", args: { service: "DeepSeek", status: 401 } } });
  assert.deepEqual(await failed("offline"), { code: "engine-failed", data: { reason: "net.unreachable", args: { service: "DeepSeek" }, detail: "connection refused" } });
  assert.deepEqual(await failed("long"), { code: "bad-params", data: { reason: "translation.tooLong", args: { max: 5000 } } });
  assert.deepEqual(await failed("custom"), { code: "no-address", data: { reason: "translation.noAddress", args: { service: "自定义接口" } } });
  assert.deepEqual(await failed("shape"), { code: "bad-params", data: { reason: "bad-params" } });
  assert.deepEqual(await failed("crash"), { code: "failed", data: { reason: "panic" } });
  await assert.rejects(translator.translate({ text: "x", direction: "auto", engine: "deepseek" }), { code: "bad-params" });
  await assert.rejects(translator.translate(null), { code: "bad-params" });
  assert.equal(rust.asked("translator.translate").length, 8);
});

test("the error mapping covers each kind of Rust code", () => {
  assert.equal(serviceCode("timeout"), "timeout");
  assert.equal(serviceCode("peer-gone"), "peer-gone");
  assert.equal(serviceCode("inactive"), "peer-gone");
  assert.equal(serviceCode("translation.provider"), "bad-params");
  assert.equal(serviceCode("translation.urlScheme"), "bad-params");
  assert.equal(serviceCode("translation.noAddress"), "no-address");
  assert.equal(serviceCode("translation.cutOff"), "engine-failed");
  assert.equal(serviceCode("credential.read"), "engine-failed");
  assert.equal(serviceCode("no-method"), "failed");
  assert.equal(serviceCode(undefined), "failed");
  const error = fromRust({ code: "translation.status", message: "DeepSeek answered HTTP 500", data: { args: { status: 500 }, detail: 3, other: "x" } });
  assert.equal(error.message, "DeepSeek answered HTTP 500");
  assert.deepEqual({ code: error.code, data: error.data }, { code: "engine-failed", data: { reason: "translation.status", args: { status: 500 } } });
  assert.deepEqual(fromRust("boom").data, { reason: "failed" });
});

test("engines lists each engine with only whether it has a secret", async () => {
  const { rust, translator } = await open({
    "translator.engines": () => ({
      engines: [
        { engine: "deepseek", hasSecret: true, secret: "sk-should-not-pass" },
        { engine: "openai", hasSecret: "yes" },
      ],
      extra: 1,
    }),
  });
  const listed = await translator.engines();
  assert.deepEqual(listed, { engines: [{ engine: "deepseek", hasSecret: true }, { engine: "openai", hasSecret: false }] });
  assert.ok(!JSON.stringify(listed).includes("sk-should-not-pass"));
  assert.deepEqual(rust.asked("translator.engines"), [null]);
});

test("turning the ai-services plugin off fails its waiting calls, cancels them in Rust and leaves nothing behind", async () => {
  const { host, rust, translator } = await open({ "translator.translate": () => undefined });
  const waiting = translator.translate({ text: "slow", direction: "auto" });
  assert.ok(await until(() => rust.asked("translator.translate").length === 1));
  const entry = [...host.ctx.loader.entries()].find((candidate) => candidate.options.id === "ai-services");
  entry.update({ disabled: true });
  await assert.rejects(waiting, { code: "peer-gone" });
  const asked = rust.seen.find((message) => message.method === "translator.translate");
  assert.ok(await until(() => rust.seen.some((message) => message.method === "cancel" && message.params.id === asked.id)));
  assert.ok(await until(() => host.status().find((plugin) => plugin.id === "ai-services")?.state !== "running"));
  assert.ok(!host.services().some((service) => service.name === "translator/v1"));
  await assert.rejects(translator.translate({ text: "again", direction: "auto" }), { code: "not-ready" });
  assert.equal(strayHooks(host, "service:"), 0);
  assert.equal(host.rustListeners()["ai-services"], undefined);
  assert.deepEqual(strayTimers(host), []);
});

test("a plugin registers a custom translation engine on translator.engines, and stopping the plugin withdraws it", async () => {
  const { host, rust, translator } = await open({
    "translator.engines": () => ({ engines: [{ engine: "deepseek", hasSecret: true }] }),
  });
  let changes = 0;
  const offChanged = translator.on("changed", () => {
    changes += 1;
  });
  const deeplFiber = await host.ctx.plugin({
    name: "deepl-plugin",
    inject: ["translator.engines"],
    apply(ctx) {
      ctx.translatorEngines.register({
        engine: "deepl",
        label: { "zh-CN": "DeepL 翻译", en: "DeepL" },
        defaultModel: "deepl-pro",
        translate: ({ text, direction, model }) => ({ text: `[${direction}:${model}] ${text}` }),
        rewrite: ({ text, task, model }, caller) => {
          caller.progress({ piece: "part-1 " });
          caller.progress("part-2");
          return `[${task}:${model}] ${text}`;
        },
      });
      assert.throws(
        () => ctx.translatorEngines.register({ engine: "deepseek", translate: () => "no" }),
        { code: "conflict" },
      );
      assert.throws(
        () => ctx.translatorEngines.register({ engine: "deepl", translate: () => "no" }),
        { code: "conflict" },
      );
    },
  });
  assert.ok(await until(() => changes >= 1));
  const listed = await translator.engines();
  assert.deepEqual(listed, {
    engines: [
      { engine: "deepseek", hasSecret: true },
      { engine: "deepl", hasSecret: true, label: { "zh-CN": "DeepL 翻译", en: "DeepL" }, defaultModel: "deepl-pro" },
    ],
  });
  assert.deepEqual(
    await translator.translate({ text: "你好", direction: "zh-en", engine: { engine: "deepl" } }),
    { text: "[zh-en:deepl-pro] 你好", engine: "deepl" },
  );
  const chunks = [];
  assert.deepEqual(
    await translator.rewrite(
      { text: "hello", task: "polish", engine: { engine: "deepl", model: "deepl-next" } },
      { onProgress: (chunk) => chunks.push(chunk) },
    ),
    { text: "[polish:deepl-next] hello", engine: "deepl" },
  );
  assert.deepEqual(chunks, [{ piece: "part-1 " }, { piece: "part-2" }]);
  assert.deepEqual(rust.asked("translator.translate"), []);
  assert.deepEqual(rust.asked("translator.rewrite"), []);

  await deeplFiber.dispose();
  assert.ok(await until(() => changes >= 2));
  assert.deepEqual(await translator.engines(), {
    engines: [{ engine: "deepseek", hasSecret: true }],
  });
  await offChanged();
});

test("when the built-in ai-services plugin is disabled, another plugin can replace translator/v1", async () => {
  const { host, translator } = await open({});
  const entry = [...host.ctx.loader.entries()].find((candidate) => candidate.options.id === "ai-services");
  entry.update({ disabled: true });
  assert.ok(await until(() => !host.services().some((service) => service.name === "translator/v1")));
  const replacement = await host.ctx.plugin({
    name: "custom-translator",
    apply(ctx) {
      ctx.services.provide(translatorV1, {
        translate: ({ text }) => ({ text: `replaced:${text}`, engine: "custom-plugin" }),
        rewrite: ({ text }, caller) => {
          caller.progress({ piece: text });
          return { text: `rewritten:${text}`, engine: "custom-plugin" };
        },
        engines: () => ({ engines: [{ engine: "custom-plugin", hasSecret: true, label: { "zh-CN": "替换翻译", en: "Replaced" } }] }),
      });
    },
  });
  assert.deepEqual(await translator.translate({ text: "hi" }), { text: "replaced:hi", engine: "custom-plugin" });
  await replacement.dispose();
});

test("omitting engine routes to a plugin-registered engine when saved as default, and falls back to Rust otherwise", async () => {
  let defaultEngine = { provider: "deepl", model: "deepl-saved" };
  const { host, rust, translator, ai } = await open({
    "translator.defaultEngine": () => defaultEngine,
    "translator.translate": (params) => ({ text: `rust:${params.text}`, engine: "siliconflow" }),
    "translator.askStatus": () => ({ engine: "siliconflow", ready: true, local: false, images: true }),
  });
  let registered = false;
  const offChanged = translator.on("changed", () => {
    registered = true;
  });
  const deeplFiber = await host.ctx.plugin({
    name: "deepl-default",
    inject: ["translator.engines"],
    apply(ctx) {
      ctx.translatorEngines.register({
        engine: "deepl",
        defaultModel: "deepl-pro",
        translate: ({ text, direction, model }) => ({ text: `[${direction}:${model}] ${text}` }),
        rewrite: ({ text, task, model }) => `[${task}:${model}] ${text}`,
      });
    },
  });
  assert.ok(await until(() => registered));
  await offChanged();
  assert.deepEqual(await translator.translate({ text: "你好", direction: "zh-en" }), { text: "[zh-en:deepl-saved] 你好", engine: "deepl" });
  assert.deepEqual(await translator.rewrite({ text: "hello", task: "polish" }), { text: "[polish:deepl-saved] hello", engine: "deepl" });
  assert.deepEqual(await ai.status({}), { engine: "deepl", ready: false, local: false, images: false });
  await assert.rejects(ai.ask({ messages: [{ role: "user", text: "hi" }] }), { code: "unsupported" });
  assert.equal(rust.asked("translator.translate").length, 0);
  assert.equal(rust.asked("translator.askStatus").length, 0);

  defaultEngine = { provider: "siliconflow", model: "Qwen/Qwen3-8B" };
  assert.deepEqual(await translator.translate({ text: "hi", direction: "en-zh" }), { text: "rust:hi", engine: "siliconflow" });
  assert.deepEqual(await ai.status({}), { engine: "siliconflow", ready: true, local: false, images: true });
  assert.deepEqual(rust.asked("translator.translate"), [{ text: "hi", direction: "en-zh" }]);
  assert.deepEqual(rust.asked("translator.askStatus"), [{}]);

  await deeplFiber.dispose();
});

test("a service picked for one purpose is used even when the default service comes from a plugin", async () => {
  const saved = { translate: "deepl", ask: "openai", vision: "deepl" };
  const fromRust = (engine, more = {}) => () => ({ text: "from Rust", engine, ...more });
  const { host, rust, translator, ai } = await open({
    "translator.defaultEngine": (params) => ({ provider: saved[params?.purpose] ?? "deepl", model: null }),
    "translator.translate": fromRust("siliconflow"),
    "translator.rewrite": fromRust("openai"),
    "translator.ask": fromRust("openai", { local: false }),
  });
  await host.ctx.plugin({ name: "deepl-default", inject: ["translator.engines"], apply: (ctx) => void ctx.translatorEngines.register({ engine: "deepl", translate: ({ text }) => ({ text: `deepl:${text}` }) }) });
  assert.ok(await until(async () => (await translator.translate({ text: "hi" })).engine === "deepl"));
  assert.deepEqual(await ai.ask({ messages: [{ role: "user", text: "2+2" }] }), { text: "from Rust", engine: "openai", local: false });
  assert.equal(rust.asked("translator.ask")[0].provider, undefined, "Rust picks the saved service itself");
  assert.equal((await translator.rewrite({ text: "hey", task: "polish" })).engine, "openai");
  await assert.rejects(ai.ask({ messages: [{ role: "user", text: "what is this", images: ["data:image/png;base64,AA=="] }] }), { code: "unsupported" });
  saved.translate = "siliconflow";
  assert.equal((await translator.translate({ text: "hi" })).engine, "siliconflow");
});
