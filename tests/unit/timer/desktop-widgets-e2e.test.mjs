import assert from "node:assert/strict";
import { mkdtempSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { connectHost, createBridge, createLoader, createServiceProxy, createSlots } from "@fuyu/plugin-base/client";
import { startHost } from "@fuyu/plugin-base/host";
import { SLOTS } from "@fuyu/plugin-base/protocol";
import { build, check } from "@fuyu/plugin-cli";
import { openWindowSocket } from "../../../packages/plugin-base/src/host/sockets.mjs";
import {
  parseDesktopWidgetsSettings,
  serializeDesktopWidgetsSettings,
  widgetIdOf,
} from "../../../src/desktop/ui/features/desktop-widgets/model.ts";
import { DESKTOP_WIDGETS_STORAGE_KEY } from "../../../src/desktop/ui/features/desktop-widgets/types.ts";

const hostRequire = createRequire(import.meta.resolve("@fuyu/plugin-base/host"));
const WebSocket = hostRequire("ws");

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const EXAMPLE_DIR = fileURLToPath(new URL("../../../packages/plugin-base/examples/desktop-widgets", import.meta.url));
const EXAMPLE_ID = "@example/desktop-widget-card";

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
async function waitFor(predicate, label, timeoutMs = 8000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const value = await predicate();
    if (value) return value;
    await sleep(20);
  }
  throw new Error(`timed out waiting for ${label}`);
}

function resolveBuiltClientFile(dataDir, builtDir, url) {
  const pathname = new URL(url).pathname.replace(/^\/+/, "");
  const prefix = `dev/${EXAMPLE_ID}/`;
  if (pathname.startsWith(prefix)) {
    return join(builtDir, pathname.slice(prefix.length));
  }
  if (pathname.startsWith("built-example/")) {
    return join(dataDir, pathname);
  }
  throw new Error(`unmapped client url: ${url}`);
}

test("packages/plugin-base/examples/desktop-widgets passes fuyu-plugin check", async () => {
  const res = await check(EXAMPLE_DIR);
  assert.equal(res.ok, true, JSON.stringify(res.errors));
  assert.deepEqual(res.errors, []);
  assert.deepEqual(res.warnings, []);
});

test("example plugin places a card on the desktop canvas via fuyu.desktop-widgets/v1 and receives instanceRemoved when the user deletes the card", async (t) => {
  const cleanup = [];
  t.after(async () => {
    for (const step of cleanup.splice(0).reverse()) {
      try {
        await step();
      } catch {}
    }
  });

  const dataDir = mkdtempSync(join(tmpdir(), "dw-e2e-"));
  cleanup.push(() => rmSync(dataDir, { recursive: true, force: true }));

  const builtDir = join(dataDir, "built-example");
  await build(EXAMPLE_DIR, { outDir: builtDir });

  writeFileSync(
    join(dataDir, "plugins.yml"),
    `- id: ${JSON.stringify(EXAMPLE_ID)}\n  source: dev\n  path: ${JSON.stringify(builtDir)}\n`,
  );

  const primaryDisplay = {
    id: "0:1920x1080@0,0",
    monitorKey: "0,0:1920x1080",
    name: "Primary",
    primary: true,
    bounds: { x: 0, y: 0, width: 1920, height: 1080 },
    workArea: { x: 0, y: 0, width: 1920, height: 1040 },
    scaleFactor: 1,
    logicalWorkWidth: 1920,
    logicalWorkHeight: 1040,
  };

  let authoritativeRaw = JSON.stringify({
    enabled: true,
    monitorKey: "0,0:1920x1080",
    locked: false,
    opacity: 84,
    widgets: [{ id: "todos", size: "m", x: 32, y: 32 }],
  });
  const grants = new Map();
  const hostHandlers = new Map();
  const canvasListeners = new Set();

  const notifyHostSettingsChanged = () => {
    const fn = hostHandlers.get("event");
    if (fn) {
      fn({ name: "settings.changed", data: { keys: [DESKTOP_WIDGETS_STORAGE_KEY] } });
    }
  };

  const notifyCanvasSettingsChanged = (nextRaw) => {
    for (const listener of canvasListeners) listener(nextRaw);
  };

  const rpc = {
    handle(method, fn) {
      hostHandlers.set(method, fn);
      return () => hostHandlers.delete(method);
    },
    async call(method, params = {}) {
      if (method === "desktopWidgets.state") {
        return {
          supported: true,
          open: true,
          visible: true,
          builtinEnabled: true,
          raw: authoritativeRaw,
          displays: [primaryDisplay],
        };
      }
      if (method === "desktopWidgets.mutate") {
        if ((params.before ?? null) !== authoritativeRaw) {
          return { conflict: true, current: authoritativeRaw };
        }
        authoritativeRaw = params.after;
        notifyCanvasSettingsChanged(authoritativeRaw);
        return { conflict: false, current: authoritativeRaw };
      }
      if (method === "desktopWidgets.grantStatus") {
        return { granted: grants.get(params.pluginId) === true };
      }
      if (method === "desktopWidgets.ensureAddGrant") {
        grants.set(params.pluginId, true);
        return { granted: true };
      }
      if (method === "pluginKernel.syncHotkeys") {
        return null;
      }
      throw Object.assign(new Error(`Rust has no method ${method}`), { code: "no-method" });
    },
  };

  const host = await startHost({
    dir: dataDir,
    builtins: BUILTINS,
    rpc,
    locale: "zh-CN",
    enableWorkerPool: false,
    memorySampling: false,
  });
  cleanup.push(() => host.stop());
  await host.settle();

  const server = await openWindowSocket({
    origins: ["tauri://localhost"],
    snapshot: () => ({ plugins: host.status(), clients: host.clients(), services: host.services() }),
    onSubscriberClose: (subscriber) => host.serviceHub.dropSubscriber(subscriber),
    onCall: (method, params, win, plugin) => {
      if (method === "plugin.call") return host.ctx.clients.call(plugin ?? params?.plugin, params?.method, params?.params, win);
      return host.serviceHub.windowCall(method, params, win, plugin);
    },
  });
  cleanup.push(() => server.close());

  host.serviceHub.attachWindows({
    connected: () => server.subscribers(),
    publish: (name, data, options) => server.publish(name, data, options),
  });

  let canvasSettings = parseDesktopWidgetsSettings(authoritativeRaw);
  canvasListeners.add((nextRaw) => {
    canvasSettings = parseDesktopWidgetsSettings(nextRaw);
  });

  const registry = createSlots({ "desktop.widget/v1": SLOTS["desktop.widget/v1"] });
  let connection = null;
  const bridge = createBridge((method, params) => connection.call(method, params));
  const proxy = createServiceProxy((method, params, options) => connection.call(method, params, options));
  const loader = createLoader({
    registry,
    bridge,
    services: proxy,
    base: "fuyu-plugin://localhost",
    checkFile: async (url) => {
      statSync(resolveBuiltClientFile(dataDir, builtDir, url));
    },
    importModule: (url) => {
      statSync(resolveBuiltClientFile(dataDir, builtDir, url));
      return import(pathToFileURL(join(EXAMPLE_DIR, "src", "desktop.mjs")).href);
    },
  });

  let latestDesktopClients = [];
  connection = connectHost({
    resolve: async () => ({ enabled: true, port: server.port, token: server.token, generation: 1 }),
    window: "desktop",
    open: (url) => new WebSocket(url, { origin: "tauri://localhost" }),
    onSnapshot: (snapshot) => {
      latestDesktopClients = snapshot.clients.filter((c) => c.window === "desktop" && c.plugin === EXAMPLE_ID);
      proxy.update(snapshot.services);
    },
    onEvent: (name, data) => {
      if (name === "clients") latestDesktopClients = data.filter((c) => c.window === "desktop" && c.plugin === EXAMPLE_ID);
      if (name === "services") proxy.update(data);
      if (name === "service") proxy.deliver(data);
      if (name === "plugin") bridge.deliver(data);
    },
  });
  cleanup.push(() => connection.close());
  cleanup.push(() => loader.stop());

  await waitFor(() => connection.state === "open" && latestDesktopClients.length === 1, "desktop client connection");
  await loader.sync(latestDesktopClients);
  assert.equal(loader.status().get(`${EXAMPLE_ID}#desktop`)?.state, "running", JSON.stringify([...loader.status()]));

  const placedCard = await waitFor(
    () => canvasSettings.widgets.find((item) => item.pluginId === EXAMPLE_ID && widgetIdOf(item) === "sample-note"),
    "example plugin card placed on desktop canvas",
  );
  assert.equal(placedCard.id, "sample-note");
  assert.equal(placedCard.pluginId, EXAMPLE_ID);
  assert.deepEqual(placedCard.config, { title: "Ship E125.6" });

  const slotItem = registry
    .items("desktop.widget/v1")
    .find((candidate) => candidate.id === widgetIdOf(placedCard) && candidate.owner === placedCard.pluginId);
  assert.ok(slotItem, "desktop.widget/v1 slot registered by example plugin");

  const renderedHtml = renderToStaticMarkup(
    createElement(slotItem.component, {
      instanceId: placedCard.id,
      width: 208,
      height: 176,
      visible: true,
      reducedMotion: false,
      chrome: "glass",
      config: placedCard.config ?? {},
    }),
  );
  assert.match(renderedHtml, /data-sample-note-instance="sample-note"/);
  assert.match(renderedHtml, /Ship E125\.6/);

  const beforeDeleteState = await host.ctx.clients.call(EXAMPLE_ID, "state", {}, "desktop");
  assert.deepEqual(beforeDeleteState.placed, ["sample-note"]);
  assert.deepEqual(beforeDeleteState.activeInstanceIds, ["sample-note"]);
  assert.deepEqual(beforeDeleteState.removed, []);

  const userRemoveCardOnCanvas = (instanceId) => {
    const nextSettings = {
      ...canvasSettings,
      widgets: canvasSettings.widgets.filter((item) => item.id !== instanceId),
    };
    const nextRaw = serializeDesktopWidgetsSettings(nextSettings);
    authoritativeRaw = nextRaw;
    canvasSettings = parseDesktopWidgetsSettings(nextRaw);
    notifyHostSettingsChanged();
  };

  userRemoveCardOnCanvas(placedCard.id);

  const afterDeleteState = await waitFor(async () => {
    const state = await host.ctx.clients.call(EXAMPLE_ID, "state", {}, "desktop");
    return state.removed.length === 1 ? state : null;
  }, "example plugin to receive instanceRemoved after canvas card removal");

  assert.deepEqual(afterDeleteState.removed, [
    {
      instanceId: "sample-note",
      widgetId: "sample-note",
      ownerPlugin: EXAMPLE_ID,
    },
  ]);
  assert.deepEqual(afterDeleteState.activeInstanceIds, []);
});
