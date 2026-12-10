import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { check } from "../../../packages/plugin-cli/src/index.mjs";
import { review } from "../../../packages/plugin-review/src/index.mjs";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { normalizeSubmitParams, toSubmitResult } from "../../../src/desktop/ui/features/agent-status/host/approvalsHost.mjs";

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
  const send = (name, data) => write({ method: "event", params: { name, data } });
  createInterface({ input: fromHost }).on("line", async (line) => {
    const message = JSON.parse(line);
    seen.push(message);
    if (message.id === undefined) return;
    const method = methods[message.method];
    if (!method) return write({ id: message.id, error: { code: "no-method", message: `Rust has no method ${message.method}` } });
    try {
      write({ id: message.id, result: await method(message.params, send) });
    } catch (error) {
      write({ id: message.id, error: { code: error.code ?? "failed", message: error.message } });
    }
  });
  return {
    rpc: connect({ input: toHost, write: (text) => fromHost.write(text) }),
    asked: (method) => seen.filter((message) => message.method === method).map((message) => message.params),
    send,
  };
}

function plugin(root, name, permissions) {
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
        displayName: { "zh-CN": "提交测试", en: "Submit test" },
        description: { "zh-CN": "提交测试", en: "Submit test" },
        icon: "icon.svg",
        categories: ["developer"],
        host: "host.mjs",
        inject: { optional: ["approvals/v1"] },
        permissions,
      },
    }),
  );
  writeFileSync(join(root, "icon.svg"), "<svg></svg>");
  writeFileSync(
    join(root, "host.mjs"),
    `import { approvalsV1 } from ${JSON.stringify(import.meta.resolve("@fuyu/plugin-services"))};
    export const name = ${JSON.stringify(name)};
    export function apply(ctx) { globalThis.__approvalSubmitApis[${JSON.stringify(name)}] = ctx.services.get(approvalsV1); }`,
  );
}

const CALL = { agent: "antigravity", sessionId: "conv-1", cwd: "/repo", toolName: "run_command", toolInput: { command: "rm -rf build" } };

test("approvals/v1 submit needs approvals:submit, runs only in a host part and waits for the island's answer", async () => {
  const dir = mkdtempSync(join(tmpdir(), "approvals-submit-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  const apis = {};
  globalThis.__approvalSubmitApis = apis;
  cleanup.push(() => delete globalThis.__approvalSubmitApis);
  plugin(join(dir, "packages", "reader"), "@ann/reader", ["approvals:read"]);
  plugin(join(dir, "packages", "submitter"), "@ann/submitter", ["approvals:read", "approvals:submit"]);
  writeFileSync(join(dir, "plugins.yml"), ["- id: '@ann/reader'", "  source: dev", "  path: ./packages/reader", "- id: '@ann/submitter'", "  source: dev", "  path: ./packages/submitter"].join("\n") + "\n");

  let next = 0;
  const rust = fakeRust({
    "approvals.watch": ({ watching }) => ({ watching }),
    "approvals.submit": (params, send) => {
      if (params.agent !== "antigravity") throw Object.assign(new Error("no hook of its own only"), { code: "unsupported-agent" });
      next += 1;
      const id = next;
      if (id === 1) setTimeout(() => send("approvals.submitted", { id, pluginId: params.pluginId, decision: "deny", reason: "decided", message: "not now" }), 30);
      else send("approvals.submitted", { id, pluginId: params.pluginId, decision: "ask", reason: "handedBack" });
      return { id };
    },
  });
  const host = await startHost({ dir, builtins: BUILTINS, rpc: rust.rpc });
  cleanup.push(() => host.stop());
  await host.settle();

  await assert.rejects(apis["@ann/reader"].submit(CALL), { code: "permission-undeclared" });
  await assert.rejects(apis["@ann/submitter"].submit({ ...CALL, sessionId: "" }), { code: "bad-params" });
  await assert.rejects(apis["@ann/submitter"].submit({ ...CALL, agent: "claudeCode" }), { code: "unsupported-agent" });

  assert.deepEqual(await apis["@ann/submitter"].submit(CALL), { id: 1, decision: "deny", reason: "decided", message: "not now" });
  assert.deepEqual(await apis["@ann/submitter"].submit(CALL), { id: 2, decision: "ask", reason: "handedBack" });
  assert.deepEqual(rust.asked("approvals.submit")[1], { pluginId: "@ann/submitter", displayName: "提交测试", ...CALL });

  await assert.rejects(
    host.serviceHub.windowCall("service.call", { service: "approvals/v1", method: "submit", params: CALL }, "main", "@ann/submitter"),
    { code: "forbidden" },
  );
});

test("submit params and results are normalized before and after Rust", () => {
  assert.deepEqual(normalizeSubmitParams({ agent: "antigravity", sessionId: "c", toolName: "run_command" }), { agent: "antigravity", sessionId: "c", cwd: null, toolName: "run_command", toolInput: null });
  assert.throws(() => normalizeSubmitParams({ agent: "antigravity", sessionId: "c", toolName: "t", cwd: 3 }), { code: "bad-params" });
  assert.throws(() => normalizeSubmitParams(null), { code: "bad-params" });
  assert.deepEqual(toSubmitResult({ id: 3, decision: "allow", reason: "decided", message: "ignored" }), { id: 3, decision: "allow", reason: "decided" });
  assert.deepEqual(toSubmitResult({ id: 4, decision: "weird", reason: "odd" }), { id: 4, decision: "ask", reason: "timeout" });
});

test("approvals:submit needs approvals:read, is warned by check and flagged by review", async () => {
  const dir = mkdtempSync(join(tmpdir(), "approvals-submit-check-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  const code = 'import { approvalsV1 } from "@fuyu/plugin-services";\nexport function apply(ctx: any) { void ctx.services.get(approvalsV1).submit({}); }\n';
  const write = (permissions) => {
    plugin(dir, "@ann/submitter", permissions);
    mkdirSync(join(dir, "src"), { recursive: true });
    writeFileSync(join(dir, "src", "host.ts"), code);
  };
  write(["approvals:read"]);
  assert.ok((await check(dir, { listing: "off" })).warnings.some((issue) => issue.code === "approvals-submit-permission"));
  write(["approvals:submit"]);
  assert.ok((await check(dir, { listing: "off" })).errors.some((issue) => issue.code === "permission-requires"));
  write(["approvals:read", "approvals:submit"]);
  const report = review({ newDir: dir });
  assert.ok(report.findings.some((finding) => finding.check === "sensitive" && finding.kind === "approvals-submit"));
});
