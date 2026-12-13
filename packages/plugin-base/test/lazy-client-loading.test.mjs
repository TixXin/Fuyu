import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import WebSocket from "ws";
import { connectHost, createLoader, createSlots } from "@fuyu/plugin-base/client";
import { openWindowSocket, startHost } from "@fuyu/plugin-base/host";
import { config, until, workspace } from "./workspace.mjs";

const MAIN = fileURLToPath(new URL("../src/host/main.mjs", import.meta.url));
const ORIGIN = "tauri://localhost";
const MINUTE = 60_000;
const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

function makePlugin(name, app, host = "export function apply() {}\n") {
  return {
    [`${name}/package.json`]: JSON.stringify({
      name: `@ann/${name}`,
      version: "1.0.0",
      type: "module",
      license: "MIT",
      repository: "github:ann/plugins",
      engines: { fuyu: ">=0.5.0" },
      fuyu: {
        manifest: 1,
        displayName: { "zh-CN": `插件-${name}`, en: `Plugin ${name}` },
        description: { "zh-CN": "按需测试", en: "Lazy test" },
        icon: "icon.png",
        categories: ["utilities"],
        host: "host.mjs",
        ...app,
      },
    }),
    [`${name}/host.mjs`]: host,
    [`${name}/island.js`]: "export default () => {};\n",
    [`${name}/settings.js`]: "export default () => {};\n",
  };
}

const dev = (name) => ({ id: JSON.stringify(`@ann/${name}`), name: `./${name}/host.mjs`, extra: `  source: dev\n  path: ./${name}\n` });

function launchMain(entries, files) {
  const space = workspace({ ...files, "plugins.yml": config(entries) });
  cleanup.push(space.remove);
  const child = spawn(process.execPath, ["--disallow-code-generation-from-strings", MAIN, "--dir", space.dir], { stdio: ["pipe", "pipe", "pipe"] });
  cleanup.push(() => {
    if (child.exitCode === null && child.signalCode === null) child.kill();
  });
  const messages = [];
  const waiters = [];
  createInterface({ input: child.stdout }).on("line", (line) => {
    const message = JSON.parse(line);
    messages.push(message);
    for (const waiter of [...waiters]) {
      if (waiter.match(message)) {
        waiters.splice(waiters.indexOf(waiter), 1);
        waiter.resolve(message);
      }
    }
  });
  let stderr = "";
  child.stderr.on("data", (chunk) => (stderr += chunk));
  const next = (match, ms = 10000) =>
    new Promise((resolve, reject) => {
      const found = messages.find(match);
      if (found) return resolve(found);
      const timer = setTimeout(() => reject(new Error(`no matching message in ${ms} ms; stderr: ${stderr}`)), ms);
      waiters.push({ match, resolve: (message) => (clearTimeout(timer), resolve(message)) });
    });
  return { child, next, space };
}

test("main host excludes dormant plugins from active clients and tokens, exposes static dormantSlots, and wakes on client.wake RPC", async () => {
  const files = {
    ...makePlugin("lazy", {
      client: { island: "island.js", settings: "settings.js" },
      slots: ["island.page/v1", "desktop.widget/v1", "settings.section/v1"],
      desktopWidgets: { defaultSize: "m", resizable: true },
      commands: [{ id: "open", title: { "zh-CN": "打开", en: "Open" } }],
      activation: ["command:open"],
    }),
    ...makePlugin("eager", {
      client: { island: "island.js" },
      slots: ["island.page/v1"],
    }),
  };
  const { next } = launchMain([dev("lazy"), dev("eager")], files);
  const ready = await next((message) => message.method === "ready");
  const target = ready.params.windows;
  let latestSnapshot = null;
  let latestClients = null;
  let latestDormant = null;
  const connection = connectHost({
    resolve: async () => target,
    window: "island",
    open: (url) => new WebSocket(url, { origin: ORIGIN }),
    onSnapshot: (snapshot) => {
      latestSnapshot = snapshot;
      latestClients = snapshot.clients;
      latestDormant = snapshot.dormantSlots;
    },
    onEvent: (name, data) => {
      if (name === "clients") latestClients = data;
      if (name === "dormantSlots") latestDormant = data;
    },
  });
  cleanup.push(() => connection.close());
  assert.ok(await until(() => latestSnapshot !== null));

  assert.deepEqual(
    latestClients.map((entry) => entry.plugin),
    ["@ann/eager"],
  );
  assert.equal(typeof latestClients[0].token, "string");
  assert.deepEqual(latestDormant, [
    {
      plugin: "@ann/lazy",
      displayName: { "zh-CN": "插件-lazy", en: "Plugin lazy" },
      icon: "icon.png",
      windows: ["island", "settings"],
      slots: ["island.page/v1", "desktop.widget/v1", "settings.section/v1"],
      desktopWidgets: { defaultSize: "m", resizable: true },
    },
  ]);

  const wakeResult = await connection.call("client.wake", { plugin: "@ann/lazy", window: "island" });
  assert.deepEqual(wakeResult, { plugin: "@ann/lazy", window: "island", active: true });
  assert.ok(await until(() => latestClients.some((entry) => entry.plugin === "@ann/lazy" && entry.window === "island")));
  assert.ok(await until(() => Array.isArray(latestDormant) && latestDormant.length === 0));
  const lazyClient = latestClients.find((entry) => entry.plugin === "@ann/lazy" && entry.window === "island");
  assert.equal(typeof lazyClient.token, "string");
  assert.ok(lazyClient.token.length > 0);
});

test("IdleUnload removes plugin from active clients, restores dormantSlots, and tears down client fiber and plugin WebSocket", async () => {
  const files = makePlugin("nap", {
    client: { island: "island.js" },
    slots: ["island.page/v1"],
    commands: [{ id: "open", title: { "zh-CN": "打开", en: "Open" } }],
    activation: ["command:open"],
    idleUnload: "5m",
  });
  const space = workspace({ ...files, "plugins.yml": config([dev("nap")]) });
  const started = await startHost({ dir: space.dir, idleCheckMs: 3_600_000 });
  cleanup.push(space.remove, () => started.stop());
  await started.settle();
  let now = Date.now();
  started.unloading.now = () => now;
  started.activation.now = () => now;

  const socketServer = await openWindowSocket({
    origins: [ORIGIN],
    snapshot: () => ({}),
    onCall: () => null,
  });
  cleanup.push(() => socketServer.close());

  const registry = createSlots({ "island.page/v1": {} });
  const openedWs = new Map();
  let closedWsCount = 0;
  const loader = createLoader({
    registry,
    base: "fuyu-plugin://localhost",
    checkFile: async () => {},
    importModule: async () => ({
      default: (ctx) => ctx.slots.add("island.page/v1", { id: "nap-page", component: () => null }),
    }),
    connectPlugin: (entry) => {
      const ws = connectHost({
        resolve: async () => ({ port: socketServer.port, token: entry.token }),
        window: "island",
        open: (url) => new WebSocket(url, { origin: ORIGIN }),
      });
      openedWs.set(entry.plugin, ws);
      return {
        ready: ws.ready(),
        close: () => {
          ws.close();
          openedWs.delete(entry.plugin);
          closedWsCount += 1;
        },
      };
    },
  });
  cleanup.push(() => loader.stop());

  assert.deepEqual(started.clients("island"), []);
  assert.deepEqual(
    started.dormantSlots("island").map((entry) => entry.plugin),
    ["@ann/nap"],
  );
  await loader.sync([]);
  assert.equal(openedWs.size, 0);

  const woken = await started.wakeClient("@ann/nap", "island");
  assert.equal(woken.active, true);
  const activeClients = started.clients("island").map((entry) => ({ ...entry, token: socketServer.issuePluginToken(entry.plugin) }));
  assert.deepEqual(
    activeClients.map((entry) => entry.plugin),
    ["@ann/nap"],
  );
  assert.deepEqual(started.dormantSlots("island"), []);

  await loader.sync(activeClients);
  assert.equal(registry.items("island.page/v1").length, 1);
  assert.equal(openedWs.size, 1);

  now += 6 * MINUTE;
  assert.deepEqual(started.unloading.check(), ["@ann/nap"]);
  await started.settle();

  assert.deepEqual(started.clients("island"), []);
  assert.deepEqual(
    started.dormantSlots("island").map((entry) => entry.plugin),
    ["@ann/nap"],
  );
  socketServer.revokePluginToken("@ann/nap");
  await loader.sync(started.clients("island"));
  assert.equal(registry.items("island.page/v1").length, 0);
  assert.equal(openedWs.size, 0);
  assert.equal(closedWsCount, 1);
});

for (const count of [50, 100]) {
  test(`benchmark: ${count} dormant plugins drop active clients, bundle imports, and plugin WebSockets from ${count} to 0`, async () => {
    const files = {};
    const entries = [];
    for (let index = 0; index < count; index += 1) {
      const name = `lazy-${index}`;
      Object.assign(
        files,
        makePlugin(name, {
          client: { island: "island.js" },
          slots: ["island.page/v1", "desktop.widget/v1"],
          desktopWidgets: { defaultSize: "m" },
          commands: [{ id: "open", title: { "zh-CN": "打开", en: "Open" } }],
          activation: ["command:open"],
        }),
      );
      entries.push(dev(name));
    }
    const space = workspace({ ...files, "plugins.yml": config(entries) });
    const started = await startHost({ dir: space.dir });
    cleanup.push(space.remove, () => started.stop());
    await started.settle();

    const activeBeforeWake = started.clients("island");
    const dormantBeforeWake = started.dormantSlots("island");

    const registry = createSlots({ "island.page/v1": {}, "desktop.widget/v1": {} });
    let importCount = 0;
    let wsCount = 0;
    const loader = createLoader({
      registry,
      base: "fuyu-plugin://localhost",
      checkFile: async () => {},
      importModule: async () => {
        importCount += 1;
        return { default: (ctx) => ctx.slots.add("island.page/v1", { id: `p-${importCount}`, component: () => null }) };
      },
      connectPlugin: () => {
        wsCount += 1;
        return { ready: Promise.resolve(true), close: () => {} };
      },
    });
    cleanup.push(() => loader.stop());

    await loader.sync(activeBeforeWake);
    const legacyActiveCount = dormantBeforeWake.length;
    assert.equal(legacyActiveCount, count);
    assert.equal(activeBeforeWake.length, 0);
    assert.equal(importCount, 0);
    assert.equal(wsCount, 0);

    const woken = await started.wakeClient("@ann/lazy-0", "island");
    assert.equal(woken.active, true);
    const activeAfterWake = started.clients("island");
    assert.equal(activeAfterWake.length, 1);
    assert.equal(started.dormantSlots("island").length, count - 1);
    await loader.sync(activeAfterWake);
    assert.equal(importCount, 1);
    assert.equal(wsCount, 1);
  });
}
