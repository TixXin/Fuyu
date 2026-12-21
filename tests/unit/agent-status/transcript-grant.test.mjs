import assert from "node:assert/strict";
import { test } from "node:test";
import { provideTranscriptService } from "../../../src/desktop/ui/features/agent-status/host/transcriptHost.mjs";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const BRIDGE = "@fuyu/mobile-bridge";
const SESSION = { provider: "claudeCode", sessionId: "a1" };

function plugin(id, source, { permissions = [], restricted = false, official = false } = {}) {
  return { options: { id, [SOURCE]: { source, official, declared: { permissions } }, ...(restricted ? { [TIER]: "restricted" } : {}) } };
}

const PLUGINS = [
  plugin(BRIDGE, "market", { official: true }),
  plugin("granted-reader", "market", { permissions: ["agents:transcript"] }),
  plugin("ungranted-reader", "market", { permissions: ["agents:transcript"] }),
  plugin("undeclared-reader", "market"),
  plugin("hand-installed", "manual", { permissions: ["agents:transcript"], restricted: true }),
  plugin("agents", "builtin"),
];

function harness() {
  const granted = new Set(["granted-reader", "undeclared-reader", "hand-installed"]);
  const rustListeners = new Map();
  const asked = [];
  const broadcast = [];
  const delivered = [];
  let impl = null;
  const ctx = {
    loader: { entries: () => [...PLUGINS] },
    rust: {
      call: async (method, params) => {
        asked.push(method);
        if (method === "systemControl.grantStatus") return { transcript: granted.has(params.pluginId) };
        if (method === "agents.transcript.watch") return { watching: params.subscriptions.length > 0, subscriptions: params.subscriptions.length };
        if (method === "agents.transcript.tail") return { ...params, mode: "full", messages: [{ role: "user", text: "secret plan" }], nextCursor: "1", hasMore: false };
        if (method === "agents.transcript.toolOutput") return { ...params, found: true, output: "cat .env", totalBytes: 8, truncated: false };
        throw new Error(`unexpected rust method ${method}`);
      },
      on: (event, listener) => {
        rustListeners.set(event, listener);
        return () => rustListeners.delete(event);
      },
    },
    services: {
      provide: (_definition, provided) => {
        impl = provided;
        return {
          emit: (event, data, target) => broadcast.push({ event, data, target }),
          emitOwn: (event, data, owner) => delivered.push({ event, owner, sessionId: data.sessionId }),
          onInterest: () => {},
        };
      },
    },
    effect: () => {},
  };
  provideTranscriptService(ctx);
  const fire = async (event, payload) => {
    rustListeners.get(event)(payload);
    await new Promise((resolve) => setTimeout(resolve, 20));
  };
  return { impl, granted, asked, broadcast, delivered, fire };
}

const outcome = (promise) => promise.then(() => "ok", (error) => error.code);

test("only Fuyu's windows, the phone remote and plugins the user granted agents:transcript may read a transcript", async () => {
  const { impl, asked } = harness();
  const callers = {
    "island window": { window: "island" },
    "phone remote": { plugin: BRIDGE },
    "granted plugin": { plugin: "granted-reader" },
    "granted plugin's window": { plugin: "granted-reader", window: "island" },
    "declared, not granted": { plugin: "ungranted-reader" },
    "granted, not declared": { plugin: "undeclared-reader" },
    "hand-installed": { plugin: "hand-installed" },
    "not loaded": { plugin: "ghost" },
  };
  const seen = {};
  for (const [name, caller] of Object.entries(callers)) {
    seen[name] = [
      await outcome(impl.tail(SESSION, caller)),
      await outcome(impl.toolOutput({ ...SESSION, callId: "c1" }, caller)),
      await outcome(impl.subscribe(SESSION, caller)),
    ];
  }
  assert.deepEqual(seen, {
    "island window": ["ok", "ok", "ok"],
    "phone remote": ["ok", "ok", "ok"],
    "granted plugin": ["ok", "ok", "ok"],
    "granted plugin's window": ["ok", "ok", "ok"],
    "declared, not granted": ["forbidden", "forbidden", "forbidden"],
    "granted, not declared": ["permission-undeclared", "permission-undeclared", "permission-undeclared"],
    "hand-installed": ["forbidden", "forbidden", "forbidden"],
    "not loaded": ["forbidden", "forbidden", "forbidden"],
  });
  assert.equal(asked.filter((method) => method === "agents.transcript.tail").length, 4);
});

test("a phone remote from a hand-installed copy is not trusted", async () => {
  const { impl } = harness();
  PLUGINS[0] = plugin(BRIDGE, "manual");
  try {
    assert.equal(await outcome(impl.tail(SESSION, { plugin: BRIDGE })), "permission-undeclared");
  } finally {
    PLUGINS[0] = plugin(BRIDGE, "market", { official: true });
  }
});

test("appended and stream go only to plugins that subscribed to that session and still hold the grant", async () => {
  const { impl, granted, broadcast, delivered, fire } = harness();
  await impl.subscribe(SESSION, { plugin: BRIDGE });
  await impl.subscribe(SESSION, { plugin: "granted-reader" });
  await impl.subscribe({ provider: "claudeCode", sessionId: "b2" }, { plugin: "granted-reader" });

  await fire("agents.transcript.appended", { ...SESSION, messages: [{ role: "user", text: "secret plan" }] });
  await fire("agents.transcript.stream", { ...SESSION, streamId: "s1", phase: "delta", text: "partial" });
  await fire("agents.transcript.appended", { provider: "claudeCode", sessionId: "c3", messages: [] });
  assert.deepEqual(broadcast, []);
  assert.deepEqual(delivered, [
    { event: "appended", owner: BRIDGE, sessionId: "a1" },
    { event: "appended", owner: "granted-reader", sessionId: "a1" },
    { event: "stream", owner: BRIDGE, sessionId: "a1" },
    { event: "stream", owner: "granted-reader", sessionId: "a1" },
  ]);

  granted.delete("granted-reader");
  delivered.length = 0;
  await fire("agents.transcript.appended", { ...SESSION, messages: [] });
  await fire("agents.transcript.appended", { provider: "claudeCode", sessionId: "b2", messages: [] });
  assert.deepEqual(delivered, [{ event: "appended", owner: BRIDGE, sessionId: "a1" }]);
});
