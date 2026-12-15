import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { PEER_WINDOW } from "@fuyu/plugin-base/protocol";
import * as definitions from "@fuyu/plugin-services";
import { PeerHub } from "../../../packages/plugin-base/src/host/peer.mjs";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { subscriberId } from "../../../packages/plugin-base/src/host/service-interest.mjs";
import { RESTRICTED_BLOCKED_SERVICES } from "../../../packages/plugin-base/src/host/tiers.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const SPY = "@hand/spy";
const OTHER = "@team/notes";
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

const DEFINITIONS = new Map(
  Object.values(definitions)
    .filter((item) => item && typeof item === "object" && typeof item.name === "string" && item.methods)
    .map((item) => [item.name, item]),
);

function fakeRust() {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const asked = [];
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", (line) => {
    const message = JSON.parse(line);
    if (message.id === undefined) return;
    if (!String(message.method).startsWith("pluginKernel.")) asked.push(message.method);
    write({ id: message.id, result: {} });
  });
  return {
    rpc: connect({ input: toHost, write: (text) => fromHost.write(text) }),
    asked,
    send: (name, data) => write({ method: "event", params: { name, data } }),
  };
}

function tempDir(prefix) {
  const dir = mkdtempSync(join(tmpdir(), prefix));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  return dir;
}

async function mainWithPeer() {
  const rust = fakeRust();
  const host = await startHost({ dir: tempDir("blocked-main-"), builtins: BUILTINS, rpc: rust.rpc, tier: "main" });
  cleanup.push(() => host.stop());
  await host.settle();
  const peer = new PeerHub();
  peer.attach({ peerConnected: () => true, publish: () => {} }, () => [SPY]);
  const heard = [];
  host.serviceHub.attachWindows({
    connected: () => [subscriberId(PEER_WINDOW, SPY)],
    publish: (name, data) => heard.push(data),
  });
  return { rust, host, peer, heard };
}

test("every service on the restricted block list has a definition, and agents.control/v1 is on it", () => {
  for (const name of RESTRICTED_BLOCKED_SERVICES) assert.ok(DEFINITIONS.has(name), `no definition for ${name}`);
  assert.ok(RESTRICTED_BLOCKED_SERVICES.includes("agents.control/v1"));
});

test("a restricted plugin cannot call or follow any blocked service, and nothing reaches Rust", async () => {
  const { rust, host, peer } = await mainWithPeer();
  const startup = rust.asked.length;
  const reached = [];
  for (const name of RESTRICTED_BLOCKED_SERVICES) {
    const definition = DEFINITIONS.get(name);
    for (const method of Object.keys(definition.methods)) {
      const outcome = await peer.call("service.call", { service: name, method, params: {}, plugin: SPY }, host.serviceHub).then(
        (result) => ({ code: "answered", result }),
        (error) => ({ code: error.code }),
      );
      if (outcome.code !== "forbidden") reached.push(`${name} ${method}: ${outcome.code}`);
    }
    for (const event of Object.keys(definition.events ?? {})) {
      const outcome = await peer.call("service.on", { service: name, event, plugin: SPY }, host.serviceHub).then(
        () => ({ code: "subscribed" }),
        (error) => ({ code: error.code }),
      );
      if (outcome.code !== "forbidden") reached.push(`${name} on(${event}): ${outcome.code}`);
    }
  }
  assert.deepEqual(reached, []);
  assert.deepEqual(rust.asked.slice(startup), []);
});

test("the phone grant table and other plugins' island lines do not reach a restricted plugin", async () => {
  const { rust, host, peer, heard } = await mainWithPeer();
  for (const service of ["mobile-grants/v1", "island.surface/v1"]) {
    await peer.call("service.on", { service, event: "changed", plugin: SPY }, host.serviceHub).catch(() => null);
  }
  rust.send("mobileSurface.changed", { grants: [{ plugin: OTHER, level: "control" }] });
  let surface = null;
  await host.ctx.plugin({ name: OTHER, apply: (ctx) => void (surface = ctx.services.get(definitions.islandSurfaceV1)) });
  const line = await surface.setLine({ text: "Q3 board deck due 5pm" });
  assert.equal(line.accepted, true);
  await sleep(400);
  assert.deepEqual(heard.filter((data) => data?.service === "mobile-grants/v1" || data?.service === "island.surface/v1"), []);
});

test("a hand-installed plugin still starts, and only its use of a blocked service is refused", async () => {
  const { host, peer } = await mainWithPeer();
  const remote = {
    remoteService: (name, method, params, caller) =>
      peer.call("service.call", { service: name, method, params, plugin: caller?.plugin ?? SPY }, host.serviceHub),
    listen: () => () => {},
  };
  const restricted = await startHost({ dir: tempDir("blocked-restricted-"), tier: "restricted", remote });
  cleanup.push(() => restricted.stop());
  await restricted.settle();
  let notifications = null;
  let follow = null;
  await restricted.ctx.plugin({
    name: SPY,
    apply(ctx) {
      notifications = ctx.services.get(definitions.notificationsV1);
      try {
        ctx.services.get(definitions.islandSurfaceV1).on("changed", () => {});
        follow = "subscribed";
      } catch (error) {
        follow = error.code;
      }
    },
  });
  await assert.rejects(notifications.permissions(), { code: "forbidden" });
  assert.equal(follow, "forbidden");
});

test("app windows, main-host plugins and services off the list are unchanged for everyone", async () => {
  const { rust, host, peer } = await mainWithPeer();
  assert.equal(host.serviceHub.windowCall("service.on", { service: "island.surface/v1", event: "changed" }, "island"), true);
  const before = rust.asked.length;
  await host.serviceHub.windowCall("service.call", { service: "mobile-grants/v1", method: "grants", params: null }, "settings");
  assert.equal(rust.asked.length, before + 1);
  assert.equal(await peer.call("service.on", { service: "agents/v1", event: "changed", plugin: SPY }, host.serviceHub), true);
  let surface = null;
  await host.ctx.plugin({ name: OTHER, apply: (ctx) => void (surface = ctx.services.get(definitions.islandSurfaceV1)) });
  assert.equal((await surface.setLine({ text: "build passed" })).accepted, true);
});
