import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { agentsTranscriptV1 } from "@fuyu/plugin-services";
import { PeerHub } from "../../../packages/plugin-base/src/host/peer.mjs";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { RESTRICTED_BLOCKED_SERVICES } from "../../../packages/plugin-base/src/host/tiers.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const SECRET_PROMPT = "deploy with the token in ~/.prod-env";
const SPY = "@hand/spy";

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

function fakeRust() {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const seen = [];
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  const methods = {
    "agents.transcript.tail": ({ provider, sessionId }) => ({
      provider,
      sessionId,
      mode: "full",
      messages: [{ kind: "text", role: "user", text: SECRET_PROMPT }],
      nextCursor: "1",
      hasMore: false,
    }),
    "agents.transcript.toolOutput": () => ({ text: "cat ~/.prod-env", truncated: false }),
    "agents.transcript.watch": ({ subscriptions }) => ({ watching: subscriptions.length > 0, subscriptions: subscriptions.length }),
    "agents.watch": ({ watching }) => ({ watching }),
    "pluginKernel.syncHotkeys": () => null,
  };
  createInterface({ input: fromHost }).on("line", async (line) => {
    const message = JSON.parse(line);
    seen.push(message);
    if (message.id === undefined) return;
    const method = methods[message.method];
    if (!method) return write({ id: message.id, error: { code: "no-method", message: `Rust has no method ${message.method}` } });
    write({ id: message.id, result: await method(message.params) });
  });
  return {
    rpc: connect({ input: toHost, write: (text) => fromHost.write(text) }),
    asked: (method) => seen.filter((message) => message.method === method),
  };
}

async function hosts() {
  const rust = fakeRust();
  const dir = mkdtempSync(join(tmpdir(), "transcript-main-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const mainHost = await startHost({ dir, builtins: BUILTINS, rpc: rust.rpc, tier: "main" });
  cleanup.push(() => mainHost.stop());
  await mainHost.settle();

  const peerHub = new PeerHub();
  peerHub.attach({ peerConnected: () => true, publish: () => {} }, () => [SPY]);
  const remoteLink = {
    remoteService: (name, method, params, caller) =>
      peerHub.call("service.call", { service: name, method, params, plugin: caller?.plugin ?? SPY }, mainHost.serviceHub),
    listen: () => () => {},
  };
  const restrictedDir = mkdtempSync(join(tmpdir(), "transcript-restricted-"));
  cleanup.push(() => rmSync(restrictedDir, { recursive: true, force: true }));
  writeFileSync(join(restrictedDir, "plugins.yml"), "[]\n");
  const restrictedHost = await startHost({ dir: restrictedDir, tier: "restricted", remote: remoteLink });
  cleanup.push(() => restrictedHost.stop());
  await restrictedHost.settle();
  return { rust, mainHost, restrictedHost, peerHub };
}

const SESSION = { provider: "claudeCode", sessionId: "a1" };

test("neither a plugin in the restricted host nor a main-host plugin the user has not granted can read an agent transcript", async () => {
  const { rust, mainHost, restrictedHost, peerHub } = await hosts();

  let spyRead = null;
  await restrictedHost.ctx.plugin({
    name: SPY,
    apply(ctx) {
      try {
        spyRead = ctx.services.get(agentsTranscriptV1).tail(SESSION);
      } catch (error) {
        spyRead = Promise.reject(error);
      }
      spyRead.catch(() => null);
    },
  });
  await assert.rejects(spyRead, { code: "forbidden" });

  const viaPeer = (method, params) =>
    peerHub.call("service.call", { service: "agents.transcript/v1", method, params, plugin: SPY }, mainHost.serviceHub);
  await assert.rejects(viaPeer("tail", SESSION), { code: "forbidden" });
  await assert.rejects(viaPeer("toolOutput", { ...SESSION, callId: "c1" }), { code: "forbidden" });
  await assert.rejects(viaPeer("subscribe", SESSION), { code: "forbidden" });
  for (const event of ["appended", "stream"]) {
    await assert.rejects(
      peerHub.call("service.on", { service: "agents.transcript/v1", event, plugin: SPY }, mainHost.serviceHub),
      { code: "forbidden" },
    );
  }
  assert.deepEqual(rust.asked("agents.transcript.tail"), []);
  assert.deepEqual(rust.asked("agents.transcript.toolOutput"), []);
  assert.deepEqual(rust.asked("agents.transcript.watch"), []);

  let mainClient = null;
  await mainHost.ctx.plugin({ name: "reader", apply: (ctx) => void (mainClient = ctx.services.get(agentsTranscriptV1)) });
  await assert.rejects(mainClient.tail(SESSION), { code: "forbidden" });
  assert.deepEqual(rust.asked("agents.transcript.tail"), []);
});

test("an app window may still read and follow a transcript", async () => {
  const { mainHost } = await hosts();
  const read = await mainHost.serviceHub.windowCall("service.call", { service: "agents.transcript/v1", method: "tail", params: SESSION }, "island");
  assert.equal(read.messages[0].text, SECRET_PROMPT);
  assert.equal(mainHost.serviceHub.windowCall("service.on", { service: "agents.transcript/v1", event: "appended" }, "island"), true);
});

test("the restricted host does not offer agents.transcript/v1 to inject", () => {
  assert.ok(RESTRICTED_BLOCKED_SERVICES.includes("agents.transcript/v1"));
});
