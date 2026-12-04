import assert from "node:assert/strict";
import { after, test } from "node:test";
import { messagesV1 } from "../../plugin-services/src/index.mjs";
import { MESSAGES } from "../src/app/testing.mjs";
import { createTestHost } from "@fuyu/plugin-base/testing";
import { workspace } from "./workspace.mjs";

const HOST = `import { defineService } from "@fuyu/plugin-base/services";
const messagesV1 = defineService("messages/v1", { methods: { sources: true, notify: true, clear: true }, events: { changed: true, arrived: true, action: true } });
export const name = "@ann/notes";
export const inject = ["clients", "activities"];
export function apply(ctx) {
  ctx.clients.handle("notify", ({ title }) => ctx.services.get(messagesV1).notify({ source: name, pluginId: name, title, body: "hello" }));
  ctx.clients.handle("sync", () => ctx.activities.start("sync", { title: "Syncing", progress: 0.5, buttons: [{ id: "stop", label: "Stop" }] }));
  ctx.activities.onPress(({ id, button }) => {
    ctx.clients.publish("pressed", { id, button });
    void ctx.activities.end(id, { state: "failed" });
  });
}
`;

const MANIFEST = {
  name: "@ann/notes",
  version: "1.0.0",
  type: "module",
  license: "MIT",
  repository: "github:ann/notes",
  engines: { fuyu: ">=0.3.0" },
  fuyu: {
    manifest: 1,
    displayName: { "zh-CN": "便签", en: "Notes" },
    description: { "zh-CN": "测试用插件", en: "A plugin for tests" },
    icon: "icon.png",
    categories: ["utilities"],
    host: "dist/host.js",
    inject: { required: ["clients", "activities"] },
  },
};

const made = workspace({ "package.json": JSON.stringify(MANIFEST), "dist/host.js": HOST, "icon.png": "" });
after(() => made.remove());

test("the default messages/v1 fake has the methods and events of the real definition", () => {
  assert.deepEqual([MESSAGES.name, Object.keys(MESSAGES.methods), Object.keys(MESSAGES.events)], [messagesV1.name, Object.keys(messagesV1.methods), Object.keys(messagesV1.events)]);
});

test("notifications sent through messages/v1 are recorded, and expectNotified lists them when nothing matches", async (t) => {
  const host = await createTestHost({ plugin: made.dir });
  t.after(() => host.stop());
  host.expectStatus("running");
  assert.deepEqual(await host.call("notify", { title: "Done" }), { shown: true, receivedAt: host.clock.now() });
  assert.equal(host.expectNotified({ title: "Done", body: /hel+o/ }).pluginId, "@ann/notes");
  assert.throws(() => host.expectNotified({ title: "Other" }), /no notification matches \{ title: 'Other' \}; sent:\n {2}\{/);
  host.expectCalled(messagesV1, "notify", { title: "Done" });
});

test("a test's own messages/v1 fake replaces the default one", async (t) => {
  const host = await createTestHost({ plugin: made.dir, services: [[messagesV1, { notify: () => ({ shown: false, receivedAt: 1 }) }]] });
  t.after(() => host.stop());
  assert.deepEqual(await host.call("notify", { title: "Quiet" }), { shown: false, receivedAt: 1 });
  assert.equal(host.notifications.length, 1);
});

test("live activities are kept by the fake app, and pressing a button reaches ctx.activities.onPress", async (t) => {
  const host = await createTestHost({ plugin: made.dir });
  t.after(() => host.stop());
  const started = await host.call("sync");
  assert.equal(started.created, true);
  assert.deepEqual(host.activities().map(({ id, title, progress, state, name }) => [id, title, progress, state, name]), [["sync", "Syncing", 0.5, "running", "便签"]]);
  await host.pressActivity("sync", "stop");
  assert.deepEqual(host.expectPublished("pressed"), { id: "sync", button: "stop" });
  assert.deepEqual(host.activities().map(({ state, buttons }) => [state, buttons]), [["failed", []]]);
  await host.disable();
  assert.deepEqual(host.activities(), [], "activities go away with the plugin");
});
