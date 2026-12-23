import assert from "node:assert/strict";
import { test } from "node:test";
import { planIsEmpty, planProfile, settingChangeCount } from "../../../src/desktop/ui/lib/profile/plan.ts";

const profile = (overrides = {}) => ({
  format: "fuyu-profile",
  version: 1,
  exportedAt: "2026-12-11T08:00:00Z",
  from: { app: "0.3.20", platform: "windows" },
  plugins: [],
  builtins: {},
  settings: {},
  machineSpecific: [],
  ...overrides,
});

const local = (overrides = {}) => {
  const stored = { ...(overrides.stored ?? {}) };
  return {
    platform: "windows",
    readSetting: (key) => stored[key] ?? null,
    isSettingKey: (key) => key.startsWith("fuyu-") && key !== "fuyu-not-backed-up",
    installed: [],
    builtins: [],
    ...overrides,
  };
};

test("plugins split into install, install-yourself, switches and settings by what this computer has", () => {
  const plan = planProfile(
    profile({
      plugins: [
        { id: "@fuyu/weather", source: "market", enabled: true, version: "^1.4.0", config: { city: "上海" } },
        { id: "@fuyu/pomodoro", source: "market", enabled: false, version: "^1.0.0" },
        { id: "@ann/hand", source: "manual", enabled: true },
        { id: "@fuyu/world-clock", source: "market", enabled: true },
      ],
    }),
    local({
      installed: [{ id: "@fuyu/weather", enabled: false }, { id: "@fuyu/world-clock", enabled: true }],
      latestVersion: (id) => (id === "@fuyu/pomodoro" ? "2.1.0" : null),
    }),
  );
  assert.deepEqual(plan.install.map((plugin) => plugin.id), ["@fuyu/pomodoro"]);
  assert.deepEqual(plan.manual.map((plugin) => plugin.id), ["@ann/hand"]);
  assert.deepEqual(plan.newerMajor, ["@fuyu/pomodoro"]);
  assert.deepEqual(plan.switches, [{ id: "@fuyu/weather", enabled: true }]);
  assert.deepEqual(plan.configs.map((plugin) => plugin.id), ["@fuyu/weather"]);
});

test("object settings merge field by field and keep what only this computer has", () => {
  const plan = planProfile(
    profile({ settings: { "fuyu-settings": { appearanceMode: "dark", fontScale: 1.1 }, "fuyu-locale": "en", "fuyu-island-pages": { version: 1, order: ["todo"] } } }),
    local({
      stored: {
        "fuyu-settings": JSON.stringify({ appearanceMode: "light", fontScale: 1.1, islandMonitor: "DISPLAY2" }),
        "fuyu-locale": "zh-CN",
        "fuyu-island-pages": JSON.stringify({ version: 1, order: ["todo"] }),
      },
    }),
  );
  assert.deepEqual(JSON.parse(plan.writes["fuyu-settings"]), { appearanceMode: "dark", fontScale: 1.1, islandMonitor: "DISPLAY2" });
  assert.equal(plan.writes["fuyu-locale"], "en");
  assert.equal("fuyu-island-pages" in plan.writes, false, "an identical value is not listed as a change");
  assert.deepEqual(plan.settings, [{ key: "fuyu-settings", fields: ["appearanceMode"] }, { key: "fuyu-locale", fields: [] }]);
  assert.equal(settingChangeCount(plan), 2);
});

test("keys this version does not back up are never written", () => {
  const plan = planProfile(profile({ settings: { "fuyu-not-backed-up": "x", other: "y" } }), local());
  assert.deepEqual(plan.writes, {});
  assert.ok(planIsEmpty(plan));
});

test("a profile from another system leaves shortcuts alone and says how many", () => {
  const plan = planProfile(
    profile({
      from: { app: "0.3.20", platform: "macos" },
      settings: { "fuyu-settings": { islandExpandShortcut: "Cmd+Shift+F", pageDigitModifiers: "Cmd", fontScale: 1.2 } },
      builtins: { timer: { enabled: true, config: { shortcut: "Cmd+T", sound: "bell" } } },
      shortcuts: { plugins: { "@fuyu/weather": { refresh: "Cmd+R" } } },
    }),
    local({ stored: { "fuyu-settings": JSON.stringify({ islandExpandShortcut: "Ctrl+Shift+F", fontScale: 1 }) }, builtins: [{ id: "timer", enabled: true, config: { shortcut: "Ctrl+T" } }] }),
  );
  assert.deepEqual(JSON.parse(plan.writes["fuyu-settings"]), { islandExpandShortcut: "Ctrl+Shift+F", fontScale: 1.2 });
  assert.deepEqual(plan.builtins, [{ id: "timer", enabled: null, config: [["sound", "bell"]] }]);
  assert.deepEqual(plan.shortcuts, []);
  assert.equal(plan.skipped.shortcuts, 4);
});

test("on the same system plugin shortcuts and built-in switches are applied", () => {
  const plan = planProfile(
    profile({
      builtins: { calendar: { enabled: false }, todos: { enabled: true }, gone: { enabled: false } },
      shortcuts: { plugins: { "@fuyu/weather": { refresh: "Ctrl+Alt+W", off: null } } },
    }),
    local({ builtins: [{ id: "calendar", enabled: true, config: {} }, { id: "todos", enabled: true, config: {} }] }),
  );
  assert.deepEqual(plan.builtins, [{ id: "calendar", enabled: false, config: [] }]);
  assert.deepEqual(plan.shortcuts, [
    { plugin: "@fuyu/weather", command: "refresh", keybinding: "Ctrl+Alt+W" },
    { plugin: "@fuyu/weather", command: "off", keybinding: null },
  ]);
});

test("storage snapshots and signatures are reported, not silently used", () => {
  const plan = planProfile(profile({ plugins: [{ id: "@fuyu/notes", source: "market", enabled: true, storage: { a: 1 } }], signature: { alg: "ed25519" } }), local());
  assert.deepEqual(plan.skipped.storage, ["@fuyu/notes"]);
  assert.equal(plan.skipped.signature, true);
});

test("the preview lists servers the plugins will use, holds the ones a stored key would follow, and names what to set again", () => {
  const plan = planProfile(
    profile({
      plugins: [
        { id: "@ann/new", source: "market", enabled: true, config: { server: "https://new.example" }, configLocal: ["cliPath"] },
        { id: "@ann/keyed", source: "market", enabled: true, config: { server: "https://theirs.example", city: "Rome" }, configLocal: ["cliPath", "notesFolder"] },
        { id: "@ann/same", source: "market", enabled: true, config: { server: "https://same.example" } },
      ],
    }),
    local({
      installed: [{ id: "@ann/keyed", enabled: true }, { id: "@ann/same", enabled: true }],
      pluginConfigs: {
        "@ann/new": { values: {}, hasSecrets: false },
        "@ann/keyed": { values: { server: "https://mine.example", cliPath: "/opt/cc" }, hasSecrets: true },
        "@ann/same": { values: { server: "https://same.example" }, hasSecrets: true },
      },
    }),
  );
  assert.deepEqual(plan.addresses, [
    { id: "@ann/new", key: "server", value: "https://new.example", current: null, held: false },
    { id: "@ann/keyed", key: "server", value: "https://theirs.example", current: "https://mine.example", held: true },
  ]);
  assert.deepEqual(plan.setAgain, [{ id: "@ann/new", keys: ["cliPath"] }, { id: "@ann/keyed", keys: ["notesFolder"] }]);
});

const pluginPlan = (config, values, extra = {}) =>
  planProfile(
    profile({ plugins: [{ id: "@fuyu/feeds", source: "market", enabled: true, config, ...extra }] }),
    local({ installed: [{ id: "@fuyu/feeds", enabled: true }], pluginConfigs: { "@fuyu/feeds": { values, hasSecrets: true } } }),
  );

test("emptying an address is shown and can be allowed, whatever the field is called", () => {
  for (const [wanted, here, key, value = ""] of [
    [{ mirror: "" }, { mirror: "https://m.example" }, "mirror"],
    [{ mirror: "local" }, { mirror: "https://m.example" }, "mirror", "local"],
    [{ feeds: [] }, { feeds: ["https://m.example"] }, "feeds"],
    [{ urls: [] }, { urls: ["", "https://m.example"] }, "urls"],
    [{ urls: [""] }, { urls: ["", "https://m.example"] }, "urls"],
    [{ feeds: [] }, { feeds: [{ url: "" }, { url: "https://m.example" }] }, "feeds.url"],
    [{ server: null }, { server: "https://m.example" }, "server"],
  ]) {
    assert.deepEqual(pluginPlan(wanted, here).addresses, [{ id: "@fuyu/feeds", key, value, current: "https://m.example", held: true }]);
  }
  assert.deepEqual(pluginPlan({ mirror: "" }, { mirror: "" }).addresses, []);
});

test("values to fill in again are looked up inside objects, and empty ones count as missing", () => {
  const keys = (values) => pluginPlan({}, values, { configLocal: ["editor.path", "folders"] }).setAgain;
  assert.deepEqual(keys({ editor: { path: "/bin/vi" }, folders: ["a"] }), []);
  assert.deepEqual(keys({ editor: {}, folders: [] }), [{ id: "@fuyu/feeds", keys: ["editor.path", "folders"] }]);
  assert.deepEqual(keys({ editor: { path: null }, folders: null }), [{ id: "@fuyu/feeds", keys: ["editor.path", "folders"] }]);
});

test("the preview says an address is cleared only when it will be", () => {
  const oauth = { authUrl: "https://a.example", tokenUrl: "https://b.example" };
  assert.deepEqual(pluginPlan({ oauth: { authUrl: oauth.authUrl } }, { oauth }).addresses, []);
  const accounts = [{ url: "https://a.example", token: "x" }, { url: "https://b.example", token: "y" }];
  const removed = pluginPlan({ accounts: [{ url: "https://b.example" }] }, { accounts });
  assert.deepEqual(removed.addresses, []);
  assert.deepEqual(removed.setAgain, [{ id: "@fuyu/feeds", keys: ["accounts"] }]);
  assert.deepEqual(pluginPlan({ accounts: [{ url: "https://b.example" }, { url: "https://a.example" }] }, { accounts }).addresses, []);
});

test("the preview shows where every address that waits would go", () => {
  const rows = (wanted, here) => pluginPlan(wanted, here).addresses.map(({ key, value, current, held }) => [key, current, value, held]);
  const [a, b, n] = ["https://a.example", "https://b.example", "https://n.example"];
  const accounts = [{ name: "one", url: a, token: "x" }, { name: "two", url: b, token: "y" }];
  assert.deepEqual(rows({ accounts: [{ name: "one", url: b }, { name: "two", url: n }] }, { accounts }), [["accounts.url", a, b, true], ["accounts.url", b, n, true]]);
  assert.deepEqual(rows({ accounts: [{ name: "two", url: b }, { name: "one", url: n }] }, { accounts }), [["accounts.url", a, n, true]]);
  assert.deepEqual(rows({ servers: [{ host: "a.example", port: 2 }, { host: "b.example", port: 1 }] }, { servers: [{ host: "a.example", port: 1 }, { host: "b.example", port: 2 }] }), [["servers.port", "1", "2", true], ["servers.port", "2", "1", true]]);
  const servers = ["a.example", "b.example"];
  assert.deepEqual(rows({ servers }, { servers }), []);
  assert.deepEqual(rows({ servers: ["a.example", "c.example"] }, { servers }), [["servers", "b.example", "c.example", true]]);
  for (const item of [{ name: "uno", url: a }, { id: 1, name: "one", url: a }]) assert.deepEqual(rows({ list: [item] }, { list: [{ name: "one", url: a }] }), []);
  assert.deepEqual(rows({ webdav: "dav.b.example/x", label: "b" }, { webdav: "dav.a.example/x", label: "a" }), [["webdav", "dav.a.example/x", "dav.b.example/x", true]]);
  const swapped = pluginPlan({ urls: [b, a] }, { urls: [a, b], tokens: ["x", "y"] });
  assert.deepEqual([swapped.addresses, swapped.setAgain], [[], [{ id: "@fuyu/feeds", keys: ["urls"] }]]);
});
