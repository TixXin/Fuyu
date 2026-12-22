import assert from "node:assert/strict";
import { createServer } from "node:http";
import { mkdtemp, readFile, rm, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { replyHeaders, signedRequest } from "./islandSignature.mjs";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "../../..");
const TEMPLATE_PATH = join(ROOT, "src/desktop/tauri/crates/fuyu-kernel/src/agent_status/hooks/fuyu-dsh-plugin.js");
const OPENCODE_TEMPLATE_PATH = join(ROOT, "src/desktop/tauri/crates/fuyu-kernel/src/agent_status/hooks/fuyu-opencode-plugin.js");
const PI_TEMPLATE_PATH = join(ROOT, "src/desktop/tauri/crates/fuyu-kernel/src/agent_status/hooks/fuyu-pi-extension.js");

function createMockCordisContext() {
  const listeners = new Map();
  let approvalHandler = null;
  let approvalOptions = null;
  const disposers = [];

  const ctx = {
    on(event, fn) {
      const list = listeners.get(event) ?? [];
      list.push(fn);
      listeners.set(event, list);
    },
    inject(deps, callback) {
      if (Array.isArray(deps) && deps.includes("approval")) {
        callback({
          on(event, fn, options) {
            if (event === "approval/request") {
              approvalHandler = fn;
              approvalOptions = options;
            }
          },
        });
      }
    },
    effect(setup) {
      const cleanup = setup();
      if (typeof cleanup === "function") disposers.push(cleanup);
    },
  };

  return {
    ctx,
    emit(event, ...args) {
      for (const fn of listeners.get(event) ?? []) fn(...args);
    },
    get approvalHandler() {
      return approvalHandler;
    },
    get approvalOptions() {
      return approvalOptions;
    },
    async dispose() {
      await Promise.all(disposers.splice(0).map((fn) => fn()));
    },
  };
}

async function eventually(read, predicate, what) {
  const deadline = Date.now() + 2000;
  let lastError = null;
  while (Date.now() < deadline) {
    try {
      const value = await read();
      if (predicate(value)) return value;
    } catch (error) {
      lastError = error;
    }
    await new Promise((resolve) => setTimeout(resolve, 10));
  }
  throw lastError ?? new Error(`timed out waiting for ${what}`);
}

async function closeServer(server) {
  if (!server.listening) return;
  server.closeAllConnections();
  await new Promise((resolve) => server.close(resolve));
}

async function loadGeneratedPlugin(fuyuDir) {
  const template = await readFile(TEMPLATE_PATH, "utf8");
  const code = template.replace("\"__FUYU_DIR__\"", JSON.stringify(fuyuDir));
  const pluginPath = join(fuyuDir, `plugin-${Date.now()}-${Math.random().toString(16).slice(2)}.mjs`);
  await writeFile(pluginPath, code, "utf8");
  return import(pathToFileURL(pluginPath).href);
}

test("fuyu-dsh-plugin handles allow, deny, hand-back, cancellation, and status files", async () => {
  const fuyuDir = await mkdtemp(join(tmpdir(), "fuyu-dsh-plugin-test-"));
  const requests = [];
  const respond = (text) => (req, res, raw) => {
    res.writeHead(200, replyHeaders("secret-token", req, raw, text));
    res.end(text);
  };
  let responder = respond("{}");

  const server = createServer((req, res) => {
    let body = "";
    req.setEncoding("utf8");
    req.on("data", (chunk) => (body += chunk));
    req.on("end", () => {
      requests.push({
        url: req.url,
        signed: signedRequest("secret-token", req, body),
        body: JSON.parse(body),
      });
      responder(req, res, body);
    });
  });

  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const port = server.address().port;
  await writeFile(join(fuyuDir, "agent-approval.json"), JSON.stringify({ port, token: "secret-token" }), "utf8");
  const harness = createMockCordisContext();

  try {
    const plugin = await loadGeneratedPlugin(fuyuDir);
    plugin.apply(harness.ctx);
    assert.equal(harness.approvalOptions?.prepend, true);
    assert.equal(typeof harness.approvalHandler, "function");

    const session = { id: "session-123", header: { id: "session-123", cwd: "/work/demo" } };
    harness.emit("session/event", session, { type: "turn/start" });
    await eventually(
      () => stat(join(fuyuDir, "agent-dsh-running.flag")),
      () => true,
      "running flag",
    );

    harness.emit("session/event", session, {
      type: "tool/call",
      data: { callId: "call-1", name: "shell", arguments: JSON.stringify({ command: "pnpm test" }) },
    });

    responder = respond(JSON.stringify({ outcome: "allowed-once" }));
    let delegated = 0;
    const allowResult = await harness.approvalHandler(
      {
        agent: { session },
        toolName: "shell",
        callId: "call-1",
        reason: "Needs network access",
      },
      async () => {
        delegated += 1;
        return "unavailable";
      },
    );
    assert.equal(allowResult, "allowed-once");
    assert.equal(delegated, 0);
    assert.equal(requests.length, 1);
    assert.equal(requests[0].url, "/dsh/permission");
    assert.ok(requests[0].signed, "the request is signed with the token and does not carry it");
    assert.deepEqual(requests[0].body, {
      session_id: "session-123",
      cwd: "/work/demo",
      tool_name: "shell",
      tool_input: { command: "pnpm test", description: "Needs network access" },
    });

    responder = respond(JSON.stringify({ outcome: "rejected", reason: "Denied in Fuyu" }));
    const denyResult = await harness.approvalHandler(
      { agent: { session }, toolName: "write_file", reason: "Modify config" },
      async () => "unavailable",
    );
    assert.equal(denyResult, "rejected");

    responder = respond("{}");
    const handBackResult = await harness.approvalHandler(
      { agent: { session }, toolName: "shell", reason: "ls -la" },
      async () => {
        delegated += 1;
        return "allowed-once";
      },
    );
    assert.equal(handBackResult, "allowed-once");
    assert.equal(delegated, 1);

    let socketClosed = false;
    let notifyClosed;
    const closedPromise = new Promise((resolve) => {
      notifyClosed = resolve;
    });
    responder = (req, res) => {
      req.socket.on("close", () => {
        socketClosed = true;
        notifyClosed();
      });
      res.flushHeaders();
    };
    const abortController = new AbortController();
    const pendingCancel = harness.approvalHandler(
      { agent: { session }, toolName: "shell", callId: "call-cancel", signal: abortController.signal },
      async () => {
        delegated += 1;
        return "unavailable";
      },
    );
    setTimeout(() => abortController.abort(), 40);
    const cancelledResult = await pendingCancel;
    await closedPromise;
    assert.equal(cancelledResult, "cancelled");
    assert.equal(socketClosed, true);
    assert.equal(delegated, 1);

    harness.emit("session/event", session, { type: "turn/end", data: { reason: { kind: "error" } } });
    const statusJson = await eventually(
      async () => JSON.parse(await readFile(join(fuyuDir, "agent-status.json"), "utf8")),
      (value) => value?.dsh?.phase === "failed",
      "failed status in agent-status.json",
    );
    assert.equal(statusJson.dsh.phase, "failed");
  } finally {
    await harness.dispose();
    await closeServer(server);
    await rm(fuyuDir, { recursive: true, force: true });
  }
});

async function loadTemplateWithDir(templatePath, scratchDir, fuyuDir) {
  const template = await readFile(templatePath, "utf8");
  const code = template.replace("\"__FUYU_DIR__\"", JSON.stringify(fuyuDir));
  const pluginPath = join(scratchDir, `plugin-${Date.now()}-${Math.random().toString(16).slice(2)}.mjs`);
  await writeFile(pluginPath, code, "utf8");
  return import(pathToFileURL(pluginPath).href);
}

test("external JS plugins stay silent and never recreate a deleted FUYU_DIR", async () => {
  const scratchDir = await mkdtemp(join(tmpdir(), "fuyu-js-plugins-missing-dir-"));
  const missingFuyuDir = join(scratchDir, "deleted-fuyu-home");

  try {
    const dshPlugin = await loadTemplateWithDir(TEMPLATE_PATH, scratchDir, missingFuyuDir);
    const dshHarness = createMockCordisContext();
    dshPlugin.apply(dshHarness.ctx);
    const session = { id: "s-1", header: { id: "s-1", cwd: "/work" } };
    dshHarness.emit("session/event", session, { type: "turn/start" });
    dshHarness.emit("session/event", session, { type: "turn/end", data: { reason: "completed" } });
    const dshApproval = await dshHarness.approvalHandler(
      { agent: { session }, toolName: "shell", callId: "c-1" },
      async () => "delegated-ok",
    );
    assert.equal(dshApproval, "delegated-ok");
    await dshHarness.dispose();

    const opencodeModule = await loadTemplateWithDir(OPENCODE_TEMPLATE_PATH, scratchDir, missingFuyuDir);
    const opencodeHooks = await opencodeModule.default.server({ client: {}, directory: "/work" });
    await opencodeHooks.event({
      event: {
        type: "permission.asked",
        properties: { id: "perm-1", sessionID: "sess-1", permission: "bash", patterns: ["ls"] },
      },
    });
    await opencodeHooks.event({
      event: { type: "session.deleted", properties: { sessionID: "sess-1" } },
    });

    const piModule = await loadTemplateWithDir(PI_TEMPLATE_PATH, scratchDir, missingFuyuDir);
    const piHandlers = new Map();
    piModule.default({
      on(event, fn) {
        piHandlers.set(event, fn);
      },
    });
    const piCtx = { cwd: "/work", sessionManager: { getSessionId: () => "pi-session-1" } };
    await piHandlers.get("session_start")?.({ reason: "startup" }, piCtx);
    await piHandlers.get("agent_start")?.({}, piCtx);
    await piHandlers.get("tool_call")?.({ toolCallId: "tc-1", toolName: "bash", input: {} }, piCtx);
    await piHandlers.get("agent_end")?.({}, piCtx);
    await piHandlers.get("session_shutdown")?.({ reason: "quit" }, piCtx);

    await assert.rejects(() => stat(missingFuyuDir), { code: "ENOENT" });
  } finally {
    await rm(scratchDir, { recursive: true, force: true });
  }
});

test("fuyu-dsh-plugin skips a refusing or dead release endpoint and asks the development build's lane file", async () => {
  const fuyuDir = await mkdtemp(join(tmpdir(), "fuyu-dsh-plugin-lane-"));
  const hits = { release: 0, lane: 0 };
  const listen = (name, status, body, token = name) =>
    new Promise((resolve) => {
      const server = createServer((req, res) => {
        hits[name] += 1;
        let raw = "";
        req.setEncoding("utf8");
        req.on("data", (chunk) => (raw += chunk));
        req.on("end", () => {
          res.writeHead(status, token ? replyHeaders(token, req, raw, body) : { "Content-Type": "application/json" });
          res.end(body);
        });
      });
      server.listen(0, "127.0.0.1", () => resolve(server));
    });
  const release = await listen("release", 401, JSON.stringify({ outcome: "rejected" }));
  const lane = await listen("lane", 200, JSON.stringify({ outcome: "allowed-once" }));
  await writeFile(join(fuyuDir, "agent-approval.json"), JSON.stringify({ port: release.address().port, token: "release" }), "utf8");
  await writeFile(join(fuyuDir, "agent-approval.lane-1.json"), JSON.stringify({ port: lane.address().port, token: "lane", pid: 1 }), "utf8");
  const harness = createMockCordisContext();

  try {
    const plugin = await loadGeneratedPlugin(fuyuDir);
    plugin.apply(harness.ctx);
    const session = { id: "session-lane", header: { id: "session-lane", cwd: "/work" } };
    const ask = () => harness.approvalHandler({ agent: { session }, toolName: "shell", reason: "ls" }, async () => "handed-back");

    assert.equal(await ask(), "allowed-once", "a 401 from the release is not its rejection");
    assert.deepEqual(hits, { release: 1, lane: 1 });

    await closeServer(release);
    assert.equal(await ask(), "allowed-once", "with the release closed the lane answers");
    assert.equal(hits.lane, 2);

    await closeServer(lane);
    assert.equal(await ask(), "handed-back", "with no island the agent keeps its own prompt");
  } finally {
    await harness.dispose();
    await closeServer(release);
    await closeServer(lane);
    await rm(fuyuDir, { recursive: true, force: true });
  }
});

test("fuyu-dsh-plugin does not believe an answer that lacks the island's signature", async () => {
  const fuyuDir = await mkdtemp(join(tmpdir(), "fuyu-dsh-plugin-forged-"));
  const hits = { forged: 0, island: 0 };
  const listen = (name, token, body) =>
    new Promise((resolve) => {
      const server = createServer((req, res) => {
        hits[name] += 1;
        let raw = "";
        req.setEncoding("utf8");
        req.on("data", (chunk) => (raw += chunk));
        req.on("end", () => {
          res.writeHead(200, token ? replyHeaders(token, req, raw, body) : { "Content-Type": "application/json" });
          res.end(body);
        });
      });
      server.listen(0, "127.0.0.1", () => resolve(server));
    });
  const forged = await listen("forged", null, JSON.stringify({ outcome: "allowed-once" }));
  const island = await listen("island", "lane", JSON.stringify({ outcome: "rejected", reason: "No" }));
  await writeFile(join(fuyuDir, "agent-approval.json"), JSON.stringify({ port: forged.address().port, token: "release" }), "utf8");
  const harness = createMockCordisContext();

  try {
    const plugin = await loadGeneratedPlugin(fuyuDir);
    plugin.apply(harness.ctx);
    const session = { id: "session-forged", header: { id: "session-forged", cwd: "/work" } };
    const ask = () => harness.approvalHandler({ agent: { session }, toolName: "shell", reason: "ls" }, async () => "handed-back");

    assert.equal(await ask(), "handed-back", "an unsigned allow is not an answer");
    assert.equal(hits.forged, 1);

    await writeFile(join(fuyuDir, "agent-approval.lane-1.json"), JSON.stringify({ port: island.address().port, token: "lane", pid: 1 }), "utf8");
    assert.equal(await ask(), "rejected", "after an unsigned reply the next island decides");
    assert.deepEqual(hits, { forged: 2, island: 1 });
  } finally {
    await harness.dispose();
    await closeServer(forged);
    await closeServer(island);
    await rm(fuyuDir, { recursive: true, force: true });
  }
});

test("fuyu-dsh-plugin dispose drains queued status writes before the temp directory is removed", async () => {
  for (let i = 0; i < 15; i += 1) {
    const fuyuDir = await mkdtemp(join(tmpdir(), "fuyu-dsh-plugin-drain-"));
    const harness = createMockCordisContext();
    try {
      const plugin = await loadGeneratedPlugin(fuyuDir);
      plugin.apply(harness.ctx);
      const session = { id: `drain-${i}`, header: { id: `drain-${i}`, cwd: "/work/demo" } };
      harness.emit("session/event", session, { type: "turn/start" });
      harness.emit("session/event", session, { type: "tool/call", data: { callId: `c-${i}`, name: "shell", arguments: "{}" } });
      harness.emit("session/event", session, { type: "turn/end", data: { reason: "completed" } });
    } finally {
      await harness.dispose();
      await rm(fuyuDir, { recursive: true, force: true });
    }
  }
});
