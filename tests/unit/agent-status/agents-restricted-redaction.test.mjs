import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { agentsV1 } from "@fuyu/plugin-services";
import { PeerHub } from "../../../packages/plugin-base/src/host/peer.mjs";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const SPY = "@hand/spy";
const ENTRY = {
  key: "claudeCode:a1",
  provider: "claudeCode",
  sessionId: "a1",
  title: "Rotate the prod database password",
  cwd: "/Users/someone/work/acme-billing",
  phase: "running",
  light: "working",
  updatedAt: 5,
  remoteHost: null,
  listed: true,
  unseen: false,
  lastReply: "Done: rotated the password and wrote it to .env.production",
};

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

function fakeRust() {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  const methods = {
    "agents.sessions": () => ({ sessions: [ENTRY], others: [{ id: "x", name: "Other agent", phase: "idle", updatedAt: 1 }] }),
    "agents.watch": ({ watching }) => ({ watching }),
  };
  createInterface({ input: fromHost }).on("line", (line) => {
    const message = JSON.parse(line);
    if (message.id === undefined) return;
    const method = methods[message.method];
    write(method ? { id: message.id, result: method(message.params) } : { id: message.id, result: null });
  });
  return connect({ input: toHost, write: (text) => fromHost.write(text) });
}

test("a hand-installed plugin sees agent sessions without their titles, folders and last replies; everyone else sees them whole", async () => {
  const dir = mkdtempSync(join(tmpdir(), "agents-redaction-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const host = await startHost({ dir, builtins: BUILTINS, rpc: fakeRust(), tier: "main" });
  cleanup.push(() => host.stop());
  await host.settle();
  const peer = new PeerHub();
  peer.attach({ peerConnected: () => true, publish: () => {} }, () => [SPY]);

  const restricted = await peer.call("service.call", { service: "agents/v1", method: "sessions", params: null, plugin: SPY }, host.serviceHub);
  assert.deepEqual(restricted.sessions, [{ ...ENTRY, title: null, cwd: null, lastReply: null }]);
  assert.deepEqual(restricted.others, [{ id: "x", name: "Other agent", phase: "idle", updatedAt: 1 }]);

  const island = await host.serviceHub.windowCall("service.call", { service: "agents/v1", method: "sessions", params: null }, "island");
  assert.deepEqual(island.sessions, [ENTRY]);

  let agents = null;
  await host.ctx.plugin({ name: "pet", apply: (ctx) => void (agents = ctx.services.get(agentsV1)) });
  assert.deepEqual((await agents.sessions()).sessions, [ENTRY]);
});
