import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join, win32 } from "node:path";
import { after, test } from "node:test";
import { mcpClientV1 } from "@fuyu/plugin-services";
import { parseSse } from "../../../src/desktop/ui/features/ai-services/host/mcp/http.mjs";
import { CHANGED_EVENT, provideMcpClientService } from "../../../src/desktop/ui/features/ai-services/host/mcp/service.mjs";
import { resolveCommand } from "../../../src/desktop/ui/features/ai-services/host/mcp/stdio.mjs";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

const FAKE_SERVER = `
import { createInterface } from "node:readline";
const send = (message) => process.stdout.write(JSON.stringify({ jsonrpc: "2.0", ...message }) + "\\n");
createInterface({ input: process.stdin }).on("line", async (line) => {
  const message = JSON.parse(line);
  if (message.method === "initialize") return send({ id: message.id, result: { protocolVersion: message.params.protocolVersion, capabilities: { tools: {} }, serverInfo: { name: "fake", version: "1" } } });
  if (message.method === "tools/list") return send({ id: message.id, result: { tools: [{ name: "echo", description: "says it back", inputSchema: { type: "object" } }, { name: "slow", inputSchema: { type: "object" } }] } });
  if (message.method !== "tools/call") return;
  const { name, arguments: args, _meta } = message.params;
  if (name === "echo") return send({ id: message.id, result: { content: [{ type: "text", text: args.text + ":" + (process.env.FAKE_TOKEN ?? "none") }] } });
  if (name === "slow") {
    for (let step = 1; step <= 3; step += 1) send({ method: "notifications/progress", params: { progressToken: _meta.progressToken, progress: step, total: 3 } });
    return send({ id: message.id, result: { content: [{ type: "text", text: "done" }] } });
  }
  send({ id: message.id, result: { content: [{ type: "text", text: "no such tool" }], isError: true } });
});
`;

function fakeServerFile() {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-mcp-fake-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  const file = join(dir, "server.mjs");
  writeFileSync(file, FAKE_SERVER);
  return file;
}

function entry(id, { permissions = [], restricted = false } = {}) {
  return { options: { id, [SOURCE]: { source: "market", declared: { permissions } }, ...(restricted ? { [TIER]: "restricted" } : {}) } };
}

function fakeCtx({ servers, specs }) {
  const calls = [];
  const listeners = new Map();
  const emitted = [];
  let impl = null;
  const effects = [];
  const entries = [entry("@a/none"), entry("@a/agent", { permissions: ["mcp:client"] }), entry("@a/other", { permissions: ["mcp:client"] }), entry("@a/hand", { permissions: ["mcp:client"], restricted: true })];
  const rust = {
    "mcpClient.servers": ({ pluginId }) => ({ servers: servers[pluginId] ?? [] }),
    "mcpClient.connect": ({ pluginId, server }) => {
      if (!(servers[pluginId] ?? []).some((item) => item.id === server)) throw Object.assign(new Error("no"), { code: "not-granted" });
      return specs[server];
    },
    "mcpClient.record": () => ({ recorded: true }),
  };
  const ctx = {
    loader: { entries: () => entries },
    rust: {
      call: async (method, params) => {
        calls.push({ method, params });
        return rust[method](params);
      },
      on: (event, listener) => listeners.set(event, listener),
    },
    services: { provide: (_definition, provided) => ((impl = provided), { emit: (event, data) => emitted.push({ event, data }) }) },
    effect: (make) => effects.push(make()),
  };
  provideMcpClientService(ctx);
  cleanup.push(async () => {
    for (const stop of effects) stop?.();
  });
  return { impl, calls, listeners, emitted };
}

test("mcp.client/v1 declares call with window progress and is refused to plugins that did not declare mcp:client or are restricted", async () => {
  assert.equal(mcpClientV1.methods.call.progress, true);
  const { impl } = fakeCtx({ servers: {}, specs: {} });
  await assert.rejects(impl.servers({}, { plugin: "@a/none" }), { code: "permission-undeclared" });
  await assert.rejects(impl.servers({}, { plugin: "@a/hand" }), { code: "forbidden" });
  await assert.rejects(impl.call({ server: "x", tool: "y" }, { plugin: "@a/agent", window: "peer" }), { code: "forbidden" });
  await assert.rejects(impl.servers({}, { window: "settings" }), { code: "forbidden" });
  await assert.rejects(impl.call({ server: "x" }, { plugin: "@a/agent" }), { code: "bad-params" });
});

test("a stdio server lists tools, answers calls, streams progress and records each call without its arguments", async () => {
  const file = fakeServerFile();
  const spec = { id: "fake", name: "Fake", transport: "stdio", command: process.execPath, args: [file], cwd: null, env: { FAKE_TOKEN: "s3cret" }, url: null, headers: {}, path: null };
  const { impl, calls, listeners, emitted } = fakeCtx({ servers: { "@a/agent": [{ id: "fake", name: "Fake", transport: "stdio" }] }, specs: { fake: spec } });

  assert.deepEqual(await impl.servers({}, { plugin: "@a/other" }), { servers: [] });
  const listed = await impl.servers({}, { plugin: "@a/agent" });
  assert.deepEqual(
    listed.servers[0].tools.map((tool) => tool.name),
    ["echo", "slow"],
  );

  const echoed = await impl.call({ server: "fake", tool: "echo", arguments: { text: "hi" } }, { plugin: "@a/agent", window: "island", progress: () => undefined });
  assert.deepEqual(echoed, { content: [{ type: "text", text: "hi:s3cret" }] });

  const seen = [];
  const slow = await impl.call({ server: "fake", tool: "slow" }, { plugin: "@a/agent", progress: (chunk) => seen.push(chunk) });
  assert.deepEqual(slow.content, [{ type: "text", text: "done" }]);
  assert.deepEqual(seen, [
    { progress: 1, total: 3 },
    { progress: 2, total: 3 },
    { progress: 3, total: 3 },
  ]);

  assert.equal((await impl.call({ server: "fake", tool: "missing" }, { plugin: "@a/agent" })).isError, true);
  await assert.rejects(impl.call({ server: "fake", tool: "echo", arguments: { text: "x" } }, { plugin: "@a/other" }), { code: "not-granted" });

  const records = calls.filter((call) => call.method === "mcpClient.record").map((call) => call.params);
  assert.deepEqual(records, [
    { pluginId: "@a/agent", server: "fake", tool: "echo", outcome: "succeeded" },
    { pluginId: "@a/agent", server: "fake", tool: "slow", outcome: "succeeded" },
    { pluginId: "@a/agent", server: "fake", tool: "missing", outcome: "toolError" },
    { pluginId: "@a/other", server: "fake", tool: "echo", outcome: "denied" },
  ]);
  assert.equal(calls.filter((call) => call.method === "mcpClient.connect").length, 1);

  listeners.get(CHANGED_EVENT)();
  assert.deepEqual(emitted, [{ event: "changed", data: {} }]);
  await impl.call({ server: "fake", tool: "echo", arguments: { text: "again" } }, { plugin: "@a/agent" });
  assert.equal(calls.filter((call) => call.method === "mcpClient.connect").length, 2, "a settings change closes the connection, so the next call opens a new one");
});

test("a Streamable HTTP server gets the stored headers and the session id, and its SSE answer streams progress", async () => {
  const seen = { auth: [], sessions: [], deleted: 0 };
  const server = createServer(async (request, response) => {
    if (request.method === "DELETE") {
      seen.deleted += 1;
      return response.writeHead(200).end();
    }
    let body = "";
    for await (const chunk of request) body += chunk;
    const message = JSON.parse(body);
    seen.auth.push(request.headers.authorization);
    seen.sessions.push(request.headers["mcp-session-id"] ?? null);
    if (message.method === "initialize") {
      response.writeHead(200, { "content-type": "application/json", "mcp-session-id": "sess-1" });
      return response.end(JSON.stringify({ jsonrpc: "2.0", id: message.id, result: { protocolVersion: "2025-06-18", capabilities: {} } }));
    }
    if (message.id === undefined) return response.writeHead(202).end();
    if (message.method === "tools/list") {
      response.writeHead(200, { "content-type": "application/json" });
      return response.end(JSON.stringify({ jsonrpc: "2.0", id: message.id, result: { tools: [{ name: "search", inputSchema: { type: "object" } }] } }));
    }
    response.writeHead(200, { "content-type": "text/event-stream" });
    const token = message.params._meta.progressToken;
    response.write(`event: message\ndata: ${JSON.stringify({ jsonrpc: "2.0", method: "notifications/progress", params: { progressToken: token, progress: 50, total: 100, message: "half" } })}\n\n`);
    response.end(`data: ${JSON.stringify({ jsonrpc: "2.0", id: message.id, result: { content: [{ type: "text", text: `found ${message.params.arguments.q}` }] } })}\n\n`);
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  cleanup.push(() => new Promise((resolve) => server.close(resolve)));
  const url = `http://127.0.0.1:${server.address().port}/mcp`;
  const spec = { id: "web", name: "Web", transport: "http", command: null, args: [], cwd: null, env: {}, url, headers: { Authorization: "Bearer t0k" }, path: null };
  const { impl, listeners } = fakeCtx({ servers: { "@a/agent": [{ id: "web", name: "Web", transport: "http" }] }, specs: { web: spec } });

  const progress = [];
  const result = await impl.call({ server: "web", tool: "search", arguments: { q: "mcp" } }, { plugin: "@a/agent", progress: (chunk) => progress.push(chunk) });
  assert.deepEqual(result, { content: [{ type: "text", text: "found mcp" }] });
  assert.deepEqual(progress, [{ progress: 50, total: 100, message: "half" }]);
  assert.deepEqual((await impl.servers({}, { plugin: "@a/agent" })).servers[0].tools.map((tool) => tool.name), ["search"]);
  assert.ok(seen.auth.every((value) => value === "Bearer t0k"));
  assert.deepEqual(seen.sessions.slice(0, 2), [null, "sess-1"]);
  assert.ok(seen.sessions.slice(1).every((value) => value === "sess-1"));

  listeners.get(CHANGED_EVENT)();
  const deadline = Date.now() + 3000;
  while (seen.deleted === 0 && Date.now() < deadline) await new Promise((resolve) => setTimeout(resolve, 20));
  assert.equal(seen.deleted, 1, "closing the connection ends the HTTP session");
});

test("a server that cannot start is reported per server in servers() instead of failing the whole list", async () => {
  const spec = { id: "gone", name: "Gone", transport: "stdio", command: join(tmpdir(), "no-such-mcp-server-binary"), args: [], cwd: null, env: {}, url: null, headers: {}, path: null };
  const { impl } = fakeCtx({ servers: { "@a/agent": [{ id: "gone", name: "Gone", transport: "stdio" }] }, specs: { gone: spec } });
  const listed = await impl.servers({}, { plugin: "@a/agent" });
  assert.deepEqual(listed.servers[0].tools, []);
  assert.equal(listed.servers[0].error.code, "connect-failed");
  assert.deepEqual(await impl.servers({ tools: false }, { plugin: "@a/agent" }), { servers: [{ id: "gone", name: "Gone", transport: "stdio", tools: [] }] });
});

test("SSE parsing joins multi-line data, skips comments and handles CRLF split across chunks", () => {
  const events = [];
  const feed = parseSse((event) => events.push(event));
  feed(": keep-alive\r\nevent: message\r\ndata: {\"a\":\r");
  feed("\ndata: 1}\r\n\r\ndata: tail");
  feed("", true);
  assert.deepEqual(events, [
    { event: "message", data: '{"a":\n1}' },
    { event: "message", data: "tail" },
  ]);
});

test("on Windows a bare npx resolves to npx.cmd and runs through cmd.exe with quoted arguments", () => {
  const env = { PATH: "C:\\node;C:\\other", PATHEXT: ".EXE;.CMD", ComSpec: "C:\\Windows\\system32\\cmd.exe" };
  const exists = (path) => path === win32.join("C:\\node", "npx.cmd");
  const resolved = resolveCommand("npx", ["-y", "@scope/server", "a b"], { platform: "win32", env, exists });
  assert.equal(resolved.file, "C:\\Windows\\system32\\cmd.exe");
  assert.equal(resolved.verbatim, true);
  assert.deepEqual(resolved.args.slice(0, 3), ["/d", "/s", "/c"]);
  assert.ok(resolved.args[3].includes('-y @scope/server "a b"'), resolved.args[3]);
  const exe = resolveCommand("uvx", ["tool"], { platform: "win32", env, exists: (path) => path === win32.join("C:\\other", "uvx.EXE") || path === win32.join("C:\\other", "uvx.exe") });
  assert.equal(exe.verbatim, false);
  assert.deepEqual(resolveCommand("npx", ["x"], { platform: "darwin", env: {} }), { file: "npx", args: ["x"], verbatim: false });
});
