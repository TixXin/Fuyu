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

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

function fakeRust(methods) {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", async (line) => {
    const message = JSON.parse(line);
    if (message.id === undefined) return;
    const method = methods[message.method];
    if (!method) return write({ id: message.id, error: { code: "no-method", message: `Rust has no method ${message.method}` } });
    try {
      const result = await method(message.params, { progress: (data) => write({ method: "progress", params: { id: message.id, data } }) });
      if (result !== undefined) write({ id: message.id, result });
    } catch (error) {
      write({ id: message.id, error: { code: error.code, message: error.message } });
    }
  });
  return connect({ input: toHost, write: (text) => fromHost.write(text) });
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function until(check, ms = 5000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (check()) return true;
    await sleep(10);
  }
  return check();
}

test("turning Quick translation off keeps ai-services, ai/v1, translator/v1 and translator.engines running (C232)", async () => {
  const dir = mkdtempSync(join(tmpdir(), "ai-services-decouple-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const rpc = fakeRust({
    "translator.translate": (params) => ({ text: `ok:${params.text}`, engine: "siliconflow" }),
    "translator.askStatus": () => ({ engine: "siliconflow", ready: true, local: false, images: true }),
    "translator.engines": () => ({ engines: [{ engine: "siliconflow", hasSecret: true }] }),
  });
  const host = await startHost({ dir, builtins: BUILTINS, rpc });
  cleanup.push(() => host.stop());
  await host.settle();
  let translator;
  let ai;
  await host.ctx.plugin({ name: "checker", apply: (ctx) => void ((translator = ctx.services.get(translatorV1)), (ai = ctx.services.get(aiV1))) });

  const entry = [...host.ctx.loader.entries()].find((candidate) => candidate.options.id === "translation");
  entry.update({ disabled: true });
  assert.ok(await until(() => host.status().find((plugin) => plugin.id === "translation")?.state === "disabled"));
  assert.equal(host.status().find((plugin) => plugin.id === "ai-services")?.state, "running");
  assert.deepEqual(await translator.translate({ text: "hello", direction: "en-zh" }), { text: "ok:hello", engine: "siliconflow" });
  assert.deepEqual(await ai.status({}), { engine: "siliconflow", ready: true, local: false, images: true });

  const extraFiber = await host.ctx.plugin({
    name: "ecdict-sim",
    inject: ["translator.engines"],
    apply(ctx) {
      ctx.translatorEngines.register({ engine: "ecdict", translate: ({ text }) => ({ text: `dict:${text}` }) });
    },
  });
  assert.deepEqual(await translator.translate({ text: "cat", engine: { engine: "ecdict" } }), { text: "dict:cat", engine: "ecdict" });
  await extraFiber.dispose();
});

test("a third-party plugin replacing translator/v1 yields only translator/v1 while ai/v1 stays on ai-services and reclaims on stop (C232)", async () => {
  const dir = mkdtempSync(join(tmpdir(), "ai-services-replace-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(
    join(dir, "custom-translator.mjs"),
    `import { defineService } from "@fuyu/plugin-base/services";
const translatorV1 = defineService("translator/v1", { methods: { translate: true, rewrite: true, engines: true }, events: { changed: true } });
export const name = "custom-translator";
export function apply(ctx) {
  ctx.services.provide(translatorV1, {
    translate: ({ text }) => ({ text: "replaced:" + text, engine: "custom-plugin" }),
    rewrite: ({ text }) => ({ text: "rewritten:" + text, engine: "custom-plugin" }),
    engines: () => ({ engines: [{ engine: "custom-plugin", hasSecret: true }] }),
  });
}
`,
  );
  writeFileSync(join(dir, "plugins.yml"), "- id: custom-translator\n  name: ./custom-translator.mjs\n  replaces:\n    - translator/v1\n");
  const rpc = fakeRust({
    "translator.translate": (params) => ({ text: `builtin:${params.text}`, engine: "siliconflow" }),
    "translator.askStatus": () => ({ engine: "siliconflow", ready: true, local: false, images: false }),
  });
  const host = await startHost({ dir, builtins: BUILTINS, rpc, watch: true });
  cleanup.push(() => host.stop());
  await host.settle();
  let translator;
  let ai;
  await host.ctx.plugin({ name: "checker", apply: (ctx) => void ((translator = ctx.services.get(translatorV1)), (ai = ctx.services.get(aiV1))) });

  assert.equal(host.status().find((plugin) => plugin.id === "ai-services")?.state, "running");
  assert.equal(host.services().find((service) => service.name === "translator/v1")?.plugin, "custom-translator");
  assert.equal(host.services().find((service) => service.name === "ai/v1")?.plugin, "ai-services");
  assert.deepEqual(await translator.translate({ text: "hi" }), { text: "replaced:hi", engine: "custom-plugin" });
  assert.deepEqual(await ai.status({}), { engine: "siliconflow", ready: true, local: false, images: false });

  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  assert.ok(await until(() => host.services().find((service) => service.name === "translator/v1")?.plugin === "ai-services"));
  assert.deepEqual(await translator.translate({ text: "hi" }), { text: "builtin:hi", engine: "siliconflow" });
});

test("machine-translation plugin engines keep auto unless the text is split, and never claim English as the source (D221)", async () => {
  const dir = mkdtempSync(join(tmpdir(), "ai-services-mt-direction-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const rpc = fakeRust({
    "translator.translate": (params) => ({ text: `builtin:${params.direction}:${params.text}`, engine: "siliconflow" }),
    "translator.engines": () => ({ engines: [{ engine: "siliconflow", hasSecret: true }] }),
  });
  const host = await startHost({ dir, builtins: BUILTINS, rpc });
  cleanup.push(() => host.stop());
  await host.settle();

  const seen = [];
  let translator;
  await host.ctx.plugin({
    name: "mt-plugin",
    inject: ["translator.engines"],
    apply(ctx) {
      translator = ctx.services.get(translatorV1);
      ctx.translatorEngines.register({
        engine: "mock-mt",
        translate: ({ text, direction }) => {
          seen.push({ text, direction });
          return { text: `[${direction}]${text}` };
        },
      });
    },
  });

  const singleMixed = await translator.translate({
    text: "确定 取消 Save changes",
    direction: "auto",
    engine: { engine: "mock-mt" },
  });
  assert.deepEqual(seen[0], { text: "确定 取消 Save changes", direction: "auto" });
  assert.equal(singleMixed.text, "[auto]确定 取消 Save changes");

  seen.length = 0;
  const pureChinese = await translator.translate({
    text: "你好世界",
    direction: "auto",
    engine: { engine: "mock-mt" },
  });
  assert.deepEqual(seen[0], { text: "你好世界", direction: "auto" });
  assert.equal(pureChinese.text, "[auto]你好世界");

  seen.length = 0;
  const multilineMixed = await translator.translate({
    text: "系统设置 保存 取消\nEnable automatic updates",
    direction: "auto",
    engine: { engine: "mock-mt" },
  });
  assert.deepEqual(seen, [
    { text: "系统设置 保存 取消", direction: "zh-en" },
    { text: "Enable automatic updates", direction: "auto" },
  ]);
  assert.equal(multilineMixed.text, "[zh-en]系统设置 保存 取消\n[auto]Enable automatic updates");

  seen.length = 0;
  await translator.translate({
    text: "你好世界",
    direction: "ja-zh",
    engine: { engine: "mock-mt" },
  });
  assert.deepEqual(seen, [{ text: "你好世界", direction: "ja-zh" }]);
});

test("an engine whose key check fails is listed without a key instead of hiding every other engine", async () => {
  const dir = mkdtempSync(join(tmpdir(), "ai-services-secret-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const rpc = fakeRust({ "translator.engines": () => ({ engines: [{ engine: "deepseek", hasSecret: true }] }) });
  const host = await startHost({ dir, builtins: BUILTINS, rpc });
  cleanup.push(() => host.stop());
  await host.settle();
  let translator;
  await host.ctx.plugin({
    name: "broken-engine",
    inject: ["translator.engines"],
    apply(ctx) {
      translator = ctx.services.get(translatorV1);
      ctx.translatorEngines.register({ engine: "broken", hasSecret: async () => { throw new Error("secret store is locked"); }, translate: ({ text }) => ({ text }) });
    },
  });
  assert.deepEqual(await translator.engines(), {
    engines: [{ engine: "deepseek", hasSecret: true }, { engine: "broken", hasSecret: false }],
  });
});
