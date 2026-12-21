import assert from "node:assert/strict";
import { once } from "node:events";
import { after, test } from "node:test";
import WebSocket from "ws";
import { connectHost, createServiceProxy, HostCallError } from "@fuyu/plugin-base/client";
import { openWindowSocket } from "@fuyu/plugin-base/host";
import { Services } from "../src/host/services.mjs";
import { Context } from "cordis";
import { CLOSE, PEER_ORIGIN, PEER_WINDOW, WINDOW_PROTOCOL } from "@fuyu/plugin-base/protocol";
import { defineService } from "@fuyu/plugin-base/services";
import { sleep, until } from "./workspace.mjs";

const ORIGIN = "tauri://localhost";
const open = (url) => new WebSocket(url, { origin: ORIGIN });
const servers = [];
after(async () => {
  for (const server of servers) await server.close();
});

async function serve(snapshot = () => ({ plugins: [] }), onCall = (method) => ({ method })) {
  const server = await openWindowSocket({ origins: [ORIGIN, "http://tauri.localhost"], snapshot, onCall, helloWithinMs: 300 });
  servers.push(server);
  return server;
}

function raw(server, origin = ORIGIN) {
  const socket = new WebSocket(`ws://127.0.0.1:${server.port}/`, { origin });
  const closed = new Promise((resolve) => socket.on("close", (code) => resolve(code)));
  const errored = new Promise((resolve) => socket.on("error", (error) => resolve(error)));
  const opened = new Promise((resolve) => socket.on("open", resolve));
  return { socket, closed, errored, opened };
}

test("a window with the token gets a snapshot, its calls answered and the events in order", async () => {
  let plugins = [{ id: "a", state: "running" }];
  const server = await serve(() => ({ plugins }), (method, params, window) => ({ method, params, window }));
  const snapshots = [];
  const events = [];
  const connection = connectHost({
    resolve: async () => ({ port: server.port, token: server.token }),
    window: "main",
    open,
    onSnapshot: (snapshot, info) => snapshots.push({ snapshot, info }),
    onEvent: (name, data) => events.push([name, data]),
  });
  assert.ok(await until(() => connection.state === "open"));
  assert.deepEqual(snapshots[0], { snapshot: { plugins }, info: { seq: 0, fresh: true } });
  assert.deepEqual(await connection.call("status", { x: 1 }), { method: "status", params: { x: 1 }, window: "main" });
  assert.deepEqual(server.windows(), ["main"]);
  for (let index = 1; index <= 50; index += 1) server.publish("tick", index);
  assert.ok(await until(() => events.length === 50));
  assert.deepEqual(events.map(([, data]) => data), Array.from({ length: 50 }, (_, index) => index + 1));
  connection.close();
});

test("a thrown error in a call comes back with its code", async () => {
  const server = await serve(undefined, () => {
    throw Object.assign(new Error("not here"), { code: "no-method" });
  });
  const connection = connectHost({ resolve: async () => ({ port: server.port, token: server.token }), window: "main", open });
  assert.ok(await until(() => connection.state === "open"));
  await assert.rejects(connection.call("missing"), (error) => error.code === "no-method" && error.message === "not here");
  connection.close();
});

test("an unknown origin is refused before the socket opens", async () => {
  const server = await serve();
  const { errored } = raw(server, "http://evil.example");
  assert.match(String((await errored).message), /403/);
});

test("a wrong token, a missing hello and a wrong protocol are each closed with their own code", async () => {
  const server = await serve();
  const wrong = raw(server);
  await wrong.opened;
  wrong.socket.send(JSON.stringify({ type: "hello", token: "0".repeat(64), protocol: 1, window: "main" }));
  assert.equal(await wrong.closed, CLOSE.badToken);
  const silent = raw(server);
  assert.equal(await silent.closed, CLOSE.noHello);
  const old = raw(server);
  await old.opened;
  old.socket.send(JSON.stringify({ type: "hello", token: server.token, protocol: 99, window: "main" }));
  assert.equal(await old.closed, CLOSE.badProtocol);
  assert.deepEqual(server.windows(), []);
});

test("when the host restarts on a new port and token, the window reconnects and gets a fresh snapshot", async () => {
  const first = await serve(() => ({ generation: 1 }), () => new Promise(() => {}));
  let target = { port: first.port, token: first.token };
  const snapshots = [];
  const states = [];
  const connection = connectHost({
    resolve: async () => target,
    window: "island",
    open,
    retryMs: [0, 20, 50],
    onSnapshot: (snapshot) => snapshots.push(snapshot),
    onState: (state) => states.push(state),
  });
  assert.ok(await until(() => connection.state === "open"));
  const waiting = connection.call("slow", null, { timeoutMs: 60000 });
  const second = await serve(() => ({ generation: 2 }));
  target = { port: second.port, token: second.token };
  const started = Date.now();
  await first.close();
  await assert.rejects(waiting, (error) => error.code === "peer-gone");
  assert.ok(Date.now() - started < 1000, "the waiting call failed at once");
  assert.ok(await until(() => snapshots.length === 2));
  assert.deepEqual(snapshots, [{ generation: 1 }, { generation: 2 }]);
  assert.ok(states.includes("reconnecting"));
  assert.equal(connection.state, "open");
  connection.close();
});

test("a window that misses an event asks for a snapshot instead of going on with a gap", async () => {
  const listeners = {};
  const sent = [];
  const fake = {
    send: (text) => sent.push(JSON.parse(text)),
    close() {},
    addEventListener: (type, listener) => (listeners[type] = listener),
  };
  const snapshots = [];
  const events = [];
  connectHost({
    resolve: async () => ({ port: 1, token: "t" }),
    window: "main",
    open: () => fake,
    onSnapshot: (snapshot) => snapshots.push(snapshot),
    onEvent: (name, data) => events.push(data),
  });
  await until(() => listeners.open);
  listeners.open();
  const deliver = (message) => listeners.message({ data: JSON.stringify(message) });
  deliver({ type: "welcome", protocol: 1, seq: 5, snapshot: "s5" });
  deliver({ type: "event", seq: 6, name: "e", data: 6 });
  deliver({ type: "event", seq: 8, name: "e", data: 8 });
  assert.deepEqual(events, [6]);
  assert.deepEqual(sent.at(-1), { type: "snapshot" });
  deliver({ type: "snapshot", seq: 8, snapshot: "s8" });
  deliver({ type: "event", seq: 9, name: "e", data: 9 });
  assert.deepEqual(snapshots, ["s5", "s8"]);
  assert.deepEqual(events, [6, 9]);
});

test("service events a window asked for before it connected, or before the host restarted, are asked for again from the snapshot handler", async () => {
  const asked = [];
  const record = (host) => (method, params) => {
    asked.push([host, method, params]);
    return null;
  };
  const first = await serve(() => ({}), record("first"));
  let target = { port: first.port, token: first.token };
  let connection = null;
  const proxy = createServiceProxy((method, params, options) => connection?.call(method, params, options) ?? Promise.reject(new Error("not connected yet")));
  const notes = proxy.get(defineService("notes/v1", { methods: { list: true }, events: { added: true } }));
  notes.on("added", () => {});
  connection = connectHost({
    resolve: async () => target,
    window: "main",
    open,
    retryMs: [0, 20, 50],
    onSnapshot: (snapshot, { fresh }) => {
      if (fresh) void proxy.resubscribe();
    },
  });
  try {
    const wanted = { service: "notes/v1", event: "added" };
    assert.ok(await until(() => asked.length === 1), "the first host was asked for the event");
    assert.deepEqual(asked, [["first", "service.on", wanted]]);
    const second = await serve(() => ({}), record("second"));
    target = { port: second.port, token: second.token };
    await first.close();
    assert.ok(await until(() => asked.length === 2), "the restarted host was asked for the event again");
    assert.deepEqual(asked[1], ["second", "service.on", wanted]);
  } finally {
    connection.close();
  }
});

test("plugin-scoped socket tokens bind caller.plugin on the host and never receive privileged snapshots or events", async () => {
  const server = await serve(
    (caller) => (caller?.plugin ? { clients: [], role: caller.plugin } : { clients: [{ plugin: "@a/b", token: "secret" }], role: "window" }),
    (method, params, window, plugin) => ({ method, params, window, plugin: plugin ?? null }),
  );
  const pluginToken = server.issuePluginToken("@evil/plugin");
  assert.notEqual(pluginToken, server.token);
  const windowSnapshots = [];
  const pluginSnapshots = [];
  const windowEvents = [];
  const pluginEvents = [];
  const mainConn = connectHost({
    resolve: async () => ({ port: server.port, token: server.token }),
    window: "settings",
    open,
    onSnapshot: (snap) => windowSnapshots.push(snap),
    onEvent: (name, data) => windowEvents.push([name, data]),
  });
  const pluginConn = connectHost({
    resolve: async () => ({ port: server.port, token: pluginToken }),
    window: "settings",
    open,
    onSnapshot: (snap) => pluginSnapshots.push(snap),
    onEvent: (name, data) => pluginEvents.push([name, data]),
  });
  try {
    assert.ok(await until(() => mainConn.state === "open" && pluginConn.state === "open"));
    assert.equal(windowSnapshots[0].role, "window");
    assert.equal(pluginSnapshots[0].role, "@evil/plugin");
    assert.deepEqual(pluginSnapshots[0].clients, []);
    assert.deepEqual(await mainConn.call("service.call", { x: 1 }), { method: "service.call", params: { x: 1 }, window: "settings", plugin: null });
    assert.deepEqual(await pluginConn.call("service.call", { x: 1 }), { method: "service.call", params: { x: 1 }, window: "settings", plugin: "@evil/plugin" });
    assert.deepEqual(server.windows(), ["settings"]);

    server.publish("clients", [{ secret: true }], { privilegedOnly: true });
    server.publish("services", [{ name: "timers/v1" }]);
    assert.ok(await until(() => windowEvents.length === 2 && pluginEvents.length === 1));
    assert.deepEqual(pluginEvents, [["services", [{ name: "timers/v1" }]]]);

    server.revokePluginToken("@evil/plugin");
    assert.ok(await until(() => pluginConn.state !== "open"));
  } finally {
    mainConn.close();
    pluginConn.close();
  }
});

test("a restricted host socket that closes late does not drop the restricted host already connected", async () => {
  let gone = 0;
  const dropped = [];
  const server = await openWindowSocket({ origins: [ORIGIN], snapshot: () => ({}), onCall: () => true, onPeerClose: () => (gone += 1), onSubscriberClose: (id) => dropped.push(id), helloWithinMs: 300 });
  servers.push(server);
  const token = server.issuePeerToken();
  const peer = async () => {
    const socket = new WebSocket(`ws://127.0.0.1:${server.port}/`, { origin: PEER_ORIGIN });
    await once(socket, "open");
    const welcomed = new Promise((resolve) => socket.on("message", (data) => JSON.parse(String(data)).type === "welcome" && resolve()));
    socket.send(JSON.stringify({ type: "hello", token, protocol: WINDOW_PROTOCOL, window: PEER_WINDOW }));
    await welcomed;
    return socket;
  };
  const late = await peer();
  const current = await peer();
  late.close();
  await once(late, "close");
  await sleep(50);
  assert.equal(gone, 0);
  assert.deepEqual(dropped, []);
  assert.equal(server.peerConnected(), true);
  current.close();
  assert.ok(await until(() => gone === 1));
  assert.deepEqual(dropped, [PEER_WINDOW]);
});

test("dev mode preserves truncated host stack across Services and WebSocket boundaries while non-dev omits it", async () => {
  const def = defineService("ann.debug/v1", { methods: { explode: true }, events: {} });
  const impl = {
    explode() {
      function innerHostCrash() {
        throw new Error("host exploded");
      }
      innerHostCrash();
    },
  };

  const devCtx = new Context();
  const devServices = new Services({ dev: true });
  devServices.install(devCtx);
  devServices.provideBuiltin(devCtx, def, impl);
  const devServer = await openWindowSocket({
    origins: [ORIGIN],
    includeStack: true,
    snapshot: () => ({}),
    onCall: (method, params, window, plugin) => devServices.windowCall(method, params, window, plugin),
    helloWithinMs: 300,
  });
  servers.push(devServer);

  const prodCtx = new Context();
  const prodServices = new Services({ dev: false });
  prodServices.install(prodCtx);
  prodServices.provideBuiltin(prodCtx, def, impl);
  const prodServer = await openWindowSocket({
    origins: [ORIGIN],
    includeStack: false,
    snapshot: () => ({}),
    onCall: (method, params, window, plugin) => prodServices.windowCall(method, params, window, plugin),
    helloWithinMs: 300,
  });
  servers.push(prodServer);

  const devConn = connectHost({ resolve: async () => ({ port: devServer.port, token: devServer.token }), window: "island", open });
  const prodConn = connectHost({ resolve: async () => ({ port: prodServer.port, token: prodServer.token }), window: "island", open });
  try {
    assert.ok(await until(() => devConn.state === "open" && prodConn.state === "open"));
    async function triggerFromWindow() {
      return devConn.call("service.call", { service: "ann.debug/v1", method: "explode", params: null });
    }
    await assert.rejects(triggerFromWindow(), (error) => {
      assert.ok(error instanceof HostCallError);
      assert.equal(error.code, "failed");
      assert.equal(typeof error.data?.__devStack, "string");
      assert.match(error.data.__devStack, /innerHostCrash/);
      assert.match(error.stack, /triggerFromWindow/);
      assert.match(error.stack, /--- host stack ---/);
      assert.match(error.stack, /innerHostCrash/);
      return true;
    });

    await assert.rejects(
      prodConn.call("service.call", { service: "ann.debug/v1", method: "explode", params: null }),
      (error) => {
        assert.ok(error instanceof HostCallError);
        assert.equal(error.data?.__devStack, undefined, "production mode never leaks host stack traces");
        assert.doesNotMatch(error.stack ?? "", /--- host stack ---/);
        return true;
      },
    );
  } finally {
    devConn.close();
    prodConn.close();
    await devCtx.fiber.dispose();
    await prodCtx.fiber.dispose();
  }
});

test("hasWindow reports connected app surfaces without scanning plugin or peer sockets", async () => {
  const server = await openWindowSocket({
    origins: ["tauri://localhost"],
    snapshot: () => ({ ok: true }),
    onCall: () => null,
  });
  const wsUrl = `ws://127.0.0.1:${server.port}`;
  const connectClient = (hello) =>
    new Promise((resolve, reject) => {
      const ws = new WebSocket(wsUrl, { headers: { origin: "tauri://localhost" } });
      ws.once("open", () => ws.send(JSON.stringify(hello)));
      ws.once("message", () => resolve(ws));
      ws.once("error", reject);
    });
  let settingsSocket = null;
  let pluginSocket = null;
  try {
    assert.equal(server.hasWindow("settings"), false);
    const pluginToken = server.issuePluginToken("@ann/demo");
    pluginSocket = await connectClient({ type: "hello", protocol: WINDOW_PROTOCOL, token: pluginToken, window: "settings" });
    assert.equal(server.hasWindow("settings"), false);

    settingsSocket = await connectClient({ type: "hello", protocol: WINDOW_PROTOCOL, token: server.token, window: "settings" });
    assert.equal(server.hasWindow("settings"), true);
    assert.equal(server.hasWindow("main"), false);

    const closed = new Promise((resolve) => settingsSocket.once("close", resolve));
    settingsSocket.close();
    await closed;
    await new Promise((resolve) => setTimeout(resolve, 20));
    assert.equal(server.hasWindow("settings"), false);
  } finally {
    pluginSocket?.close();
    settingsSocket?.close();
    await server.close();
  }
});
