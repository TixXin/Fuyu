import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { startHost } from "@fuyu/plugin-base/host";
import { aiV1, messagesV1, selectionV1 } from "@fuyu/plugin-services";
import { build } from "../../../packages/plugin-cli/src/build.mjs";
import { registerDevEntry } from "../../../packages/plugin-cli/src/dev.mjs";

const OFFICIAL_ROOT = fileURLToPath(new URL("../../../plugins/v3/official", import.meta.url));
const MINUTE = 60_000;
const scratch = mkdtempSync(join(tmpdir(), "fuyu-stateful-hibernate-"));
const cleanup = [() => rmSync(scratch, { recursive: true, force: true })];

after(async () => {
  for (const step of [...cleanup].reverse()) await step();
});

async function buildOfficial(slug) {
  const dir = join(OFFICIAL_ROOT, slug);
  const outDir = join(scratch, "built", slug);
  await build(dir, { official: true, allowExperimental: true, outDir });
  return outDir;
}

const stateOf = (host, id) => host.status().find((entry) => entry.id === id);

test("selection-ask preserves its last Q&A state across idleUnload via ctx.lifecycle", async () => {
  const outDir = await buildOfficial("selection-ask");
  const hostDir = join(scratch, "host-selection-ask");
  mkdirSync(hostDir, { recursive: true });
  registerDevEntry(join(hostDir, "plugins.yml"), "@fuyu/selection-ask", outDir);
  const host = await startHost({ dir: hostDir, appVersion: "0.4.0", idleCheckMs: 3_600_000 });
  cleanup.push(() => host.stop());
  const providers = [
    host.ctx.services.provide(selectionV1, {
      permissions: async () => ({ read: true }),
      get: async () => ({ text: "Cordis fiber", truncated: false, app: "Notes", source: "accessibility" }),
    }),
    host.ctx.services.provide(aiV1, {
      status: async () => ({ engine: "deepseek", ready: true, local: false, images: false }),
      ask: async () => ({ text: "A Cordis fiber owns plugin effects.", engine: "deepseek", local: false }),
    }),
  ];
  cleanup.push(async () => {
    for (const provider of providers) await provider.dispose();
  });
  await host.settle();
  let now = Date.now();
  host.unloading.now = () => now;
  host.activation.now = () => now;
  host.lifecycle.now = () => now;

  assert.equal(stateOf(host, "@fuyu/selection-ask")?.state, "dormant");
  const asked = await host.commands.run({ plugin: "@fuyu/selection-ask", command: "ask" });
  assert.equal(asked.status, "done");
  assert.equal(asked.selection, "Cordis fiber");
  assert.equal(asked.answer, "A Cordis fiber owns plugin effects.");
  assert.equal(stateOf(host, "@fuyu/selection-ask")?.state, "running");

  now += 16 * MINUTE;
  assert.deepEqual(host.unloading.check(), ["@fuyu/selection-ask"]);
  await host.settle();
  assert.equal(stateOf(host, "@fuyu/selection-ask")?.state, "dormant");
  assert.ok(host.lifecycle.snapshotOf("@fuyu/selection-ask")?.bytes > 0);

  const resumed = await host.ctx.clients.call("@fuyu/selection-ask", "selection-ask.getState");
  assert.equal(stateOf(host, "@fuyu/selection-ask")?.state, "running");
  assert.equal(resumed.status, "done");
  assert.equal(resumed.selection, "Cordis fiber");
  assert.equal(resumed.answer, "A Cordis fiber owns plugin effects.");
  assert.equal(host.lifecycle.snapshotOf("@fuyu/selection-ask"), null);
});

test("file-search preserves lastQuery across idleUnload via ctx.lifecycle", async () => {
  const outDir = await buildOfficial("file-search");
  const hostDir = join(scratch, "host-file-search");
  mkdirSync(hostDir, { recursive: true });
  registerDevEntry(join(hostDir, "plugins.yml"), "@fuyu/file-search", outDir);
  const host = await startHost({ dir: hostDir, appVersion: "0.4.0", idleCheckMs: 3_600_000 });
  cleanup.push(() => host.stop());
  await host.settle();
  let now = Date.now();
  host.unloading.now = () => now;
  host.activation.now = () => now;
  host.lifecycle.now = () => now;

  assert.equal(stateOf(host, "@fuyu/file-search")?.state, "dormant");
  await host.ctx.clients.call("@fuyu/file-search", "search", { query: "invoice 2026" });
  assert.equal(await host.ctx.clients.call("@fuyu/file-search", "lastQuery"), "invoice 2026");

  now += 16 * MINUTE;
  assert.deepEqual(host.unloading.check(), ["@fuyu/file-search"]);
  await host.settle();
  assert.equal(stateOf(host, "@fuyu/file-search")?.state, "dormant");
  assert.ok(host.lifecycle.snapshotOf("@fuyu/file-search")?.bytes > 0);

  assert.equal(await host.ctx.clients.call("@fuyu/file-search", "lastQuery"), "invoice 2026");
  assert.equal(stateOf(host, "@fuyu/file-search")?.state, "running");
});

test("bookmarks stays awake while its CommandView is open and unloads 15m after close", async () => {
  const outDir = await buildOfficial("bookmarks");
  const hostDir = join(scratch, "host-bookmarks");
  mkdirSync(hostDir, { recursive: true });
  writeFileSync(join(hostDir, "plugins.yml"), "[]\n");
  registerDevEntry(join(hostDir, "plugins.yml"), "@fuyu/bookmarks", outDir);
  const host = await startHost({ dir: hostDir, appVersion: "0.4.0", idleCheckMs: 3_600_000 });
  cleanup.push(() => host.stop());
  const messages = host.ctx.services.provide(messagesV1, {
    sources: async () => ({ sources: [] }),
    notify: async () => ({ id: "m-1" }),
    clear: async () => {},
  });
  cleanup.push(() => messages.dispose());
  await host.settle();
  let now = Date.now();
  host.unloading.now = () => now;
  host.activation.now = () => now;

  assert.equal(stateOf(host, "@fuyu/bookmarks")?.state, "dormant");
  const opened = await host.commands.views.view({ plugin: "@fuyu/bookmarks", command: "search", query: "" });
  assert.equal(stateOf(host, "@fuyu/bookmarks")?.state, "running");
  now += 30 * MINUTE;
  assert.deepEqual(host.unloading.check(), []);
  assert.deepEqual(host.commands.views.closeView({ viewId: opened.viewId }), { closed: true });
  now += 16 * MINUTE;
  assert.deepEqual(host.unloading.check(), ["@fuyu/bookmarks"]);
  await host.settle();
  assert.equal(stateOf(host, "@fuyu/bookmarks")?.state, "dormant");
});
