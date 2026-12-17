import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { startHost } from "@fuyu/plugin-base/host";
import { agentsV1 } from "@fuyu/plugin-services";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { changeKey, sessionEntry, usageReport } from "../../../src/desktop/ui/features/agent-status/host/index.mjs";
import { createAgentSourceRegistry } from "../../../src/desktop/ui/features/agent-status/host/sources.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const cleanup = [];

after(async () => {
  for (const step of cleanup.reverse()) await step();
});

function fakeRust(methods) {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", async (line) => {
    const message = JSON.parse(line);
    if (message.id === undefined) return;
    const method = methods[message.method];
    if (!method) return write({ id: message.id, error: { code: "no-method", message: `Rust has no method ${message.method}` } });
    try {
      write({ id: message.id, result: await method(message.params) });
    } catch (error) {
      write({ id: message.id, error: { code: error.code, message: error.message } });
    }
  });
  return connect({ input: toHost, write: (text) => fromHost.write(text) });
}

async function open(methods) {
  const dir = mkdtempSync(join(tmpdir(), "agents-host-usage-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const host = await startHost({ dir, builtins: BUILTINS, rpc: fakeRust(methods) });
  cleanup.push(() => host.stop());
  await host.settle();
  let agents;
  await host.ctx.plugin({ name: "asker", apply: (ctx) => void (agents = ctx.services.get(agentsV1)) });
  return { host, agents };
}

test("usageReport preserves optional balance wallets and credits while omitting empty balance shells", () => {
  assert.deepEqual(
    usageReport({
      updatedAt: 9,
      fiveHour: null,
      sevenDay: null,
      models: [],
      plan: null,
      source: "dshApi",
      error: null,
      balance: { available: true, wallets: [{ currency: "CNY", total: "18.50", toppedUp: "10.00", granted: "8.50" }] },
    }),
    {
      updatedAt: 9,
      fiveHour: null,
      sevenDay: null,
      models: [],
      plan: null,
      source: "dshApi",
      error: null,
      balance: { available: true, wallets: [{ currency: "CNY", total: "18.50", toppedUp: "10.00", granted: "8.50" }] },
    },
  );
  assert.deepEqual(
    usageReport({
      updatedAt: 10,
      fiveHour: null,
      sevenDay: null,
      models: [],
      plan: "pro",
      source: "workbuddy",
      error: null,
      balance: { credits: { today: 12.5, sevenDay: 42.75, total: 50, totalTokens: 14000, sessions: 2 } },
    }),
    {
      updatedAt: 10,
      fiveHour: null,
      sevenDay: null,
      models: [],
      plan: "pro",
      source: "workbuddy",
      error: null,
      balance: { credits: { today: 12.5, sevenDay: 42.75, total: 50, totalTokens: 14000, sessions: 2 } },
    },
  );
  const noBalance = usageReport({
    updatedAt: 11,
    fiveHour: { name: "", used: 20, resetsAt: null },
    sevenDay: null,
    models: [],
    plan: null,
    source: "glm",
    error: null,
    balance: { wallets: [] },
  });
  assert.equal("balance" in noBalance, false);
});

test("agents/v1.usage forwards Rust extra providers and keeps them alongside plugin seam usage sources", async () => {
  const rustExtra = {
    antigravity: {
      updatedAt: 100,
      fiveHour: { name: "", used: 42, resetsAt: 500 },
      sevenDay: null,
      models: [{ name: "3p5h", used: 81, resetsAt: 600 }],
      plan: "AI Pro",
      source: "antigravity",
      error: null,
    },
    cursor: {
      updatedAt: 100,
      fiveHour: null,
      sevenDay: null,
      models: [{ name: "month", used: 65, resetsAt: 700 }],
      plan: "Pro",
      source: "cursor",
      error: null,
    },
    dsh: {
      updatedAt: 100,
      fiveHour: null,
      sevenDay: null,
      models: [],
      plan: null,
      source: "dshApi",
      error: null,
      balance: { available: true, wallets: [{ currency: "CNY", total: "18.50", toppedUp: "18.50", granted: "0.00" }] },
    },
  };
  const { host, agents } = await open({
    "agents.sessions": () => ({ sessions: [], others: [] }),
    "agents.usage": () => ({ claude: null, codex: null, extra: rustExtra }),
  });

  const beforePlugin = await agents.usage();
  assert.deepEqual(Object.keys(beforePlugin.extra ?? {}).sort(), ["antigravity", "cursor", "dsh"]);
  assert.equal(beforePlugin.extra.dsh.balance.wallets[0].total, "18.50");

  const plugin = await host.ctx.plugin({
    name: "custom-usage",
    inject: ["agents.sources"],
    apply(ctx) {
      ctx.agentSources.register({
        provider: "custom",
        usage: () => ({ updatedAt: 200, fiveHour: { name: "5h", used: 15, resetsAt: null }, source: "plugin" }),
      });
    },
  });

  const withPlugin = await agents.usage();
  assert.deepEqual(Object.keys(withPlugin.extra ?? {}).sort(), ["antigravity", "cursor", "custom", "dsh"]);
  assert.equal(withPlugin.extra.custom.fiveHour.used, 15);
  assert.equal(withPlugin.extra.antigravity.fiveHour.used, 42);

  await plugin.dispose();

  const registry = createAgentSourceRegistry();
  const merged = await registry.mergeUsage({ claude: null, codex: null, extra: rustExtra });
  assert.deepEqual(Object.keys(merged.extra ?? {}).sort(), ["antigravity", "cursor", "dsh"]);
});

test("sessionEntry and changeKey handle optional failureReason only for failed sessions", () => {
  const base = {
    provider: "claudeCode",
    sessionId: "s1",
    cwd: "/work",
    title: "Run tests",
    phase: "failed",
    updatedAt: 5,
  };
  assert.equal(sessionEntry({ ...base, failureReason: "quota" }, { listed: true, unseen: false, light: "failed" }).failureReason, "quota");
  assert.equal("failureReason" in sessionEntry({ ...base, failureReason: "bogus" }, { listed: true, unseen: false, light: "failed" }), false);
  assert.equal("failureReason" in sessionEntry({ ...base, phase: "completed", failureReason: "quota" }, { listed: true, unseen: false, light: "done" }), false);
  assert.notEqual(
    changeKey({ sessions: [{ ...base, light: "failed" }], others: [] }),
    changeKey({ sessions: [{ ...base, light: "failed", failureReason: "network" }], others: [] }),
  );
});

test("hiddenProviders passes through the source merge and is part of the change key", async () => {
  const registry = createAgentSourceRegistry();
  const base = { sessions: [], others: [], hiddenProviders: ["codex"] };
  assert.deepEqual((await registry.mergeSessions(base)).hiddenProviders, ["codex"]);
  assert.equal("hiddenProviders" in (await registry.mergeSessions({ sessions: [], others: [] })), false);
  registry.register({ provider: "ext", sessions: () => [{ sessionId: "x" }] });
  assert.deepEqual((await registry.mergeSessions(base)).hiddenProviders, ["codex"]);
  assert.notEqual(changeKey({ sessions: [], others: [] }), changeKey(base));
});
