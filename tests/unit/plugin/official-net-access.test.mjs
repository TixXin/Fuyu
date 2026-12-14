import assert from "node:assert/strict";
import { once } from "node:events";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import http from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { defineService } from "@fuyu/plugin-base/services";

const cleanup = [];
after(async () => {
  for (const fn of cleanup.splice(0).reverse()) await fn();
});

const METHODS = { methods: { run: true }, events: {} };

function manifest(name, service) {
  return JSON.stringify({
    name, version: "1.0.0", type: "module", license: "MIT",
    repository: `github:${name.split("/")[0].slice(1)}/plugins`, engines: { fuyu: ">=0.5.0" },
    fuyu: { manifest: 1, displayName: { "zh-CN": name, en: name }, description: { "zh-CN": "测试", en: "Test" }, icon: "icon.svg", categories: ["utilities"], host: "host.mjs", provides: [service] },
  });
}

function probe(service, port) {
  return [
    'import dns from "node:dns";',
    'import net from "node:net";',
    'import { createSocket } from "node:dgram";',
    'import { defineService } from "@fuyu/plugin-base/services";',
    `const probe = defineService("${service}", ${JSON.stringify(METHODS)});`,
    "const attempt = (fn) => { try { fn(); return 'ok'; } catch (error) { return error.code; } };",
    "const listen = (host) => new Promise((resolve) => {",
    "  const server = net.createServer();",
    "  server.once('error', (error) => resolve(error.code));",
    "  try { server.listen(0, host, () => server.close(() => resolve('ok'))); } catch (error) { resolve(error.code); }",
    "});",
    "export function apply(ctx) {",
    "  ctx.services.provide(probe, { run: async () => ({",
    "    anyAddress: await listen('0.0.0.0'),",
    "    loopback: await listen('127.0.0.1'),",
    "    localhost: await listen('localhost'),",
    "    udp: attempt(() => createSocket('udp4').close()),",
    "    lookup: attempt(() => dns.lookup('example.invalid', () => {})),",
    `    connect: attempt(() => new net.Socket().on('error', () => {}).connect(${port}, '127.0.0.1').destroy()),`,
    `    websocket: attempt(() => new WebSocket('ws://127.0.0.1:${port}').close()),`,
    `    fetch: await fetch('http://127.0.0.1:${port}/').then(() => 'ok', (error) => error.code),`,
    "  }) });",
    "}",
  ].join("\n");
}

const PLUGINS = [
  { id: "@fuyu/netprobe", service: "fuyu.netprobe/v1", entry: "source: market\n  official: true" },
  { id: "@ann/netprobe", service: "ann.netprobe/v1", entry: "source: market" },
];

const LISTENING = { anyAddress: "ok", loopback: "ok", localhost: "ok" };
const OPEN = { ...LISTENING, udp: "ok", lookup: "ok", connect: "ok", websocket: "ok", fetch: "ok" };
const DENIED = { ...LISTENING, udp: "ERR_ACCESS_DENIED", lookup: "ERR_ACCESS_DENIED", connect: "ERR_ACCESS_DENIED", websocket: "ERR_ACCESS_DENIED", fetch: "undeclared-network" };

function workspace(port) {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-net-access-"));
  const write = (rel, content) => {
    mkdirSync(join(dir, rel, ".."), { recursive: true });
    writeFileSync(join(dir, rel), content, "utf8");
  };
  write("app/builtins.json", JSON.stringify({ format: 1, plugins: [] }));
  write("data/plugins.yml", PLUGINS.map((item) => `- id: "${item.id}"\n  ${item.entry}\n`).join(""));
  for (const item of PLUGINS) {
    write(`data/packages/${item.id}/package.json`, manifest(item.id, item.service));
    write(`data/packages/${item.id}/icon.svg`, "<svg/>");
    write(`data/packages/${item.id}/host.mjs`, probe(item.service, port));
  }
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  return dir;
}

async function ready(host, service) {
  const deadline = Date.now() + 8000;
  for (;;) {
    try {
      return await host.serviceHub.invoke(service, "run", {}, {});
    } catch (error) {
      if (Date.now() > deadline) throw error;
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
  }
}

for (const enableWorkerPool of [true, false]) {
  test(`official plugins keep raw sockets and third-party ones can only listen (worker pool ${enableWorkerPool ? "on" : "off"})`, async () => {
    const server = http.createServer((_request, response) => response.end("ok")).listen(0, "127.0.0.1");
    await once(server, "listening");
    cleanup.push(() => server.close());
    const dir = workspace(server.address().port);
    const host = await startHost({ dir: join(dir, "data"), builtins: join(dir, "app"), tier: "main", interceptNet: true, enableWorkerPool, memorySampling: false });
    cleanup.push(() => host.stop());
    await host.settle();
    for (const item of PLUGINS) defineService(item.service, METHODS);
    assert.deepEqual(await ready(host, "fuyu.netprobe/v1"), OPEN);
    assert.deepEqual(await ready(host, "ann.netprobe/v1"), DENIED);
  });
}
