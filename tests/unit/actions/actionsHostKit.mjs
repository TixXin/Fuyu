import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { actionsV1, clipboardActionsV1, commandsV1 } from "@fuyu/plugin-services";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export async function until(check, ms = 3000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    const value = await check();
    if (value) return value;
    await sleep(10);
  }
  return check();
}

function fakeRust(extra = {}) {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const vault = new Map();
  const asked = new Map();
  const methods = {
    ...extra,
    "pluginKernel.secretList": ({ plugin }) => ({ names: [...vault.keys()].filter((key) => key.startsWith(`${plugin}:`)).map((key) => key.slice(plugin.length + 1)) }),
    "pluginKernel.secretGet": ({ plugin, name }) => ({ value: vault.get(`${plugin}:${name}`) ?? null }),
    "pluginKernel.secretSet": ({ plugin, name, value }) => void vault.set(`${plugin}:${name}`, value) ?? {},
    "pluginKernel.secretRemove": ({ plugin, name }) => ({ removed: vault.delete(`${plugin}:${name}`) }),
    "clipboard.copyText": () => ({ ok: true }),
  };
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", async (line) => {
    const message = JSON.parse(line);
    if (message.method === undefined) {
      asked.get(message.id)?.(message);
      asked.delete(message.id);
      return;
    }
    if (message.id === undefined) return;
    const method = methods[message.method];
    if (!method) return write({ id: message.id, result: null });
    write({ id: message.id, result: (await method(message.params)) ?? {} });
  });
  const call = (method, params) =>
    new Promise((resolve, reject) => {
      const id = `rust-${asked.size + 1}`;
      asked.set(id, (message) => (message.error ? reject(new Error(message.error.message)) : resolve(message.result)));
      write({ id, method, params });
    });
  return { rpc: connect({ input: toHost, write: (text) => fromHost.write(text) }), vault, call };
}

export async function open(files = {}, { prepare = () => undefined, methods = {} } = {}) {
  const dir = mkdtempSync(join(tmpdir(), "actions-host-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const dataDir = join(dir, "data");
  const actionsDir = join(dataDir, "actions", "actions");
  if (Object.keys(files).length > 0) {
    mkdirSync(actionsDir, { recursive: true });
    for (const [name, text] of Object.entries(files)) writeFileSync(join(actionsDir, name), text);
  }
  prepare(dataDir);
  const rust = fakeRust(methods);
  const fetched = [];
  const fetchImpl = async (url, init) => {
    fetched.push({ url: String(url), headers: new Headers(init?.headers) });
    return new Response(JSON.stringify({ answer: 42 }), { headers: { "content-type": "application/json" } });
  };
  const host = await startHost({ dir, dataDir, builtins: BUILTINS, rpc: rust.rpc, fetchImpl });
  cleanup.push(() => host.stop());
  await host.settle();
  let actions;
  let clip;
  let commands;
  await host.ctx.plugin({
    name: "caller",
    apply: (ctx) => {
      actions = ctx.services.get(actionsV1);
      clip = ctx.services.get(clipboardActionsV1);
      commands = ctx.services.get(commandsV1);
    },
  });
  const windowActions = new Proxy({}, { get: (_, method) => (params) => host.serviceHub.callFromWindow({ service: "actions/v1", method, params }, "settings") });
  return { host, rust, actions: windowActions, pluginActions: actions, clip, commands, actionsDir, fetched };
}

export async function agree(actions, params, confirmed = true) {
  const asked = await actions.run(params);
  assert.equal(asked.state, "needs-confirm");
  return actions.run({ ...params, confirmed, content: asked.confirm.content });
}

export const LOOKUP = {
  format: 1,
  id: "local/lookup01",
  title: "Lookup",
  accepts: { input: "text" },
  surfaces: ["clipboard"],
  steps: [{ type: "http", method: "GET", url: "https://api.example.com/q?s={{input|url}}", headers: { Authorization: "Bearer {{secret.token}}" } }],
};
