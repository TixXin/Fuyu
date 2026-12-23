import assert from "node:assert/strict";
import { test } from "node:test";
import { connectHost } from "@fuyu/plugin-base/client";
import { openWindowSocket } from "@fuyu/plugin-base/host";
import { CLOSE } from "@fuyu/plugin-base/protocol";
import { assertCaller } from "../../../src/desktop/ui/features/actions/host/callers.mjs";
import { pluginWindowView } from "../src/host/plugin-window-calls.mjs";
import { cleanup, closeCodeFor, connect, open, ORIGIN, refused, startMain } from "./window-identity-harness.mjs";
import { sleep, until } from "./workspace.mjs";

test("a plugin window is known to the host as its plugin and cannot pass for one of Fuyu's own windows", async () => {
  const { info, call } = await startMain();
  assert.deepEqual(info.plugins.map(({ id, state, error }) => [id, state, error]), [["painter", "running", undefined], ["other", "running", undefined]]);
  const issued = (await call("window.issue", { plugin: "painter", windowId: "main" })).result;
  assert.match(issued?.token ?? "", /^[0-9a-f]{64}$/);
  assert.equal(issued.port, info.windows.port);
  assert.notEqual(issued.token, info.windows.token);
  assert.equal((await call("window.issue", { plugin: "painter", windowId: "main" })).result.token, issued.token, "a reconnecting window keeps its token");
  assert.notEqual((await call("window.issue", { plugin: "painter", windowId: "second" })).result.token, issued.token);
  assert.ok((await call("window.issue", { plugin: "painter" })).error);

  assert.equal(await closeCodeFor(issued.port, { token: issued.token, window: "settings" }), CLOSE.badToken);
  assert.equal(await closeCodeFor(issued.port, { token: issued.token, window: "island" }), CLOSE.badToken);

  const { connection, snapshot } = await connect(issued, "plugin-window");
  assert.deepEqual(snapshot.clients.map(({ plugin, window }) => [plugin, window]), [["painter", "plugin-window"]]);
  assert.deepEqual(snapshot.plugins.map(({ id }) => id), ["painter"]);
  assert.equal(snapshot.host, null);
  assert.ok(!JSON.stringify(snapshot).includes(info.windows.token));

  const caller = await connection.call("service.call", { service: "painter-whoami/v1", method: "ask" });
  assert.deepEqual(caller, { window: "plugin-window", plugin: "painter" });
  assert.throws(() => assertCaller("setEnabled", caller), refused("forbidden"));
  await assert.rejects(connection.call("service.call", { service: "commands/v1", method: "setKeybinding", params: { plugin: "painter", command: "go", keybinding: null } }), refused("forbidden"));
  for (const method of ["status", "host", "access", "bisect", "devlog.read"]) await assert.rejects(connection.call(method, { plugin: "painter" }), refused("forbidden"), method);

  assert.deepEqual(await connection.call("plugin.call", { plugin: "painter", method: "hello" }), { from: "painter", window: "plugin-window" });
  await assert.rejects(connection.call("plugin.call", { plugin: "other", method: "hello" }), refused("forbidden"));
  assert.equal((await connection.call("client.wake", { plugin: "painter", window: "settings" })).window, "plugin-window");
  await assert.rejects(connection.call("client.wake", { plugin: "other" }), refused("forbidden"));
  await assert.rejects(connection.call("settings.setup", { plugin: "other", needed: true }), refused("forbidden"));

  const [entry] = snapshot.clients;
  assert.equal(await closeCodeFor(issued.port, { token: entry.token, window: "settings" }), CLOSE.badToken);
  const inner = await connect({ port: issued.port, token: entry.token }, "plugin-window");
  assert.deepEqual(inner.snapshot.clients, []);
  assert.deepEqual(await inner.connection.call("service.call", { service: "painter-whoami/v1", method: "ask" }), { window: "plugin-window", plugin: "painter" });

  const settings = await connect(info.windows, "settings");
  assert.deepEqual(await settings.connection.call("service.call", { service: "painter-whoami/v1", method: "ask" }), { window: "settings", plugin: null });
  assert.equal(settings.snapshot.clients.length, 6, "Fuyu's own windows still see every plugin");
});

test("a plugin window hears that its plugin changed state even when no window code comes or goes", async () => {
  const quiet = 'export const name = "quiet";\nexport function apply() {}\n';
  const { call } = await startMain(["painter"], { plugins: { quiet } });
  const issued = (await call("window.issue", { plugin: "quiet", windowId: "main" })).result;
  const states = [];
  const connection = connectHost({ resolve: async () => issued, window: "plugin-window", open, onSnapshot: ({ plugins }) => states.push(plugins.find(({ id }) => id === "quiet")?.state) });
  cleanup.push(() => connection.close());
  assert.ok(await until(() => states.at(-1) === "running"));
  await call("bisect", { off: ["quiet"] });
  assert.ok(await until(() => states.at(-1) === "bisect"), JSON.stringify(states));
});

test("a plugin window follows changes to its own plugin, and its token stops working once the window is gone", async () => {
  let version = "1";
  const server = await openWindowSocket({
    origins: [ORIGIN],
    windowTokenIdleMs: 40,
    snapshot: ({ shell, windowId, pushed }) => ({ version, shell, windowId, pushed }),
    onCall: () => null,
  });
  cleanup.push(() => server.close());
  const binding = { window: "plugin-window", windowId: "main", owner: "@ann/demo", shell: true };
  const token = server.issueWindowToken(binding);
  const entryToken = server.issueWindowToken({ ...binding, shell: false });
  assert.notEqual(entryToken, token);
  const seen = [];
  const connection = connectHost({ resolve: async () => ({ port: server.port, token }), window: "plugin-window", open, onSnapshot: (value) => seen.push(value) });
  assert.ok(await until(() => seen.length === 1));
  assert.deepEqual(seen[0], { version: "1", shell: true, windowId: "main", pushed: false });
  assert.deepEqual(server.windows(), [], "a plugin window does not count as one of Fuyu's own windows");
  version = "2";
  server.refreshShells();
  assert.ok(await until(() => seen.length === 2));
  assert.deepEqual(seen[1], { version: "2", shell: true, windowId: "main", pushed: true });

  assert.equal(server.revokePluginToken("@ann/demo"), true);
  assert.equal(await closeCodeFor(server.port, { token: entryToken, window: "plugin-window" }), CLOSE.badToken);
  await sleep(80);
  assert.equal(connection.state, "open", "stopping the plugin's interface leaves the window frame connected");

  connection.close();
  await sleep(120);
  assert.equal(await closeCodeFor(server.port, { token, window: "plugin-window" }), CLOSE.badToken);
});

test("a plugin window also gets the plugins that fill the slots its own plugin opened, and no others", () => {
  const point = (owner, surface) => ({ owner, surface });
  const entries = [
    { plugin: "@ann/board", window: "plugin-window" },
    { plugin: "@ben/card", window: "plugin-window", slots: ["ann.board/v1", "cat.shelf/v1"] },
    { plugin: "@cat/other", window: "plugin-window", slots: ["plugin-window.view/v1"] },
  ];
  const host = {
    slotPoints: () => ({ "ann.board/v1": point("@ann/board", "plugin-window"), "ann.strip/v1": point("@ann/board", "island"), "cat.shelf/v1": point("@cat/other", "plugin-window"), "cat.more/v1": point("@cat/other", "plugin-window") }),
    clients: () => entries,
    dormantSlots: () => [{ plugin: "@dan/asleep", slots: ["ann.board/v1"] }, { plugin: "@eve/asleep", slots: ["ann.strip/v1"] }],
  };
  const view = pluginWindowView(host, "@ann/board");
  assert.deepEqual(view.clients.map(({ plugin }) => plugin), ["@ann/board", "@ben/card"]);
  assert.deepEqual(view.dormantSlots.map(({ plugin }) => plugin), ["@dan/asleep"]);
  assert.deepEqual(Object.keys(view.slotPoints), ["ann.board/v1", "ann.strip/v1", "cat.shelf/v1"]);
  assert.deepEqual([...view.plugins], ["@ann/board", "@ben/card", "@dan/asleep"]);
});
