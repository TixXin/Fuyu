import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { agentsV1, commandsV1, systemContextV1 } from "@fuyu/plugin-services";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { CHANGE_SETTLE_MS, changeKey, changedEvent, focusParams, fromRust, reportEntry, sessionEntry, usageReport } from "../../../src/desktop/ui/features/agent-status/host/index.mjs";
import { createAgentSourceRegistry } from "../../../src/desktop/ui/features/agent-status/host/sources.mjs";
import { agentFeedOf, announceAgentsChanged, watchWindowAgentsFeed } from "../../../src/desktop/ui/features/agent-status/plugin/agentFeed.ts";
import { activityOf } from "../../../src/desktop/ui/features/center-pattern/centerSettings.ts";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

function fakeRust(methods) {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const seen = [];
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", async (line) => {
    const message = JSON.parse(line);
    seen.push(message);
    if (message.id === undefined) return;
    const method = methods[message.method];
    if (!method) return write({ id: message.id, error: { code: "no-method", message: `Rust has no method ${message.method}` } });
    try {
      write({ id: message.id, result: await method(message.params) });
    } catch (error) {
      write({ id: message.id, error: { code: error.code, message: error.message, ...(error.data ? { data: error.data } : {}) } });
    }
  });
  const rpc = connect({ input: toHost, write: (text) => fromHost.write(text) });
  return {
    rpc,
    asked: (method) => seen.filter((message) => message.method === method).map((message) => message.params),
    send: (name, data) => write({ method: "event", params: { name, data } }),
  };
}

async function open(methods) {
  const dir = mkdtempSync(join(tmpdir(), "agents-host-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const rust = fakeRust(methods);
  const host = await startHost({ dir, builtins: BUILTINS, rpc: rust.rpc });
  cleanup.push(() => host.stop());
  await host.settle();
  let agents;
  const fork = host.ctx.plugin({ name: "asker", apply: (ctx) => void (agents = ctx.services.get(agentsV1)) });
  await fork;
  const entries = [...host.ctx.loader.entries(), { fork, options: { id: "asker", [Symbol.for("fuyu.plugin-source")]: { source: "builtin" } } }];
  host.ctx.loader.entries = () => entries;
  return { host, rust, agents };
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function until(check, ms = 5000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (check()) return true;
    await sleep(10);
  }
  return check();
}

const ENTRY = { key: "claudeCode:a1", provider: "claudeCode", sessionId: "a1", title: "Fix the build", cwd: "/work", phase: "running", light: "working", updatedAt: 5, remoteHost: null, listed: true, unseen: false, turnStartedAt: 1 };

test("the agents plugin provides agents/v1 through Rust", async () => {
  const { host, rust, agents } = await open({
    "agents.sessions": () => ({ sessions: [ENTRY], others: [] }),
    "agents.usage": () => ({ claude: null, codex: null }),
    "agents.focus": ({ provider }) => ({ found: provider === "claudeCode" }),
    "agents.remoteHosts": () => ({ hosts: [] }),
  });
  assert.equal(host.status().find((plugin) => plugin.id === "agents").state, "running");
  assert.deepEqual(await agents.sessions(), { sessions: [ENTRY], others: [] });
  assert.deepEqual(await agents.usage(), { claude: null, codex: null });
  assert.deepEqual(await agents.focus({ provider: "claudeCode", sessionId: "a1" }), { found: true });
  assert.deepEqual(rust.asked("agents.focus"), [{ provider: "claudeCode", sessionId: "a1", cwd: null, title: null }]);
  await assert.rejects(agents.focus({}), { code: "bad-params" });
  await assert.rejects(agents.focus({ provider: "codex", window: 1 }), { code: "bad-params" });
  assert.equal(rust.asked("agents.focus").length, 1);
  assert.deepEqual(await agents.remoteHosts(), { hosts: [] });
});

test("switched-off agents are peer-gone, and a stopped agents plugin is not-ready", async () => {
  const { host, agents } = await open({
    "agents.sessions": () => {
      throw Object.assign(new Error("The agents plugin is switched off."), { code: "inactive" });
    },
  });
  await assert.rejects(agents.sessions(), (error) => error.code === "peer-gone" && error.data.reason === "inactive");
  [...host.ctx.loader.entries()].find((candidate) => candidate.options.id === "agents").update({ disabled: true });
  assert.ok(await until(() => !host.services().some((service) => service.name === "agents/v1")));
  await assert.rejects(agents.sessions(), { code: "not-ready" });
});

test("the island's sessions and usage turn into the shape Rust answers with", () => {
  const session = { provider: "claudeCode", sessionId: "a1", cwd: "/work", title: "Fix the build", model: "opus", phase: "running", lastMessage: null, updatedAt: 5, host: null, turnStartedAt: 1 };
  assert.deepEqual(sessionEntry(session, { listed: true, unseen: false, light: "working" }), { ...ENTRY, model: "opus" });
  assert.equal(sessionEntry(session, { listed: true, unseen: false }).light, "done");
  const done = { ...session, sessionId: "b2", phase: "completed", remoteHost: "box", replyAsks: true };
  const feed = agentFeedOf([session, done], [session], new Set(["claudeCode:b2"]), [{ id: "x", name: "X", phase: "running", updatedAt: 9, title: "t" }]);
  assert.deepEqual(feed.sessions.map(({ key, light, listed, unseen, remoteHost }) => ({ key, light, listed, unseen, remoteHost })), [
    { key: "claudeCode:a1", light: "working", listed: true, unseen: false, remoteHost: null },
    { key: "claudeCode:b2", light: "yourTurn", listed: false, unseen: true, remoteHost: "box" },
  ]);
  assert.deepEqual(feed.others, [{ id: "x", name: "X", phase: "running", updatedAt: 9 }]);
  assert.deepEqual(reportEntry(null), { id: "", name: "", phase: "idle", updatedAt: 0 });
  assert.deepEqual(activityOf(feed), [{ phase: "running", updatedAt: 5 }, { phase: "completed", updatedAt: 5 }, { phase: "running", updatedAt: 9 }]);
  assert.equal("compacting" in sessionEntry(session, { listed: true, unseen: false }), false);
  assert.equal("lastReply" in sessionEntry(session, { listed: true, unseen: false }), false);
  assert.equal(sessionEntry({ ...session, lastMessage: "Done.\n\n  All   green" }, { listed: true, unseen: false }).lastReply, "Done. All green");
  assert.equal(Array.from(sessionEntry({ ...session, lastMessage: "y".repeat(300) }, { listed: true, unseen: false }).lastReply).length, 120);
  const squeezing = agentFeedOf([{ ...session, compacting: true }], [], new Set(), []);
  assert.equal(squeezing.sessions[0].compacting, true);
  assert.deepEqual(activityOf(squeezing), [{ phase: "running", updatedAt: 5, compacting: true }]);
  const usage = { updatedAt: 3, fiveHour: { name: "5h", used: 40, resetsAt: null }, sevenDay: null, models: [{ name: "opus", used: 10, resetsAt: 7 }], plan: "max", source: "api", error: { kind: "tokenExpired", message: "log in again" } };
  assert.deepEqual(usageReport(usage), { updatedAt: 3, fiveHour: { name: "5h", used: 40, resetsAt: null }, sevenDay: null, models: [{ name: "opus", used: 10, resetsAt: 7 }], plan: "max", source: "api", error: "tokenExpired" });
  assert.equal(usageReport(null), null);
  assert.deepEqual(focusParams({ provider: "codex", cwd: "" }), { provider: "codex", sessionId: null, cwd: null, title: null });
  assert.equal(fromRust({ code: "inactive", message: "off" }).code, "peer-gone");
  assert.equal(fromRust("plain").data.reason, "failed");
});

test("plugins can register external agent sources for sessions, focus and usage, and stopping withdraws them", async () => {
  const { host, rust, agents } = await open({
    "agents.sessions": () => ({ sessions: [ENTRY], others: [] }),
    "agents.usage": () => ({ claude: null, codex: null }),
    "agents.focus": () => ({ found: false }),
    "agents.remoteHosts": () => ({ hosts: [] }),
  });
  let changed = 0;
  const offChanged = agents.on("changed", () => {
    changed += 1;
  });
  const focusedArgs = [];
  const aiderPlugin = await host.ctx.plugin({
    name: "aider-harness",
    inject: ["agents.sources"],
    apply(ctx) {
      ctx.agentSources.register({
        provider: "aider",
        sessions: () => [
          {
            sessionId: "s-aider",
            title: "Refactor API",
            cwd: "/repo",
            phase: "running",
            light: "working",
            updatedAt: 42,
          },
        ],
        others: () => [{ id: "aider-bg", name: "Aider Daemon", phase: "running", updatedAt: 40 }],
        focus: (params) => {
          focusedArgs.push(params);
          return { found: true };
        },
        usage: () => ({
          updatedAt: 50,
          fiveHour: { name: "5h", used: 25, resetsAt: 100 },
          sevenDay: null,
          models: [],
          plan: "pro",
          source: "plugin",
        }),
      });
      assert.throws(
        () => ctx.agentSources.register({ provider: "aider" }),
        { code: "conflict" },
      );
    },
  });
  assert.ok(await until(() => changed >= 1));
  const sessions = await agents.sessions();
  assert.equal(sessions.sessions.length, 2);
  assert.deepEqual(sessions.sessions[1], {
    key: "aider:s-aider",
    provider: "aider",
    sessionId: "s-aider",
    title: "Refactor API",
    cwd: "/repo",
    phase: "running",
    light: "working",
    updatedAt: 42,
    remoteHost: null,
    listed: true,
    unseen: false,
  });
  assert.deepEqual(sessions.others, [{ id: "aider-bg", name: "Aider Daemon", phase: "running", updatedAt: 40 }]);
  assert.deepEqual(await agents.focus({ provider: "aider", sessionId: "s-aider", cwd: "/repo" }), { found: true });
  assert.equal(focusedArgs.length, 1);
  assert.equal(rust.asked("agents.focus").length, 0);
  const usage = await agents.usage();
  assert.equal(usage.extra?.aider?.plan, "pro");
  assert.equal(usage.extra?.aider?.fiveHour?.used, 25);

  await aiderPlugin.dispose();
  assert.ok(await until(() => changed >= 2));
  assert.deepEqual(await agents.sessions(), { sessions: [ENTRY], others: [] });
  assert.deepEqual(await agents.usage(), { claude: null, codex: null });
  await offChanged();
});

test("the next-waiting shortcut is a command with a default key that asks the island to jump", async () => {
  const { host, agents } = await open({ "agents.sessions": () => ({ sessions: [], others: [] }) });
  let commands;
  await host.ctx.plugin({ name: "shortcut-caller", apply: (ctx) => void (commands = ctx.services.get(commandsV1)) });
  const asked = [];
  const off = agents.on("nextWaiting", (event) => void asked.push(event));
  let listed = null;
  for (let tries = 0; tries < 100 && !listed; tries += 1) {
    listed = (await commands.list({})).items.find((item) => item.pluginId === "agents" && item.id === "next-waiting") ?? null;
    if (!listed) await sleep(10);
  }
  assert.equal(listed?.defaultKeybinding, "Alt+Shift+W");
  await commands.run({ plugin: "agents", command: "next-waiting" });
  assert.ok(await until(() => asked.length === 1));
  assert.deepEqual(asked[0], {});
  await off();
});

test("subscribing to agents/v1 changed starts on-demand Rust watching, coalesces bursts, ignores updatedAt-only ticks, and stops when disposed", async () => {
  let current = { sessions: [ENTRY], others: [] };
  let rustDigest = JSON.stringify(current);
  const { host, rust, agents } = await open({
    "agents.sessions": () => {
      const nextDigest = JSON.stringify(current);
      if (nextDigest !== rustDigest) {
        rustDigest = nextDigest;
        rust.send("agents.changed", {});
      }
      return current;
    },
    "agents.usage": () => ({ claude: null, codex: null }),
    "agents.focus": () => ({ found: false }),
    "agents.remoteHosts": () => ({ hosts: [] }),
    "agents.watch": ({ watching }) => ({ watching }),
  });

  const heard = [];
  const watcherPlugin = await host.ctx.plugin({
    name: "desk-pet",
    apply(ctx) {
      ctx.services.get(agentsV1).on("changed", (event) => {
        heard.push(event);
      });
    },
  });

  assert.ok(await until(() => rust.asked("agents.watch").some((item) => item?.watching === true), 500));

  for (const phase of ["running", "waiting"]) {
    current = {
      sessions: [{ ...ENTRY, phase, light: phase === "waiting" ? "needs" : "working" }],
      others: [{ id: "ext/one", name: "Ext", phase: "failed", updatedAt: 10 }],
    };
    rustDigest = JSON.stringify(current);
    rust.send("agents.changed", {});
  }

  assert.ok(await until(() => heard.length === 1, 800));
  assert.deepEqual(heard[0], { count: 2, running: 0, waiting: 1, failed: 1 });

  current = { sessions: [{ ...ENTRY, phase: "failed", light: "failed" }], others: [] };
  assert.equal((await agents.sessions()).sessions[0].phase, "failed");
  assert.ok(await until(() => heard.length === 2, 800));
  assert.deepEqual(heard[1], { count: 1, running: 0, waiting: 0, failed: 1 });

  current = { sessions: [{ ...current.sessions[0], updatedAt: 999 }], others: [] };
  rustDigest = JSON.stringify(current);
  rust.send("agents.changed", {});
  await sleep(350);
  assert.equal(heard.length, 2);

  await watcherPlugin.dispose();
  assert.ok(await until(() => rust.asked("agents.watch").at(-1)?.watching === false, 500));

  current = { sessions: [], others: [] };
  rust.send("agents.changed", {});
  await sleep(350);
  assert.equal(heard.length, 2);
});

test("unsubscribed hosts ignore agents.changed without polling Rust, and disabling the agents plugin turns watching off", async () => {
  assert.deepEqual(
    changedEvent({
      sessions: [ENTRY, { ...ENTRY, key: "codex:b2", provider: "codex", sessionId: "b2", phase: "waiting", light: "needs" }],
      others: [{ id: "ext/f", name: "Ext", phase: "failed", updatedAt: 1 }],
    }),
    { count: 3, running: 1, waiting: 1, failed: 1 },
  );
  assert.equal(
    changeKey({ sessions: [ENTRY], others: [] }),
    changeKey({ sessions: [{ ...ENTRY, updatedAt: 999 }], others: [] }),
  );

  let current = { sessions: [ENTRY], others: [] };
  let failWatchOnce = true;
  const { host, rust } = await open({
    "agents.sessions": () => current,
    "agents.usage": () => ({ claude: null, codex: null }),
    "agents.focus": () => ({ found: false }),
    "agents.remoteHosts": () => ({ hosts: [] }),
    "systemContext.watch": ({ events }) => events,
    "agents.watch": ({ watching }) => {
      if (watching && failWatchOnce) {
        failWatchOnce = false;
        throw Object.assign(new Error("The agents plugin is switched off."), { code: "inactive" });
      }
      return { watching };
    },
  });

  rust.send("agents.changed", {});
  await sleep(CHANGE_SETTLE_MS * 2);
  assert.equal(rust.asked("agents.sessions").length, 0);

  await host.ctx.plugin({
    name: "first-subscriber",
    apply(ctx) {
      ctx.services.get(agentsV1).on("changed", () => {});
    },
  });
  assert.ok(await until(() => rust.asked("agents.watch").some((item) => item?.watching === true), 500));
  await sleep(30);
  await host.ctx.plugin({
    name: "subscriber",
    apply(ctx) {
      ctx.services.get(agentsV1).on("changed", () => {});
    },
  });
  assert.ok(await until(() => rust.asked("agents.watch").filter((item) => item?.watching === true).length >= 2, 500));
  assert.equal(rust.asked("agents.watch").at(-1)?.watching, true);

  [...host.ctx.loader.entries()].find((candidate) => candidate.options.id === "agents").update({ disabled: true });
  assert.ok(await until(() => !host.services().some((service) => service.name === "agents/v1")));
  assert.ok(await until(() => rust.asked("agents.watch").at(-1)?.watching === false, 500));
  const askedBefore = rust.asked("agents.sessions").length;

  current = { sessions: [], others: [] };
  rust.send("agents.changed", {});
  await sleep(CHANGE_SETTLE_MS * 2);
  assert.equal(rust.asked("agents.sessions").length, askedBefore);

  const contextSub = await host.ctx.plugin({
    name: "context-subscriber",
    apply(ctx) {
      ctx.services.get(systemContextV1).on("idle", () => {});
    },
  });
  assert.ok(await until(() => rust.asked("systemContext.watch").some((item) => item?.events?.includes("idle")), 500));
  [...host.ctx.loader.entries()].find((candidate) => candidate.options.id === "device-events").update({ disabled: true });
  await sleep(CHANGE_SETTLE_MS);
  assert.deepEqual(rust.asked("systemContext.watch").at(-1)?.events, ["idle"]);
  contextSub.dispose();
  assert.ok(await until(() => Array.isArray(rust.asked("systemContext.watch").at(-1)?.events) && rust.asked("systemContext.watch").at(-1).events.length === 0, 500));
  assert.equal(host.logs.filter((entry) => entry.type === "error").length, 0);
});

test("window agents feed coalesces bursts, ignores updatedAt-only ticks, and serializes slow async sources without out-of-order summaries", async () => {
  const sources = createAgentSourceRegistry();
  let base = { sessions: [ENTRY], others: [] };
  let calls = 0;
  sources.register({
    provider: "slowext",
    sessions: async () => {
      calls += 1;
      if (calls === 1) {
        await sleep(70);
        return [{ sessionId: "e1", phase: "running", light: "working", updatedAt: 1 }];
      }
      return [{ sessionId: "e1", phase: "waiting", light: "needs", updatedAt: 2 }];
    },
  });
  const heard = [];
  const watcher = watchWindowAgentsFeed({ getBase: () => base, sources, emit: (event) => heard.push(event), settleMs: 25 });
  cleanup.push(() => watcher.stop());

  announceAgentsChanged(base);
  await sleep(35);
  base = { sessions: [{ ...ENTRY, phase: "failed", light: "failed" }], others: [] };
  announceAgentsChanged(base);
  assert.ok(await until(() => heard.length === 2 || (calls >= 2 && heard.at(-1)?.failed === 1), 600));
  await sleep(80);
  assert.deepEqual(heard.at(-1), { count: 2, running: 0, waiting: 1, failed: 1 });

  const settledCount = heard.length;
  base = { sessions: [{ ...base.sessions[0], updatedAt: 9_999 }], others: [] };
  announceAgentsChanged(base);
  await sleep(80);
  assert.equal(heard.length, settledCount);
});
