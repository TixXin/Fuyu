import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { PEER_WINDOW } from "@fuyu/plugin-base/protocol";
import { defineService } from "@fuyu/plugin-base/services";
import { PeerHub, PeerLink } from "../src/host/peer.mjs";
import { Services, serviceError } from "../src/host/services.mjs";

const petV1 = defineService("ann.pet/v1", { methods: { ping: true }, events: { changed: true } });
const secretV1 = defineService("ann.secret/v1", { methods: { ping: true }, events: { changed: true } });

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

test("the main host takes restricted subscriptions per restricted plugin, checks their access, and drops them all when the restricted host goes away", async () => {
  const services = new Services();
  services.allowed = (_who, name) => {
    if (name === secretV1.name) throw serviceError("experimental-required", `${name} is experimental`);
  };
  const published = [];
  services.attachWindows({ connected: () => [PEER_WINDOW], publish: (_name, data) => published.push(data) });
  const hub = new PeerHub();
  hub.attach({ peerConnected: () => true, publish() {} }, () => ["@ann/hand", "@ann/other"]);
  const subscribe = (method, service, plugin) => hub.call(method, { service: service.name, event: "changed", ...(plugin === undefined ? {} : { plugin }) }, services);

  await assert.rejects(subscribe("service.on", petV1), (error) => error.code === "forbidden");
  await assert.rejects(subscribe("service.on", petV1, "@ann/market"), (error) => error.code === "forbidden");
  await assert.rejects(subscribe("service.on", secretV1, "@ann/hand"), (error) => error.code === "experimental-required");
  assert.deepEqual(services.interestIn(petV1.name), []);

  assert.equal(await subscribe("service.on", petV1, "@ann/hand"), true);
  assert.equal(await subscribe("service.on", petV1, "@ann/other"), true);
  assert.deepEqual(services.interestIn(petV1.name), ["changed"]);
  services.toWindows(petV1.name, "changed", { n: 1 });
  assert.deepEqual(published, [{ service: petV1.name, event: "changed", data: { n: 1 } }]);

  assert.equal(await subscribe("service.off", petV1, "@ann/hand"), true);
  assert.deepEqual(services.interestIn(petV1.name), ["changed"], "another restricted plugin still listens");
  hub.gone();
  assert.deepEqual(services.interestIn(petV1.name), [], "no restricted subscription outlives the restricted host");
});

test("a restricted plugin subscribes under its own id and the restricted host withdraws it when its last listener stops", async () => {
  const dir = mkdtempSync(join(tmpdir(), "peer-subscribe-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const link = new PeerLink({ port: 1, token: "unused", host: null });
  const sent = [];
  link.call = async (method, params) => {
    sent.push({ method, ...params });
    return true;
  };
  const host = await startHost({ dir, tier: "restricted", remote: link });
  cleanup.push(() => host.stop());
  await host.settle();

  const listener = (name) =>
    host.ctx.plugin({
      name,
      apply(ctx) {
        const pet = ctx.services.get(petV1);
        pet.on("changed", () => {});
        pet.on("changed", () => {});
      },
    });
  const hand = await listener("@ann/hand");
  const other = await listener("@ann/other");
  const asked = (method) => sent.filter((call) => call.method === method).map(({ plugin }) => plugin);
  assert.deepEqual(asked("service.on"), ["@ann/hand", "@ann/other"]);
  assert.deepEqual(asked("service.off"), []);

  await hand.dispose();
  assert.deepEqual(asked("service.off"), ["@ann/hand"]);
  await other.dispose();
  assert.deepEqual(asked("service.off"), ["@ann/hand", "@ann/other"]);
  assert.deepEqual(asked("service.on"), ["@ann/hand", "@ann/other"]);
});
