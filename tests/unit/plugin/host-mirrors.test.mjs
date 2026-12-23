import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { reconcileMirror as tsReconcileActions } from "../../../src/desktop/ui/features/actions/mirror.ts";
import {
  ACTIONS_KEY,
  createHostActionsMirror,
  fingerprint as actionPrint,
  reconcileMirror as hostReconcileActions,
  startActionsMirror,
} from "../../../src/desktop/ui/features/actions/host/mirror.mjs";
import { apply as applyThemeMarket } from "../../../src/desktop/ui/features/theme-market/host/index.mjs";
import {
  ROSTER_KEY,
  createHostRosterMirror,
  reconcileRoster as hostReconcileRoster,
  startRosterMirror,
} from "../../../src/desktop/ui/features/updater/host/rosterMirror.mjs";
import {
  registeredExtensionsOf,
  startShellIntegrationSync,
} from "../../../src/desktop/ui/features/updater/host/shellSync.mjs";
import {
  STORAGE_MIRROR_KEY,
  createHostStorageMirror,
  reconcileStorage as hostReconcileStorage,
  startStorageMirror,
  storagePrint,
} from "../../../src/desktop/ui/features/updater/host/storageMirror.mjs";
import { reconcileRoster as tsReconcileRoster } from "../../../src/desktop/ui/lib/plugin-roster/roster.ts";
import { reconcileStorage as tsReconcileStorage } from "../../../src/desktop/ui/lib/plugin-storage/mirror.ts";

test("host roster mirror updates backup key on install, config edit, and uninstall without the island", async () => {
  let stored = null;
  let local = { seen: {}, dismissed: [] };
  let installed = [{ id: "@fuyu/weather", source: "market", enabled: true }];
  let configs = { "@fuyu/weather": { city: "Hangzhou", apiKey: "secret" } };

  const sync = createHostRosterMirror({
    readKey: async () => stored,
    writeKey: async (_before, after) => {
      stored = after;
    },
    installed: async () => installed,
    config: async (id) => ({ values: configs[id] ?? {} }),
    loadLocal: () => local,
    saveLocal: (next) => {
      local = next;
    },
  });

  assert.equal(ROSTER_KEY, "fuyu-market-plugins");
  await sync.run();
  const afterInstall = JSON.parse(stored);
  assert.deepEqual(afterInstall, [{ id: "@fuyu/weather", source: "market", enabled: true, config: { city: "Hangzhou" } }]);

  const crossCheck = tsReconcileRoster([], { seen: {}, dismissed: [] }, [{ id: "@fuyu/weather", source: "market", enabled: true, config: { city: "Hangzhou", apiKey: "secret" } }]);
  const hostCheck = hostReconcileRoster([], { seen: {}, dismissed: [] }, [{ id: "@fuyu/weather", source: "market", enabled: true, config: { city: "Hangzhou", apiKey: "secret" } }]);
  assert.deepEqual(hostCheck, crossCheck);

  configs["@fuyu/weather"] = { city: "Suzhou" };
  await sync.run();
  assert.deepEqual(JSON.parse(stored), [{ id: "@fuyu/weather", source: "market", enabled: true, config: { city: "Suzhou" } }]);

  installed = [];
  await sync.run();
  assert.deepEqual(JSON.parse(stored), []);
  assert.deepEqual(local.dismissed, ["@fuyu/weather"]);
});

test("host storage mirror pushes local plugin data and applies synced data without the island", async () => {
  let stored = null;
  let local = { seen: {} };
  let hostItems = [{ id: "@ann/notes", values: { theme: "dark" } }];
  const replaced = [];

  const sync = createHostStorageMirror({
    readKey: async () => stored,
    writeKey: async (_before, after) => {
      stored = after;
    },
    list: async () => ({ items: hostItems }),
    replace: async (item) => {
      replaced.push(item);
      hostItems = [item];
    },
    loadLocal: () => local,
    saveLocal: (next) => {
      local = next;
    },
  });

  assert.equal(STORAGE_MIRROR_KEY, "fuyu-plugin-storage");
  await sync.run();
  assert.deepEqual(JSON.parse(stored), [{ id: "@ann/notes", values: { theme: "dark" } }]);

  stored = JSON.stringify([{ id: "@ann/notes", values: { theme: "light" } }]);
  await sync.run();
  assert.deepEqual(replaced, [{ id: "@ann/notes", values: { theme: "light" } }]);

  const tsPlan = tsReconcileStorage(hostItems, [], { seen: {} });
  const hostPlan = hostReconcileStorage(hostItems, [], { seen: {} });
  assert.deepEqual(hostPlan, tsPlan);
});

test("host actions mirror syncs additions, remote updates, and deletions without the island", async () => {
  const doc = (id, title) => ({ format: 1, id, title, steps: [{ type: "copy", text: title }] });
  let stored = null;
  let local = { seen: {} };
  const files = new Map([["local/a", doc("local/a", "First")]]);
  const saved = [];
  const removed = [];

  const sync = createHostActionsMirror({
    readKey: async () => stored,
    writeKey: async (_before, after) => {
      stored = after;
    },
    list: async () => ({ docs: [...files.values()], unknown: new Set() }),
    save: async (item) => {
      saved.push(item.id);
      files.set(item.id, item);
    },
    remove: async (id) => {
      removed.push(id);
      files.delete(id);
    },
    loadLocal: () => local,
    saveLocal: (next) => {
      local = next;
    },
  });

  assert.equal(ACTIONS_KEY, "fuyu-actions");
  await sync.run();
  assert.deepEqual(JSON.parse(stored), [{ id: "local/a", doc: doc("local/a", "First") }]);

  stored = JSON.stringify([{ id: "local/a", doc: doc("local/a", "Updated") }, { id: "local/b", doc: doc("local/b", "Second") }]);
  await sync.run();
  assert.deepEqual(saved.sort(), ["local/a", "local/b"]);
  assert.equal(files.get("local/a").title, "Updated");

  const tsPlan = tsReconcileActions([...files.values()], [], { seen: {} });
  const hostPlan = hostReconcileActions([...files.values()], [], { seen: {} });
  assert.deepEqual(hostPlan, tsPlan);
});

test("shell integration host sync extracts sorted extensions and calls shellIntegration.sync", async () => {
  assert.deepEqual(
    registeredExtensionsOf([
      {
        active: true,
        fileHandlers: [
          { extensions: ["PDF", "png", "*", "directory", "folder", "pdf"] },
        ],
      },
      {
        active: false,
        fileHandlers: [{ extensions: ["doc"] }],
      },
    ]),
    ["pdf", "png"],
  );

  const calls = [];
  let onChange = null;
  const stop = startShellIntegrationSync(
    {
      rust: {
        call: async (method, params) => {
          calls.push({ method, params });
        },
      },
    },
    {
      list: async () => ({
        items: [{ active: true, fileHandlers: [{ extensions: ["png", "jpg"] }] }],
      }),
      on: (_event, listener) => {
        onChange = listener;
        return () => undefined;
      },
    },
  );
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.deepEqual(calls, [{ method: "shellIntegration.sync", params: { extensions: ["jpg", "png"] } }]);
  assert.equal(typeof onChange, "function");
  stop();
});

test("theme-market host pulls appearance from kernel settings without the island runner", async () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-theme-host-"));
  try {
    let current = {
      jellyfishStyle: "neon",
      themeMode: "light",
      resolvedTheme: "light",
      accentColor: "#1188ff",
      appearanceMode: "liquidGlass",
      islandForm: "top",
    };
    const emitted = [];
    let settingsListener = null;
    let provided = null;
    const ctx = {
      dataDir: dir,
      logger: () => ({ warn: () => undefined }),
      on: () => () => undefined,
      effect: () => undefined,
      rust: {
        call: async (method) => {
          if (method === "appearance.current") return current;
          throw new Error(`unexpected ${method}`);
        },
        on: (event, fn) => {
          if (event === "settings.changed") settingsListener = fn;
          return () => undefined;
        },
      },
      services: {
        provide: (_def, impl) => {
          provided = impl;
          return { emit: (name, payload) => emitted.push({ name, payload }) };
        },
      },
    };
    applyThemeMarket(ctx);
    await new Promise((resolve) => setTimeout(resolve, 10));
    assert.equal(provided.current().jellyfishStyle, "neon");
    assert.equal(provided.current().appearanceMode, "liquidGlass");
    assert.equal(provided.current().resolvedTheme, "light");
    assert.equal(emitted.length, 1);

    current = { ...current, themeMode: "dark", resolvedTheme: "dark" };
    settingsListener?.({ keys: ["fuyu-settings"] });
    await new Promise((resolve) => setTimeout(resolve, 10));
    assert.equal(provided.current().resolvedTheme, "dark");
    assert.equal(emitted.length, 2);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("host mirrors keep local actions and newer plugin data when settings.json is unreadable or a write does not commit", async () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-mirror-guard-"));
  try {
    const doc = { format: 1, id: "local/a", title: "Keep", steps: [{ type: "copy", text: "Keep" }] };
    const { writeFileSync } = await import("node:fs");
    writeFileSync(join(dir, "mirror-local.json"), JSON.stringify({ seen: { [doc.id]: actionPrint(doc) } }));
    writeFileSync(join(dir, "storage-local.json"), JSON.stringify({ seen: { "@ann/notes": storagePrint({ theme: "old" }) } }));

    const removed = [];
    const actionsMirror = startActionsMirror(
      {
        dataDir: dir,
        effect: () => undefined,
        rust: {
          call: async () => {
            throw new Error("settings.json is missing or damaged");
          },
          on: () => () => undefined,
        },
      },
      {
        list: async () => ({ docs: [doc], unknown: new Set() }),
        save: async () => undefined,
        remove: async (id) => {
          removed.push(id);
        },
      },
    );
    actionsMirror.trigger();
    await new Promise((resolve) => setTimeout(resolve, 20));
    assert.deepEqual(removed, [], "an unreadable settings.json must not look like an empty synced action list");
    actionsMirror.stop();

    let stored = null;
    let writeCommitted = null;
    let hostItems = [{ id: "@ann/notes", values: { theme: "new" } }];
    const replaced = [];
    let onSettings = null;
    const stopStorage = startStorageMirror(
      {
        dataDir: dir,
        effect: () => undefined,
        rust: {
          call: async (method) => {
            if (method === "settings.readKey") return { value: stored };
            if (method === "settings.writeKey") return { value: writeCommitted };
            throw new Error(`unexpected ${method}`);
          },
          on: (event, fn) => {
            if (event === "settings.changed") onSettings = fn;
            return () => undefined;
          },
        },
      },
      {
        list: async () => ({ items: hostItems }),
        replace: async (item) => {
          replaced.push(item);
          hostItems = [item];
        },
        on: () => () => undefined,
      },
    );
    await new Promise((resolve) => setTimeout(resolve, 20));
    stored = JSON.stringify([{ id: "@ann/notes", values: { theme: "old" } }]);
    writeCommitted = stored;
    onSettings?.({ keys: [STORAGE_MIRROR_KEY] });
    await new Promise((resolve) => setTimeout(resolve, 20));
    assert.deepEqual(replaced, [], "a write that did not commit must not advance seen and let stale mirror data overwrite newer local storage");
    stopStorage();
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("startRosterMirror is event-driven without polling intervals or full market catalog rebuilds", async () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-roster-events-"));
  try {
    let intervals = 0, catalogCalls = 0, installedCalls = 0, stored = null, installed = [];
    const loaderListeners = new Map();
    let marketListener = null, configListener = null, settingsListener = null;
    const tick = () => new Promise((resolve) => setTimeout(resolve, 20));
    const ctx = {
      dataDir: dir,
      effect: () => undefined,
      setInterval: () => ((intervals += 1), () => undefined),
      on: (event, fn) => (loaderListeners.set(event, fn), () => loaderListeners.delete(event)),
      rust: {
        call: async (method, params) => {
          if (method === "settings.readKey") return { value: stored };
          if (method === "settings.writeKey") return { value: (stored = params.after) };
          throw new Error(`unexpected ${method}`);
        },
        on: (event, fn) => ((event === "settings.changed" && (settingsListener = fn)), () => undefined),
      },
    };
    const market = {
      catalog: async () => ((catalogCalls += 1), { installed }),
      subscribe: (fn) => ((marketListener = fn), () => { marketListener = null; }),
    };
    const pluginConfig = {
      get: async () => ({ values: { city: "Hangzhou" } }),
      on: (_event, fn) => ((configListener = fn), () => { configListener = null; }),
    };
    const stop = startRosterMirror(ctx, market, pluginConfig, { installed: () => ((installedCalls += 1), installed) });
    await tick();
    assert.equal(intervals, 0, "roster mirror must not register a background polling interval");
    assert.equal(catalogCalls, 0, "roster mirror must read installed packages directly instead of rebuilding the full market catalog");
    assert.equal(installedCalls, 1);

    loaderListeners.get("loader/entry-init")?.({ options: { id: "todos" } });
    await tick();
    assert.equal(installedCalls, 1, "builtin loader events must not trigger roster sync");

    installed = [{ id: "@fuyu/weather", source: "market", enabled: true }];
    loaderListeners.get("loader/entry-init")?.({ options: { id: "@fuyu/weather" } });
    await tick();
    assert.equal(installedCalls, 2);
    assert.deepEqual(JSON.parse(stored), [{ id: "@fuyu/weather", source: "market", enabled: true, config: { city: "Hangzhou" } }]);

    marketListener?.();
    await tick();
    assert.equal(installedCalls, 3);
    configListener?.();
    await tick();
    assert.equal(installedCalls, 4);
    settingsListener?.({ keys: ["fuyu-settings"] });
    await tick();
    assert.equal(installedCalls, 4);
    settingsListener?.({ keys: [ROSTER_KEY] });
    await tick();
    assert.equal(installedCalls, 5);
    stop();
    assert.equal(loaderListeners.size, 0);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
