import assert from "node:assert/strict";
import { test } from "node:test";
import { connectHost } from "@fuyu/plugin-base/client";
import { openWindowSocket } from "@fuyu/plugin-base/host";
import { CLOSE } from "@fuyu/plugin-base/protocol";
import { runOptionsFor } from "../../../src/desktop/ui/features/actions/host/callers.mjs";
import { desktopAllows, desktopView } from "../src/app/desktopShell.mjs";
import { runForCaller, startedByUser } from "../src/host/origin.mjs";
import { cleanup, closeCodeFor, connect, open, ORIGIN, refused, startMain } from "./window-identity-harness.mjs";
import { sleep, until } from "./workspace.mjs";

test("the desktop widgets window gets its own token and only the calls its widgets make", async () => {
  const { info, call } = await startMain(["painter", "other", "desktop-widgets"]);
  const issued = (await call("window.issue", { window: "desktop", windowId: "desktop-widgets-0" })).result;
  assert.match(issued?.token ?? "", /^[0-9a-f]{64}$/);
  assert.notEqual(issued.token, info.windows.token);
  assert.notEqual((await call("window.issue", { window: "desktop", windowId: "desktop-widgets-1" })).result.token, issued.token);
  assert.ok((await call("window.issue", { window: "settings", windowId: "settings" })).error);
  assert.ok((await call("window.issue", { window: "desktop" })).error);
  for (const window of ["settings", "island", "plugin-window"]) assert.equal(await closeCodeFor(issued.port, { token: issued.token, window }), CLOSE.badToken, window);

  const { connection, snapshot } = await connect(issued, "desktop");
  assert.deepEqual([...new Set(snapshot.clients.map(({ window }) => window))], ["desktop"]);
  assert.equal(snapshot.clients.length, 3);
  assert.equal(snapshot.host, null);
  assert.ok(!JSON.stringify(snapshot).includes(info.windows.token));
  for (const method of ["status", "host", "access", "diag", "bisect", "devlog.read", "devlog.clear", "dev.reload", "window.issue"]) await assert.rejects(connection.call(method, { plugin: "painter" }), refused("forbidden"), method);
  await assert.rejects(connection.call("service.call", { service: "painter-whoami/v1", method: "ask" }), refused("forbidden"));
  await assert.rejects(connection.call("service.call", { service: "commands/v1", method: "setKeybinding", params: { plugin: "painter", command: "go", keybinding: null } }), refused("forbidden"));
  await assert.rejects(connection.call("service.on", { service: "secrets/v1", event: "changed" }), refused("forbidden"));
  await assert.rejects(connection.call("service.call", { service: "timers/v1", method: "list" }), refused("not-ready"), "a call its widgets make reaches the services");
  await assert.rejects(connection.call("plugin.call", { plugin: "painter", method: "hello" }), refused("forbidden"));
  await assert.rejects(connection.call("plugin.call", { plugin: "desktop-widgets", method: "hello" }), refused("forbidden"));
  assert.deepEqual(await connection.call("plugin.call", { plugin: "desktop-widgets", method: "syncSlotOwners", params: { owners: {} } }), { window: "desktop", params: { owners: {} } });
  assert.equal((await connection.call("client.wake", { plugin: "painter", window: "settings" })).window, "desktop");
  await assert.rejects(connection.call("client.wake", { plugin: "nobody" }), refused("forbidden"));

  const entry = snapshot.clients.find(({ plugin }) => plugin === "painter");
  assert.equal(await closeCodeFor(issued.port, { token: entry.token, window: "settings" }), CLOSE.badToken);
  const inner = await connect({ port: issued.port, token: entry.token }, "desktop");
  assert.deepEqual(await inner.connection.call("service.call", { service: "painter-whoami/v1", method: "ask" }), { window: "desktop", plugin: "painter" });
});

test("events for Fuyu's own windows and for other plugins do not reach the desktop widgets window", async () => {
  const server = await openWindowSocket({ origins: [ORIGIN], snapshot: () => ({}), onCall: () => null });
  cleanup.push(() => server.close());
  const token = server.issueWindowToken({ window: "desktop", windowId: "desktop-widgets-0", owner: "desktop", plugin: null, shell: true });
  const seen = [];
  const connection = connectHost({ resolve: async () => ({ port: server.port, token }), window: "desktop", open, onSnapshot: () => seen.push("open"), onEvent: (name) => seen.push(name) });
  cleanup.push(() => connection.close());
  assert.ok(await until(() => seen.length === 1));
  server.publish("clients", [], { privilegedOnly: true });
  server.publish("plugin", { plugin: "@ann/demo" }, { plugin: "@ann/demo" });
  server.publish("service-unwanted", {}, { subscribers: new Set(["island"]) });
  server.publish("service-wanted", {}, { subscribers: new Set(["desktop"]) });
  server.publish("services", []);
  assert.ok(await until(() => seen.includes("services")));
  await sleep(20);
  assert.deepEqual(seen, ["open", "service-wanted", "services"]);
});

test("what the desktop widgets window starts does not count as started by the user", () => {
  const caller = { window: "desktop", limited: true };
  assert.equal(runForCaller(null, caller, startedByUser), false);
  assert.equal(runForCaller(null, { window: "island" }, startedByUser), true);
  const asked = { id: "a", surface: "island", confirmed: "always", content: "x", byUser: true };
  assert.deepEqual(runOptionsFor(asked, caller), { id: "a", surface: "island", content: "x" });
  assert.equal(runOptionsFor(asked, { window: "island" }).confirmed, "always");
});

test("the desktop widgets window sees the plugins that can put a widget on the desktop", () => {
  const entries = [
    { plugin: "@ann/clock", window: "desktop" },
    { plugin: "@ben/card", window: "island", slots: ["island.widget/v1"] },
    { plugin: "@cat/page", window: "island", slots: ["island.page/v1"] },
    { plugin: "@dan/prefs", window: "settings", slots: ["desktop.widget/v1"] },
    { plugin: "@eve/shelf", window: "island", slots: ["ann.shelf/v1"] },
  ];
  const host = {
    slotPoints: () => ({ "ann.shelf/v1": { owner: "@ann/clock", surface: "desktop" }, "cat.row/v1": { owner: "@cat/page", surface: "island" } }),
    clients: () => entries,
    dormantSlots: () => [{ plugin: "@fay/asleep", windows: ["desktop"], slots: [] }, { plugin: "@gus/asleep", windows: ["settings"], slots: [] }],
  };
  const view = desktopView(host);
  assert.deepEqual(view.clients.map(({ plugin }) => plugin), ["@ann/clock", "@ben/card", "@eve/shelf"]);
  assert.deepEqual(view.dormantSlots.map(({ plugin }) => plugin), ["@fay/asleep"]);
  assert.deepEqual(Object.keys(view.slotPoints), ["ann.shelf/v1"]);
  assert.equal(desktopAllows("service.call", { service: "actions/v1", method: "run" }), true);
  for (const method of ["setEnabled", "confirm", "setSecret", "constructor"]) assert.equal(desktopAllows("service.call", { service: "actions/v1", method }), false, method);
  assert.equal(desktopAllows("service.call", { service: "toString", method: "call" }), false);
});
