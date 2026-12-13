import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { TIER } from "../../../packages/plugin-base/src/host/peer.mjs";
import { provideApprovalsService } from "../../../src/desktop/ui/features/agent-status/host/approvalsHost.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

function fakeRust() {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const reports = [];
  createInterface({ input: fromHost }).on("line", (line) => {
    const { id, method, params } = JSON.parse(line);
    if (method === "approvals.attend") reports.push(params);
    if (id === undefined) return;
    const answer = method === "approvals.attend" ? { result: { plugins: params.plugins } } : { error: { code: "no-method", message: method } };
    toHost.write(`${JSON.stringify({ jsonrpc: "2.0", id, ...answer })}\n`);
  });
  return { rpc: connect({ input: toHost, write: (text) => fromHost.write(text) }), reports };
}

function plugin(dir, name, permissions) {
  const root = join(dir, "packages", name);
  mkdirSync(root, { recursive: true });
  const id = `@ann/${name}`;
  writeFileSync(
    join(root, "package.json"),
    JSON.stringify({
      name: id,
      version: "1.0.0",
      type: "module",
      license: "MIT",
      repository: "github:ann/test",
      engines: { fuyu: ">=0.3.11" },
      fuyu: { manifest: 1, displayName: { "zh-CN": "测试", en: "Test" }, description: { "zh-CN": "测试", en: "Test" }, icon: "icon.svg", categories: ["developer"], host: "host.mjs", inject: { optional: ["approvals/v1"] }, permissions },
    }),
  );
  writeFileSync(join(root, "icon.svg"), "<svg></svg>");
  writeFileSync(
    join(root, "host.mjs"),
    `import { approvalsV1 } from ${JSON.stringify(import.meta.resolve("@fuyu/plugin-services"))};
    export const name = ${JSON.stringify(id)};
    export function apply(ctx) { globalThis.__approvalAttendApis[${JSON.stringify(id)}] = ctx.services.get(approvalsV1); }`,
  );
  return [`- id: '${id}'`, "  source: dev", `  path: ./packages/${name}`];
}

async function until(predicate, ms = 4000) {
  const deadline = Date.now() + ms;
  while (!predicate() && Date.now() < deadline) await new Promise((resolve) => setTimeout(resolve, 10));
  return predicate();
}

test("approvals/v1 attend tells Rust which running plugins someone can answer through", async () => {
  const dir = mkdtempSync(join(tmpdir(), "approvals-attend-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  const apis = {};
  globalThis.__approvalAttendApis = apis;
  cleanup.push(() => delete globalThis.__approvalAttendApis);
  const lines = [...plugin(dir, "reader", ["approvals:read"]), ...plugin(dir, "phone", ["approvals:read", "approvals:decide"]), ...plugin(dir, "guard", ["approvals:read", "approvals:decide"])];
  writeFileSync(join(dir, "plugins.yml"), `${lines.join("\n")}\n`);
  const rust = fakeRust();
  const host = await startHost({ dir, builtins: BUILTINS, rpc: rust.rpc });
  cleanup.push(() => host.stop());
  await host.settle();

  await assert.rejects(apis["@ann/reader"].attend({ attending: true }), { code: "permission-undeclared" });
  await assert.rejects(apis["@ann/phone"].attend({ attending: "yes" }), { code: "bad-params" });
  await assert.rejects(
    host.serviceHub.windowCall("service.call", { service: "approvals/v1", method: "attend", params: { attending: true } }, "main", "@ann/phone"),
    { code: "forbidden" },
  );
  assert.deepEqual(rust.reports, []);

  assert.deepEqual(await apis["@ann/phone"].attend({ attending: true }), { attending: true });
  await apis["@ann/phone"].attend({ attending: true });
  await apis["@ann/guard"].attend({ attending: true });
  await apis["@ann/guard"].attend({ attending: false });
  assert.deepEqual(rust.reports.map((report) => report.plugins), [["@ann/phone"], ["@ann/guard", "@ann/phone"], ["@ann/phone"]]);
  const order = rust.reports.map((report) => report.seq);
  assert.deepEqual(order, [...new Set(order)].sort((a, b) => a - b), "each report is newer than the one before");

  [...host.ctx.loader.entries()].find((entry) => entry.options.id === "@ann/phone").update({ disabled: true });
  assert.ok(await until(() => rust.reports.at(-1).plugins.length === 0), "a stopped plugin answers nothing");
});

test("a plugin in a host of its own keeps attending until that host reports it gone", async () => {
  const reports = [];
  const listeners = new Map();
  let methods = null;
  const permissions = ["approvals:read", "approvals:decide"];
  const entry = { options: { id: "@fuyu/mobile-bridge", permissions, [TIER]: "worker" } };
  provideApprovalsService({
    on: (event, listener) => listeners.set(event, listener),
    effect: () => undefined,
    loader: { entries: () => [entry] },
    rust: { on: () => undefined, call: async (_method, params) => void reports.push(params.plugins) },
    services: { provide: (_definition, impl) => ((methods = impl), { emit: () => true }) },
  });
  const caller = { plugin: "@fuyu/mobile-bridge" };
  await methods.attend({ attending: true }, caller);
  listeners.get("internal/status")();
  assert.deepEqual(reports, [["@fuyu/mobile-bridge"]], "another plugin starting or stopping changes nothing");
  listeners.get("plugin-base/remote-plugin-gone")("@fuyu/mobile-bridge");
  assert.deepEqual(reports, [["@fuyu/mobile-bridge"], []]);

  await methods.attend({ attending: true }, caller);
  entry.options.disabled = true;
  listeners.get("internal/status")();
  assert.deepEqual(reports.at(-1), []);

  assert.deepEqual(await methods.attend({ attending: true }, caller), { attending: false });
  assert.deepEqual(reports.at(-1), [], "a late attend from a disabled plugin does not put it back");
});
