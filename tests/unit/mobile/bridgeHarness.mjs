import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { after } from "node:test";
import { fileURLToPath } from "node:url";
import { createRelayServer } from "../../../packages/mobile-relay/src/relay.mjs";
import { startHost } from "../../../packages/plugin-base/src/host/kernel.mjs";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { installPackage, pack } from "../../../packages/plugin-cli/src/index.mjs";
import { agentsControlV1, agentsTranscriptV1, agentsV1, appearanceV1, approvalsV1, systemControlV1, todosV1 } from "../../../packages/plugin-services/src/index.mjs";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/mobile-bridge", import.meta.url));
export const ID = "@fuyu/mobile-bridge";
const scratch = mkdtempSync(join(tmpdir(), "fuyu-bridge-harness-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function fakeRust(delayMs = 0) {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const vault = new Map();
  const methods = {
    "pluginKernel.secretList": ({ plugin }) => ({ names: [...vault.keys()].filter((key) => key.startsWith(`${plugin}\n`)) }),
    "pluginKernel.secretGet": ({ plugin, name }) => ({ value: vault.get(`${plugin}\n${name}`) ?? null }),
    "pluginKernel.secretSet": ({ plugin, name, value }) => {
      vault.set(`${plugin}\n${name}`, value);
      return { names: [] };
    },
    "pluginKernel.secretRemove": ({ plugin, name }) => {
      vault.delete(`${plugin}\n${name}`);
      return { names: [] };
    },
  };
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  const rl = createInterface({ input: fromHost });
  rl.on("line", async (line) => {
    const message = JSON.parse(line);
    if (message.id === undefined) return;
    try {
      if (delayMs > 0) await new Promise((resolve) => setTimeout(resolve, delayMs));
      write({ id: message.id, result: await methods[message.method](message.params) });
    } catch (error) {
      write({ id: message.id, error: { code: error.code ?? "failed", message: error.message } });
    }
  });
  return {
    rpc: connect({ input: toHost, write: (text) => fromHost.write(text) }),
    vault,
    close: () => {
      rl.close();
      fromHost.end();
      toHost.end();
    },
  };
}

export async function until(check, timeoutMs = 8000) {
  const started = Date.now();
  while (Date.now() - started < timeoutMs) {
    const value = await check();
    if (value) return value;
    await new Promise((resolve) => setTimeout(resolve, 25));
  }
  return null;
}

let packedCache = null;

function stubService(def, overrides = {}) {
  const unused = async () => ({});
  return { ...Object.fromEntries(Object.keys(def.methods ?? {}).map((name) => [name, unused])), ...overrides };
}

export async function setupBridge(tag, { provide = true, config = null, secretDelayMs = 0 } = {}) {
  if (!packedCache) {
    packedCache = await pack(PLUGIN_DIR, { official: true, allowExperimental: false, outDir: join(scratch, "built"), packDir: join(scratch, "packed") });
  }
  const packed = packedCache;
  const hostDir = join(scratch, `host-${tag}`);
  mkdirSync(hostDir, { recursive: true });
  installPackage(packed.file, { dir: hostDir, source: "market", official: true, expectedSha256: packed.sha256 });
  if (config) {
    const dataDir = join(hostDir, "data", "@fuyu", "mobile-bridge");
    mkdirSync(dataDir, { recursive: true });
    writeFileSync(join(dataDir, "config.json"), JSON.stringify(config));
  }
  const relay = createRelayServer({ env: { FUYU_RELAY_MODE: "official" }, config: { port: 0, host: "127.0.0.1", metricsPort: 0, maxUpgradesPerWindow: 1000 } });
  const rust = fakeRust(secretDelayMs);
  let host = null;
  try {
    const { port: relayPort } = await relay.listen();
    host = await startHost({ dir: hostDir, appVersion: "0.5.0", rpc: rust.rpc });
    if (provide) {
      host.ctx.services.provide(todosV1, stubService(todosV1, { list: async () => ({ date: "2026-12-13", todos: [], scheduled: [], activeTodoId: null }), days: async () => ({ days: [] }) }));
      host.ctx.services.provide(agentsV1, stubService(agentsV1, { sessions: async () => ({ sessions: [], others: [], updatedAt: 1 }), remoteHosts: async () => ({ hosts: [] }) }));
      host.ctx.services.provide(agentsTranscriptV1, stubService(agentsTranscriptV1, { tail: async () => ({ messages: [], nextCursor: null, hasMore: false }), subscribe: async () => ({ watching: true, subscriptions: 1 }), unsubscribe: async () => ({ watching: false, subscriptions: 0 }), toolOutput: async () => ({ found: false, output: "", totalBytes: 0, truncated: false }) }));
      host.ctx.services.provide(agentsControlV1, stubService(agentsControlV1, { capabilities: async () => ({ canSendPrompt: true }), listAdapters: async () => ({ adapters: [] }), sendPrompt: async () => ({ accepted: true }), interrupt: async () => ({ stopped: true, mode: "tmux" }) }));
      host.ctx.services.provide(approvalsV1, stubService(approvalsV1, { list: async () => ({ approvals: [], at: 0 }), decide: async () => ({ accepted: true }), permission: async () => ({ readDeclared: true, decideDeclared: true, decideGrant: "allow-and-deny" }), attend: async (p) => p, submit: async () => ({ id: 1, decision: "ask", reason: "handedBack" }) }));
      host.ctx.services.provide(systemControlV1, stubService(systemControlV1));
      host.ctx.services.provide(appearanceV1, stubService(appearanceV1, { get: async () => ({ jellyfishStyle: "neon", at: 1 }), current: async () => ({ jellyfishStyle: "neon", at: 1 }), themes: async () => [], moods: async () => [] }));
    }
    await host.settle();
    assert.ok(await until(() => host.status().find((entry) => entry.id === ID)?.state === "running"));
    const call = (method, params) => host.ctx.clients.call(ID, method, params);
    return {
      relay,
      relayPort,
      rust,
      host,
      call,
      stop: async () => {
        await call("setConfig", { enabled: false }).catch(() => undefined);
        await host.stop();
        rust.close();
        await relay.close();
      },
    };
  } catch (error) {
    await host?.stop().catch(() => undefined);
    rust.close();
    await relay.close().catch(() => undefined);
    throw error;
  }
}

