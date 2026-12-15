import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { approvalsV1 } from "@fuyu/plugin-services";
import { check } from "../../../packages/plugin-cli/src/index.mjs";
import { review } from "../../../packages/plugin-review/src/index.mjs";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { createMarketService } from "../../../src/desktop/ui/features/updater/host/market.mjs";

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
      write({ id: message.id, error: { code: error.code ?? "failed", message: error.message, ...(error.data ? { data: error.data } : {}) } });
    }
  });
  const rpc = connect({ input: toHost, write: (text) => fromHost.write(text) });
  return {
    rpc,
    asked: (method) => seen.filter((message) => message.method === method).map((message) => message.params),
    send: (name, data) => write({ method: "event", params: { name, data } }),
  };
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function until(predicate, ms = 4000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (predicate()) return true;
    await sleep(10);
  }
  return predicate();
}

function makePluginPackage(root, { name, displayName, permissions = [], replaces = [], hostCode }) {
  mkdirSync(root, { recursive: true });
  writeFileSync(
    join(root, "package.json"),
    JSON.stringify({
      name,
      version: "1.0.0",
      type: "module",
      license: "MIT",
      repository: "github:ann/test",
      engines: { fuyu: ">=0.3.11" },
      fuyu: {
        manifest: 1,
        displayName: displayName ?? { "zh-CN": "审批测试插件", en: "Approval Test Plugin" },
        description: { "zh-CN": "审批测试", en: "Approval test" },
        icon: "icon.svg",
        categories: ["developer"],
        host: "host.mjs",
        inject: { optional: ["approvals/v1"] },
        ...(permissions.length ? { permissions } : {}),
        ...(replaces.length ? { replaces } : {}),
      },
    }),
  );
  writeFileSync(join(root, "icon.svg"), "<svg></svg>");
  writeFileSync(join(root, "host.mjs"), hostCode);
}

const SAMPLE_APPROVAL = {
  id: 42,
  kind: "permission",
  agent: "claudeCode",
  sessionId: "s1",
  cwd: "/repo",
  toolName: "Bash",
  toolInput: { command: "git status" },
  receivedAt: 1000,
  canDecide: true,
};

test("approvals/v1 enforces manifest permissions, host-only decide, restricted block, non-replaceable, and on-demand watching", async () => {
  const dir = mkdtempSync(join(tmpdir(), "approvals-host-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));

  const apis = {};
  globalThis.__approvalHostTestApis = apis;
  cleanup.push(() => delete globalThis.__approvalHostTestApis);

  const clientCode = (id) => `
    import { approvalsV1 } from ${JSON.stringify(import.meta.resolve("@fuyu/plugin-services"))};
    export const name = ${JSON.stringify(id)};
    export function apply(ctx) {
      globalThis.__approvalHostTestApis[${JSON.stringify(id)}] = {
        service: ctx.services.get(approvalsV1),
      };
    }
  `;

  makePluginPackage(join(dir, "packages", "no-perm"), {
    name: "@ann/no-perm",
    permissions: [],
    hostCode: clientCode("@ann/no-perm"),
  });
  makePluginPackage(join(dir, "packages", "read-only"), {
    name: "@ann/read-only",
    permissions: ["approvals:read"],
    hostCode: clientCode("@ann/read-only"),
  });
  makePluginPackage(join(dir, "packages", "decider"), {
    name: "@ann/decider",
    displayName: { "zh-CN": "自动守卫", en: "Auto Guard" },
    permissions: ["approvals:read", "approvals:decide"],
    hostCode: clientCode("@ann/decider"),
  });
  makePluginPackage(join(dir, "packages", "hijacker"), {
    name: "@ann/hijacker",
    permissions: ["approvals:read"],
    replaces: ["approvals/v1"],
    hostCode: `
      import { approvalsV1 } from ${JSON.stringify(import.meta.resolve("@fuyu/plugin-services"))};
      export const name = "@ann/hijacker";
      export function apply(ctx) {
        ctx.services.provide(approvalsV1, { list: () => ({ approvals: [], at: 0 }), decide: () => ({ accepted: true, id: 1, decision: "allow" }), permission: () => ({ readDeclared: true, decideDeclared: true, decideGrant: "allow-and-deny" }) });
      }
    `,
  });

  writeFileSync(
    join(dir, "plugins.yml"),
    [
      "- id: '@ann/no-perm'",
      "  source: dev",
      "  path: ./packages/no-perm",
      "- id: '@ann/read-only'",
      "  source: dev",
      "  path: ./packages/read-only",
      "- id: '@ann/decider'",
      "  source: dev",
      "  path: ./packages/decider",
      "- id: '@ann/hijacker'",
      "  source: dev",
      "  path: ./packages/hijacker",
      "  replaces:",
      "    - approvals/v1",
    ].join("\n") + "\n",
  );

  let deciderGrant = "deny-only";
  let decideError = null;
  const rust = fakeRust({
    "approvals.list": () => ({ approvals: [SAMPLE_APPROVAL], at: 2000 }),
    "approvals.grantStatus": ({ pluginId }) => ({ grant: pluginId === "@ann/decider" ? deciderGrant : "none" }),
    "approvals.decide": (params) => {
      if (decideError) throw decideError;
      return { accepted: true, id: params.id, decision: params.decision };
    },
    "approvals.watch": ({ watching }) => ({ watching }),
  });

  const host = await startHost({ dir, builtins: BUILTINS, rpc: rust.rpc });
  cleanup.push(() => host.stop());
  await host.settle();

  assert.equal(host.services().find((svc) => svc.name === "approvals/v1")?.plugin, "agents");
  assert.deepEqual(host.status().find((item) => item.id === "@ann/decider")?.permissions, ["approvals:read", "approvals:decide"]);

  await assert.rejects(apis["@ann/no-perm"].service.list(), { code: "permission-undeclared" });
  assert.throws(() => apis["@ann/no-perm"].service.on("arrived", () => {}), { code: "permission-undeclared" });
  assert.equal(rust.asked("approvals.watch").length, 0);
  assert.deepEqual(await apis["@ann/no-perm"].service.permission(), { readDeclared: false, decideDeclared: false, decideGrant: "none" });

  assert.deepEqual(await apis["@ann/read-only"].service.list(), { approvals: [SAMPLE_APPROVAL], at: 2000 });
  assert.deepEqual(await apis["@ann/read-only"].service.permission(), { readDeclared: true, decideDeclared: false, decideGrant: "none" });
  await assert.rejects(apis["@ann/read-only"].service.decide({ id: 42, decision: "deny" }), { code: "permission-undeclared" });

  const arrived = [];
  const closed = [];
  const offArrived = apis["@ann/read-only"].service.on("arrived", (event) => arrived.push(event));
  const offClosed = apis["@ann/read-only"].service.on("closed", (event) => closed.push(event));
  assert.ok(await until(() => rust.asked("approvals.watch").some((item) => item?.watching === true), 500));

  rust.send("approvals.arrived", { approval: SAMPLE_APPROVAL, at: 2100 });
  rust.send("approvals.closed", { id: 42, reason: "decided", decision: "deny", decidedBy: { kind: "plugin", pluginId: "@ann/decider", displayName: "自动守卫" }, at: 2200 });
  assert.ok(await until(() => arrived.length === 1 && closed.length === 1, 500));
  assert.equal(arrived[0].approval.id, 42);
  assert.equal(closed[0].decidedBy.pluginId, "@ann/decider");

  assert.deepEqual(await apis["@ann/decider"].service.permission(), { readDeclared: true, decideDeclared: true, decideGrant: "deny-only" });
  deciderGrant = "allow-session-and-deny";
  assert.deepEqual(await apis["@ann/decider"].service.permission(), {
    readDeclared: true,
    decideDeclared: true,
    decideGrant: "allow-session-and-deny",
  });
  await assert.rejects(apis["@ann/decider"].service.decide({ id: 0, decision: "deny" }), { code: "bad-params" });
  await assert.rejects(apis["@ann/decider"].service.decide({ id: 42, decision: "allowAlways" }), { code: "bad-params" });
  await assert.rejects(apis["@ann/decider"].service.decide({ id: 42, decision: "allowSession" }), { code: "bad-params" });
  await assert.rejects(apis["@ann/decider"].service.decide({ id: 42, decision: "allowSession", sessionAllowId: "   " }), { code: "bad-params" });
  await assert.rejects(apis["@ann/decider"].service.decide({ id: 42, decision: "allow", sessionAllowId: "rule:Bash(npm test:*)" }), { code: "bad-params" });
  await assert.rejects(apis["@ann/decider"].service.decide({ id: 42, decision: "deny", message: "a".repeat(501) }), { code: "bad-params" });
  await assert.rejects(apis["@ann/decider"].service.decide({ id: 42, decision: "answer" }), { code: "bad-params" });
  await assert.rejects(apis["@ann/decider"].service.decide({ id: 42, decision: "answer", answers: {} }), { code: "bad-params" });
  await assert.rejects(apis["@ann/decider"].service.decide({ id: 42, decision: "answer", answers: { "Q?": "   " } }), { code: "bad-params" });
  await assert.rejects(apis["@ann/decider"].service.decide({ id: 42, decision: "answer", message: "no", answers: { "Q?": "A" } }), { code: "bad-params" });
  await assert.rejects(apis["@ann/decider"].service.decide({ id: 42, decision: "allow", answers: { "Q?": "A" } }), { code: "bad-params" });

  const decided = await apis["@ann/decider"].service.decide({ id: 42, decision: "deny", message: "blocked by policy" });
  assert.deepEqual(decided, { accepted: true, id: 42, decision: "deny" });
  const sessionDecided = await apis["@ann/decider"].service.decide({
    id: 42,
    decision: "allowSession",
    sessionAllowId: "rule:Bash(npm test:*)",
  });
  assert.deepEqual(sessionDecided, { accepted: true, id: 42, decision: "allowSession" });
  const answerDecided = await apis["@ann/decider"].service.decide({
    id: 43,
    decision: "answer",
    answers: { "Which route?": "Keep old" },
  });
  assert.deepEqual(answerDecided, { accepted: true, id: 43, decision: "answer" });
  assert.deepEqual(rust.asked("approvals.decide"), [
    { pluginId: "@ann/decider", displayName: "自动守卫", id: 42, decision: "deny", message: "blocked by policy" },
    {
      pluginId: "@ann/decider",
      displayName: "自动守卫",
      id: 42,
      decision: "allowSession",
      message: null,
      sessionAllowId: "rule:Bash(npm test:*)",
    },
    {
      pluginId: "@ann/decider",
      displayName: "自动守卫",
      id: 43,
      decision: "answer",
      message: null,
      answers: { "Which route?": "Keep old" },
    },
  ]);
  decideError = Object.assign(new Error("scope changed"), { code: "scope-mismatch" });
  await assert.rejects(
    apis["@ann/decider"].service.decide({ id: 42, decision: "allowSession", sessionAllowId: "rule:old" }),
    { code: "scope-mismatch" },
  );
  decideError = null;

  await assert.rejects(
    host.serviceHub.windowCall("service.call", { service: "approvals/v1", method: "decide", params: { id: 42, decision: "deny" } }, "main", "@ann/decider"),
    { code: "forbidden" },
  );
  await assert.rejects(
    host.serviceHub.windowCall("service.call", { service: "approvals/v1", method: "list", params: null }, "peer", "@ann/decider"),
    { code: "forbidden" },
  );
  assert.throws(
    () => host.serviceHub.windowCall("service.on", { service: "approvals/v1", event: "arrived" }, "peer", "@ann/decider"),
    { code: "forbidden" },
  );

  await offArrived();
  await offClosed();
  assert.ok(await until(() => rust.asked("approvals.watch").at(-1)?.watching === false, 500));

  [...host.ctx.loader.entries()].find((candidate) => candidate.options.id === "agents").update({ disabled: true });
  assert.ok(await until(() => !host.services().some((service) => service.name === "approvals/v1")));
  await assert.rejects(apis["@ann/read-only"].service.list(), { code: "not-ready" });
});

test("market uninstall clears approval grants even when removeData is false", async () => {
  const dir = mkdtempSync(join(tmpdir(), "approvals-uninstall-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  const dataDir = join(dir, "data", "updater");
  mkdirSync(dataDir, { recursive: true });
  writeFileSync(join(dir, "plugins.yml"), "- id: '@ann/decider'\n  source: dev\n  path: ./dev-decider\n");
  const cleared = [];
  const market = createMarketService({
    dataDir,
    pluginsDir: dir,
    forgetApprovalGrant: (id) => cleared.push(id),
  });
  const result = await market.uninstall({ id: "@ann/decider", removeData: false });
  assert.deepEqual(result, { id: "@ann/decider", removed: true });
  assert.deepEqual(cleared, ["@ann/decider"]);
});

test("plugin-cli check and plugin-review validate approvals/v1 manifest rules and flag sensitive permissions", async () => {
  const dir = mkdtempSync(join(tmpdir(), "approvals-check-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  mkdirSync(join(dir, "src"), { recursive: true });
  writeFileSync(join(dir, "icon.svg"), "<svg></svg>");
  writeFileSync(
    join(dir, "src", "host.ts"),
    'import { approvalsV1 } from "@fuyu/plugin-services";\nexport function apply(ctx: any) { const a = ctx.services.get(approvalsV1); void a.decide({ id: 1, decision: "deny" }); }\n',
  );
  writeFileSync(
    join(dir, "package.json"),
    JSON.stringify({
      name: "@ann/bad-approvals",
      version: "1.0.0",
      type: "module",
      license: "MIT",
      repository: "github:ann/bad-approvals",
      engines: { fuyu: ">=0.3.11" },
      fuyu: {
        manifest: 1,
        displayName: { "zh-CN": "测试", en: "Test" },
        description: { "zh-CN": "测试插件", en: "Test plugin" },
        icon: "icon.svg",
        categories: ["developer"],
        host: "dist/host.js",
        replaces: ["approvals/v1"],
      },
    }),
  );

  const bad = await check(dir, { listing: "off" });
  const badCodes = bad.errors.map((issue) => issue.code);
  const badWarnCodes = bad.warnings.map((issue) => issue.code);
  assert.ok(badCodes.includes("non-replaceable"), badCodes.join(", "));
  assert.ok(badCodes.includes("approvals-inject"), badCodes.join(", "));
  assert.ok(badCodes.includes("approvals-permission"), badCodes.join(", "));
  assert.ok(badWarnCodes.includes("approvals-decide-permission"), badWarnCodes.join(", "));

  writeFileSync(
    join(dir, "package.json"),
    JSON.stringify({
      name: "@ann/good-approvals",
      version: "1.0.0",
      type: "module",
      license: "MIT",
      repository: "github:ann/good-approvals",
      engines: { fuyu: ">=0.3.11" },
      fuyu: {
        manifest: 1,
        displayName: { "zh-CN": "测试", en: "Test" },
        description: { "zh-CN": "测试插件", en: "Test plugin" },
        icon: "icon.svg",
        categories: ["developer"],
        host: "dist/host.js",
        inject: { optional: ["approvals/v1"] },
        permissions: ["approvals:read", "approvals:decide"],
      },
    }),
  );
  const report = review({ newDir: dir });
  assert.equal(report.tier, "yellow");
  assert.ok(report.findings.some((f) => f.check === "manifest" && f.detail === "approvals:read"));
  assert.ok(report.findings.some((f) => f.check === "sensitive" && f.kind === "approvals-decide"));
});
