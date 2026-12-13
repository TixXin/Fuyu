import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, test } from "node:test";
import { createLoader, createSlots } from "@fuyu/plugin-base/client";
import { startHost } from "@fuyu/plugin-base/host";
import { SLOTS } from "@fuyu/plugin-base/protocol";
import { clientsSettled } from "../../../src/desktop/ui/features/plugin-kernel/islandClients.ts";
import { answerIslandRequest, islandRefusal, setLocalIslandControl } from "../../../src/desktop/ui/features/plugin-kernel/islandControl.ts";
import { whenOwnIslandPage } from "../../../src/desktop/ui/features/plugin-kernel/ownPageWait.ts";

const PAGE_SLOT = "island.page/v1";
const MINUTE = 60_000;
const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function until(check, label, ms = 10_000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (check()) return;
    await sleep(10);
  }
  assert.fail(`timed out waiting for ${label}`);
}

function fakePages(initial = []) {
  let pages = initial;
  let settled = false;
  const listeners = new Set();
  const tell = () => listeners.forEach((listener) => listener());
  return {
    listeners,
    source: { pages: () => pages, settled: () => settled, subscribe: (listener) => (listeners.add(listener), () => listeners.delete(listener)) },
    add: (page) => ((pages = [...pages, page]), tell()),
    settle: () => ((settled = true), tell()),
  };
}

const own = (id) => ({ id, owner: "@ann/calc", external: true });

test("a page that registers while its plugin is still loading is found, and the stand-in page of a sleeping plugin is not taken for it", async () => {
  const pages = fakePages([own("@ann/calc")]);
  const named = whenOwnIslandPage("@ann/calc", "calc-page", pages.source);
  const first = whenOwnIslandPage("@ann/calc", undefined, pages.source);
  pages.add({ id: "weather", owner: "@ann/weather", external: true });
  assert.equal(pages.listeners.size, 2);
  const other = fakePages([own("calc-page")]);
  assert.deepEqual(await whenOwnIslandPage("@ann/calc", undefined, other.source), { page: "calc-page" });
  pages.add(own("calc-page"));
  assert.deepEqual(await named, { page: "calc-page" });
  pages.settle();
  assert.ok("page" in (await first));
  assert.equal(pages.listeners.size, 0);
});

test("a missing page is refused as soon as the plugin has loaded, another owner's page at once, and a plugin that never loads in time", async () => {
  const pages = fakePages([{ id: "weather", owner: "@ann/weather", external: true }]);
  assert.deepEqual(await whenOwnIslandPage("@ann/calc", "weather", pages.source), { refusal: "not-owner" });
  const missing = whenOwnIslandPage("@ann/calc", "calc-page", pages.source);
  pages.settle();
  assert.deepEqual(await missing, { refusal: "no-page" });
  assert.deepEqual(await whenOwnIslandPage("@ann/calc", "calc-page", fakePages().source, 20), { refusal: "timeout" });
});

function write(dir, files) {
  for (const [name, text] of Object.entries(files)) {
    mkdirSync(dirname(join(dir, name)), { recursive: true });
    writeFileSync(join(dir, name), text);
  }
}

async function startWorkerHost() {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-island-open-"));
  write(dir, {
    "plugins.yml": '- id: "@ann/calc"\n  source: market\n',
    "packages/@ann/calc/icon.svg": "<svg/>",
    "packages/@ann/calc/island.mjs": "export default () => {};\n",
    "packages/@ann/calc/host.mjs": [
      'export const inject = ["commands", "island"];',
      "export function apply(ctx) {",
      '  ctx.commands.register("open", async (args) => { await ctx.island.open(args?.page ?? "calc-page"); return "opened"; });',
      "}",
    ].join("\n"),
    "packages/@ann/calc/package.json": JSON.stringify({
      name: "@ann/calc", version: "1.0.0", type: "module", license: "MIT", repository: "github:ann/plugins", engines: { fuyu: ">=0.5.0" },
      fuyu: {
        manifest: 1, displayName: { "zh-CN": "计算器", en: "Calculator" }, description: { "zh-CN": "测试", en: "Test" }, icon: "icon.svg", categories: ["utilities"],
        host: "host.mjs", client: { island: "island.mjs" }, slots: [PAGE_SLOT], commands: [{ id: "open", title: { "zh-CN": "打开", en: "Open" } }],
        activation: ["command:open"], idleUnload: "15m",
      },
    }),
  });
  const host = await startHost({ dir, tier: "main", memorySampling: false, idleCheckMs: 3_600_000 });
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }), () => host.stop());
  await host.settle();
  return host;
}

function attachIsland(host) {
  const registry = createSlots(SLOTS);
  const opened = [];
  const listeners = new Set();
  const changed = () => listeners.forEach((listener) => listener());
  let clients = [];
  const loader = createLoader({
    registry,
    base: "fuyu-plugin://localhost",
    checkFile: async () => undefined,
    importModule: async () => {
      await sleep(60);
      return { default: (ctx) => void ctx.slots.add(PAGE_SLOT, { id: "calc-page", component: () => null }) };
    },
    onStatus: changed,
  });
  registry.subscribe(changed);
  const pages = { pages: () => registry.items(PAGE_SLOT), settled: (plugin) => clientsSettled(plugin, clients, loader.status()), subscribe: (listener) => (listeners.add(listener), () => listeners.delete(listener)) };
  cleanup.push(
    setLocalIslandControl({
      open: async (plugin, page) => {
        const found = await whenOwnIslandPage(plugin, page, pages);
        if ("refusal" in found) throw islandRefusal(found.refusal, plugin, page);
        opened.push(found.page);
      },
      collapse: async () => false,
    }),
  );
  const answer = async (method, params) => host.extensions.map((extension) => extension.windowCall?.(method, params, "island", null)).find(Boolean)?.value;
  const windows = {
    windows: () => ["island"],
    connected: () => ["island"],
    publish: (name, data) => {
      if (name === "clients") {
        clients = data;
        void loader.sync(clients);
      }
      if (name === "island.request") void answerIslandRequest(data, answer);
    },
  };
  host.watchClients((list) => windows.publish("clients", list));
  for (const extension of host.extensions) extension.attachWindows?.(windows);
  host.workerPool.attachWindows(windows);
  return { opened, registry };
}

test("the open command of a hibernating worker plugin shows its page on the first try, every time it has gone to sleep", async () => {
  const host = await startWorkerHost();
  const island = attachIsland(host);
  let now = Date.now();
  host.unloading.now = () => now;
  host.activation.now = () => now;
  const stateOf = () => host.status().find((entry) => entry.id === "@ann/calc")?.state;

  for (let round = 1; round <= 2; round += 1) {
    assert.equal(stateOf(), "dormant");
    assert.equal(island.registry.items(PAGE_SLOT).length, 0);
    assert.equal(await host.commands.run({ plugin: "@ann/calc", command: "open" }), "opened");
    assert.deepEqual(island.opened, Array(round).fill("calc-page"));
    now += 16 * MINUTE;
    host.unloading.check();
    await host.unloading.settle();
    await until(() => stateOf() === "dormant" && host.workerPool.workerCount() === 0 && island.registry.items(PAGE_SLOT).length === 0, "the plugin to hibernate");
  }
  await assert.rejects(host.commands.run({ plugin: "@ann/calc", command: "open", args: { page: "old-page" } }), { code: "not-found" });
});
