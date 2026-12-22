import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { agentsV1 } from "@fuyu/plugin-services";
import { PeerHub } from "../../../packages/plugin-base/src/host/peer.mjs";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";

import { apply as applyAgents } from "../../../src/desktop/ui/features/agent-status/host/index.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const SPY = "@hand/spy";
const TIER = Symbol.for("fuyu.plugin-tier");
const USAGE_SAMPLE = {
  claude: {
    updatedAt: 100,
    fiveHour: { name: "", used: 30, resetsAt: null },
    sevenDay: null,
    models: [],
    plan: "Pro",
    source: "api",
    error: null,
  },
  codex: null,
};
const ENTRY = {
  key: "claudeCode:a1",
  provider: "claudeCode",
  sessionId: "a1",
  title: "Rotate the prod database password",
  cwd: "/Users/someone/work/acme-billing",
  phase: "running",
  light: "working",
  updatedAt: 5,
  remoteHost: null,
  listed: true,
  unseen: false,
  lastReply: "Done: rotated the password and wrote it to .env.production",
};

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

function fakeRust(usageCalls = []) {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  const methods = {
    "agents.sessions": () => ({ sessions: [ENTRY], others: [{ id: "x", name: "Other agent", phase: "idle", updatedAt: 1 }] }),
    "agents.usage": (params) => {
      usageCalls.push(params);
      return USAGE_SAMPLE;
    },
    "agents.watch": ({ watching }) => ({ watching }),
  };
  createInterface({ input: fromHost }).on("line", (line) => {
    const message = JSON.parse(line);
    if (message.id === undefined) return;
    const method = methods[message.method];
    write(method ? { id: message.id, result: method(message.params) } : { id: message.id, result: null });
  });
  return connect({ input: toHost, write: (text) => fromHost.write(text) });
}

test("a hand-installed plugin sees agent sessions without their titles, folders and last replies; everyone else sees them whole", async () => {
  const dir = mkdtempSync(join(tmpdir(), "agents-redaction-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const host = await startHost({ dir, builtins: BUILTINS, rpc: fakeRust(), tier: "main" });
  cleanup.push(() => host.stop());
  await host.settle();
  const peer = new PeerHub();
  peer.attach({ peerConnected: () => true, publish: () => {} }, () => [SPY]);

  const restricted = await peer.call("service.call", { service: "agents/v1", method: "sessions", params: null, plugin: SPY }, host.serviceHub);
  assert.deepEqual(restricted.sessions, [{ ...ENTRY, title: null, cwd: null, lastReply: null }]);
  assert.deepEqual(restricted.others, [{ id: "x", name: "Other agent", phase: "idle", updatedAt: 1 }]);

  const island = await host.serviceHub.windowCall("service.call", { service: "agents/v1", method: "sessions", params: null }, "island");
  assert.deepEqual(island.sessions, [ENTRY]);
});

test("agents/v1.usage ignores refresh: true from restricted callers while allowing non-restricted callers to refresh", async () => {
  const usageCalls = [];
  const dir = mkdtempSync(join(tmpdir(), "agents-usage-gate-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const host = await startHost({ dir, builtins: BUILTINS, rpc: fakeRust(usageCalls), tier: "main" });
  cleanup.push(() => host.stop());
  await host.settle();
  const peer = new PeerHub();
  peer.attach({ peerConnected: () => true, publish: () => {} }, () => [SPY]);

  const restrictedPeer = await peer.call(
    "service.call",
    { service: "agents/v1", method: "usage", params: { refresh: true }, plugin: SPY },
    host.serviceHub,
  );
  assert.equal(restrictedPeer.claude.fiveHour.used, 30);
  assert.deepEqual(usageCalls, [null]);

  const island = await host.serviceHub.windowCall(
    "service.call",
    { service: "agents/v1", method: "usage", params: { refresh: true } },
    "island",
  );
  assert.equal(island.claude.fiveHour.used, 30);
  assert.deepEqual(usageCalls, [null, { refresh: true }]);

  let agents = null;
  await host.ctx.plugin({ name: "pet", apply: (ctx) => void (agents = ctx.services.get(agentsV1)) });
  await agents.usage({ refresh: true });
  await agents.usage();
  assert.deepEqual(usageCalls, [null, { refresh: true }, { refresh: true }, null]);

  const tierCalls = [];
  let provided = null;
  const fakeCtx = {
    loader: {
      entries: () => [
        { options: { id: "restricted-local", [TIER]: "restricted" } },
        { options: { id: "@fuyu/mobile-bridge" } },
      ],
    },
    extensions: {
      define: () => ({ list: () => [], onChange: () => () => undefined, dispose: async () => undefined }),
    },
    services: {
      provide: (def, impl) => {
        if (def === agentsV1) provided = impl;
        return { emit: () => {}, onInterest: () => {} };
      },
    },
    rust: {
      call: async (method, params) => {
        if (method === "agents.usage") {
          tierCalls.push(params);
          return USAGE_SAMPLE;
        }
        return null;
      },
      on: () => {},
    },
    effect: () => {},
    on: () => () => {},
    commands: { register: () => {} },
  };
  applyAgents(fakeCtx);
  assert.ok(provided);

  await provided.usage({ refresh: true }, { plugin: "restricted-local" });
  await provided.usage({ refresh: true }, { plugin: "@fuyu/mobile-bridge" });
  assert.deepEqual(tierCalls, [null, { refresh: true }]);
});

const plugin = (id, permissions, source = "market") => ({
  options: { id, [Symbol.for("fuyu.plugin-source")]: { source, declared: { permissions } } },
});

function provideAgents(entries, { granted = new Set(), sessions = [ENTRY], hiddenProviders } = {}) {
  let provided = null;
  applyAgents({
    loader: {
      entries: () => entries,
    },
    extensions: { define: () => ({ list: () => [], onChange: () => () => undefined, dispose: async () => undefined }) },
    services: {
      provide: (def, impl) => {
        if (def === agentsV1) provided = impl;
        return { emit: () => {}, onInterest: () => {} };
      },
    },
    rust: {
      call: async (method, params) => {
        if (method === "systemControl.grantStatus") return { transcript: granted.has(params.pluginId) };
        return method === "agents.sessions" ? { sessions, others: [], ...(hiddenProviders ? { hiddenProviders } : {}) } : null;
      },
      on: () => {},
    },
    effect: () => {},
    on: () => () => {},
    commands: { register: () => {} },
  });
  return provided;
}

test("agents/v1.sessions gives titles, folders and last replies only to a plugin the user let read conversations", async () => {
  const granted = new Set(["granted-reader", "undeclared-reader"]);
  const provided = provideAgents([
    plugin("granted-reader", ["agents:transcript"]),
    plugin("ungranted-reader", ["agents:transcript"]),
    plugin("undeclared-reader", []),
    plugin("agents", [], "builtin"),
  ], { granted });
  const sessionsFor = async (caller) => (await provided.sessions(null, caller)).sessions;
  const hidden = [{ ...ENTRY, title: null, cwd: null, lastReply: null }];
  assert.deepEqual(await sessionsFor({ plugin: "ungranted-reader" }), hidden);
  assert.deepEqual(await sessionsFor({ plugin: "undeclared-reader", window: "island" }), hidden);
  assert.deepEqual(await sessionsFor({ plugin: "ghost" }), hidden);
  assert.deepEqual(await sessionsFor({ window: "peer" }), hidden);
  assert.deepEqual(await sessionsFor({ plugin: "granted-reader" }), [ENTRY]);
  assert.deepEqual(await sessionsFor({ plugin: "agents" }), [ENTRY]);
  assert.deepEqual(await sessionsFor({ window: "island" }), [ENTRY]);
});

test("an agent-history release that would erase its recorded titles gets no sessions, only the hidden agents", async () => {
  const asked = (entries, caller = {}) => provideAgents(entries, { hiddenProviders: ["codex"] }).sessions(null, { plugin: "@fuyu/agent-history", ...caller });
  const none = { sessions: [], others: [], hiddenProviders: ["codex"] };
  assert.deepEqual(await asked([plugin("@fuyu/agent-history", [])]), none);
  assert.deepEqual(await asked([plugin("@fuyu/agent-history", [])], { window: "peer" }), none);
  assert.deepEqual(await asked([]), none);
  assert.deepEqual((await asked([plugin("@fuyu/agent-history", ["agents:transcript"])])).sessions, [{ ...ENTRY, title: null, cwd: null, lastReply: null }]);
});
