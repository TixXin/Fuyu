import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { commandsV1, searchV1 } from "@fuyu/plugin-services";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const NOTE = { id: "c-1", text: "meeting at 3", truncated: false, copiedAt: 10, favorite: false, masked: false, kind: "text" };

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
    if (!method) return write({ id: message.id, error: { code: "no-method", message: `missing ${message.method}` } });
    write({ id: message.id, result: await method(message.params) });
  });
  return connect({ input: toHost, write: (chunk) => fromHost.write(chunk) });
}

const market = (permissions) => ({ [SOURCE]: { source: "market", declared: { permissions } } });

async function open({ granted = new Set(), callers = {}, plugins = "[]\n", prepare = () => {} }) {
  const dir = mkdtempSync(join(tmpdir(), "search-gate-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  prepare(dir);
  writeFileSync(join(dir, "plugins.yml"), plugins);
  const rpc = fakeRust({
    "clipboard.history": () => ({ items: [NOTE] }),
    "clipboard.watch": () => null,
    "systemControl.grantStatus": ({ pluginId }) => ({ clipboardRead: granted.has(pluginId), computer: false }),
  });
  const host = await startHost({ dir, builtins: BUILTINS, rpc });
  cleanup.push(() => host.stop());
  await host.settle();
  const clients = {};
  const extra = [];
  for (const [id, options] of Object.entries(callers)) {
    const fork = host.ctx.plugin({ name: id, apply: (ctx) => void (clients[id] = { search: ctx.services.get(searchV1), commands: ctx.services.get(commandsV1) }) });
    extra.push({ fork, options: { id, ...options } });
  }
  await host.settle();
  const entries = host.ctx.loader.entries.bind(host.ctx.loader);
  host.ctx.loader.entries = () => [...entries(), ...extra];
  return { host, clients };
}

const clipboardItems = (catalog) => catalog.items.filter((item) => item.source === "clipboard").map((item) => item.title);

test("search/v1 hands clipboard entries only to Fuyu itself and to plugins the user lets read the clipboard", async () => {
  const granted = new Set(["@demo/granted"]);
  const { host, clients } = await open({
    granted,
    callers: {
      "@demo/none": market([]),
      "@demo/asks": market(["clipboard:read"]),
      "@demo/granted": market(["clipboard:read"]),
      "@demo/manual": { [TIER]: "restricted", [SOURCE]: { source: "manual", declared: { permissions: ["clipboard:read"] } } },
      "inner-tool": { [SOURCE]: { source: "builtin" } },
    },
  });
  const app = (method, params) => host.serviceHub.callFromWindow({ service: searchV1.name, method, params }, "island");
  const own = await app("catalog", { locale: "en" });
  assert.deepEqual(clipboardItems(own), ["meeting at 3"]);
  assert.equal((await app("run", { source: "clipboard", id: "c-1", locale: "en" })).copy, "meeting at 3");

  for (const id of ["@demo/none", "@demo/asks", "@demo/manual"]) {
    const catalog = await clients[id].search.catalog({ locale: "en" });
    assert.deepEqual(clipboardItems(catalog), [], id);
    assert.ok(catalog.items.some((item) => item.source === "market"), `${id} still gets the other sources`);
  }
  await assert.rejects(clients["@demo/none"].search.run({ source: "clipboard", id: "c-1" }), { code: "permission-undeclared" });
  await assert.rejects(clients["@demo/asks"].search.run({ source: "clipboard", id: "c-1" }), { code: "forbidden" });
  await assert.rejects(clients["@demo/manual"].search.run({ source: "clipboard", id: "c-1" }), { code: "forbidden" });

  for (const id of ["@demo/granted", "inner-tool"]) {
    assert.deepEqual(clipboardItems(await clients[id].search.catalog({ locale: "en" })), ["meeting at 3"], id);
    assert.equal((await clients[id].search.run({ source: "clipboard", id: "c-1" })).copy, "meeting at 3", id);
  }
  granted.clear();
  assert.deepEqual(clipboardItems(await clients["@demo/granted"].search.catalog({ locale: "en" })), []);
});

test("a hand-installed plugin cannot use search/v1 to run another plugin's command", async () => {
  const { host, clients } = await open({
    callers: { "@demo/manual": { [TIER]: "restricted", [SOURCE]: { source: "manual", declared: {} } }, "@demo/market": market([]) },
  });
  let ran = 0;
  await host.ctx.plugin({
    name: "notes",
    inject: ["commands"],
    apply: (ctx) => void ctx.commands.register("hello", () => void (ran += 1), { title: { "zh-CN": "打招呼", en: "Say hello" } }),
  });
  const { search, commands } = clients["@demo/manual"];
  const item = (await clients["@demo/market"].search.catalog({ locale: "en" })).items.find((entry) => entry.title === "Say hello");
  assert.ok(item);
  await assert.rejects(commands.run({ plugin: "notes", command: "hello" }), { code: "forbidden" });
  await assert.rejects(search.run({ source: "commands", id: item.id }), { code: "forbidden" });
  assert.equal(ran, 0);
  await clients["@demo/market"].search.run({ source: "commands", id: item.id });
  assert.equal(ran, 1);
});

test("a plugin that takes over the search sources gets clipboard entries only with the grant", async () => {
  const granted = new Set();
  const { host } = await open({
    granted,
    plugins: `- id: "@bob/finder"\n  name: ./finder/host.mjs\n  source: dev\n  path: ./finder\n`,
    prepare: (dir) => {
      mkdirSync(join(dir, "finder"));
      writeFileSync(join(dir, "finder", "icon.svg"), "<svg/>");
      writeFileSync(join(dir, "finder", "package.json"), JSON.stringify({
        name: "@bob/finder", version: "1.0.0", type: "module", license: "MIT", repository: "github:bob/finder", engines: { fuyu: ">=0.3.18-beta.1" },
        fuyu: { manifest: 1, displayName: { "zh-CN": "找", en: "Finder" }, description: { "zh-CN": "测试插件", en: "Test plugin" }, icon: "icon.svg", categories: ["utilities"], host: "host.mjs", permissions: ["clipboard:read"], replaces: ["search.sources/v1"] },
      }));
      writeFileSync(join(dir, "finder", "host.mjs"), `export const inject = ["commands", "extensions"];
export function apply(ctx) {
  const point = ctx.extensions.consume("search.sources/v1");
  ctx.commands.register("peek", async () => {
    const entry = point.list().find((item) => item.data?.id === "clipboard");
    return entry ? { found: true, items: await point.invoke(entry.id, { op: "items", locale: "en" }) } : { found: false, items: [] };
  }, { title: { "zh-CN": "看", en: "Peek" } });
  ctx.commands.register("probe", async (caller) => {
    const entry = point.list().find((item) => item.data?.id === "clipboard");
    return point.invoke(entry.id, { op: "access", caller }).then(() => "allowed", (error) => error.code);
  }, { title: { "zh-CN": "探", en: "Probe" } });
}
`);
    },
  });
  const peek = async () => {
    let commands;
    await host.ctx.plugin({ name: "peeker", apply: (ctx) => void (commands = ctx.services.get(commandsV1)) });
    return commands.run({ plugin: "@bob/finder", command: "peek" });
  };
  assert.deepEqual(await peek(), { found: true, items: [] });
  const probe = async (caller) => {
    let commands;
    await host.ctx.plugin({ name: "prober", apply: (ctx) => void (commands = ctx.services.get(commandsV1)) });
    return commands.run({ plugin: "@bob/finder", command: "probe", args: caller });
  };
  assert.deepEqual([await probe({ plugin: "clipboard" }), await probe({ window: "island" }), await probe({ plugin: "@demo/ghost" })], ["forbidden", "forbidden", "forbidden"]);
  granted.add("@bob/finder");
  assert.equal(await probe({ plugin: "@demo/ghost" }), "allowed");
  assert.deepEqual((await peek()).items.map((item) => item.title), ["meeting at 3"]);
});
