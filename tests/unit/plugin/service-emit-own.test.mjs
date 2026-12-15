import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { defineService } from "@fuyu/plugin-base/services";
import { subscriberId } from "../../../packages/plugin-base/src/host/service-interest.mjs";

const demoV1 = defineService("demo.feed/v1", { methods: { ping: true }, events: { said: true } });

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

test("a service provided with ctx.services.provide can send an event to one plugin's windows only", async () => {
  const dir = mkdtempSync(join(tmpdir(), "emit-own-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const host = await startHost({ dir, tier: "main" });
  cleanup.push(() => host.stop());
  await host.settle();

  const published = [];
  host.serviceHub.attachWindows({
    connected: () => [subscriberId("island", "b"), subscriberId("island", "a")],
    publish: (name, data, options) => published.push({ event: data?.event, plugin: options?.plugin ?? null }),
  });

  let handle = null;
  await host.ctx.plugin({ name: "feed", apply: (ctx) => void (handle = ctx.services.provide(demoV1, { ping: () => "pong" })) });
  host.serviceHub.windowCall("service.on", { service: "demo.feed/v1", event: "said" }, "island", "a");
  host.serviceHub.windowCall("service.on", { service: "demo.feed/v1", event: "said" }, "island", "b");

  assert.equal(typeof handle.emitOwn, "function");
  assert.equal(handle.emitOwn("said", { text: "only for b" }, "b"), true);
  assert.deepEqual(published, [{ event: "said", plugin: "b" }]);
});
