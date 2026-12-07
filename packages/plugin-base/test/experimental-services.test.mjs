import assert from "node:assert/strict";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { config, sleep, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

const DEFINE = `import { defineService } from "@fuyu/plugin-base/services";
export const contextV1 = defineService("system-context/v1", { methods: { snapshot: true }, events: { app: true, idle: true } });
`;

const PROVIDER = `import { contextV1 } from "./define.mjs";
export function apply(ctx) {
  const provider = ctx.services.provide(contextV1, { snapshot: () => ({ ok: true }) });
  provider.onInterest((events) => globalThis.contextInterest.push(events));
  globalThis.contextEmit = (event, data) => provider.emit(event, data);
}
`;

const consumer = (experimental) => ({
  [`${experimental ? "yes" : "no"}/package.json`]: JSON.stringify({
    name: `@ann/${experimental ? "yes" : "no"}`,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: "github:ann/plugins",
    engines: { fuyu: ">=0.5.0" },
    fuyu: { manifest: 1, displayName: { "zh-CN": "a", en: "a" }, description: { "zh-CN": "a", en: "a" }, icon: "icon.png", categories: ["utilities"], host: "host.mjs", ...(experimental ? { experimental: ["system-context/v1"] } : {}) },
  }),
  [`${experimental ? "yes" : "no"}/host.mjs`]: `import { defineService } from "@fuyu/plugin-base/services";
const contextV1 = defineService("system-context/v1", { methods: { snapshot: true }, events: { app: true, idle: true } });
export function apply(ctx) {
  const key = ${JSON.stringify(experimental ? "yes" : "no")};
  try {
    const client = ctx.services.get(contextV1);
    globalThis.contextSeen[key] = "allowed";
    globalThis.contextListen = () => client.on("app", (data) => globalThis.contextHeard.push(data));
    globalThis.contextSnapshot = () => client.snapshot();
  } catch (error) {
    globalThis.contextSeen[key] = error.code;
  }
}
`,
});

test("system-context/v1 graduated: plugins use it with or without fuyu.experimental, and its provider hears which events anyone listens to", async () => {
  globalThis.contextInterest = [];
  globalThis.contextSeen = {};
  globalThis.contextHeard = [];
  const dev = (name) => ({ id: JSON.stringify(`@ann/${name}`), name: `./${name}/host.mjs`, extra: `  source: dev\n  path: ./${name}\n` });
  const space = workspace({ "define.mjs": DEFINE, "prov.mjs": PROVIDER, ...consumer(true), ...consumer(false), "plugins.yml": config([{ id: "prov", name: "./prov.mjs" }, dev("yes"), dev("no")]) });
  cleanup.push(space.remove);
  const host = await startHost({ dir: space.dir });
  cleanup.push(() => host.stop());
  await host.settle();
  assert.deepEqual(globalThis.contextSeen, { yes: "allowed", no: "allowed" }, "a plugin that still lists the graduated name keeps loading");
  assert.deepEqual(await globalThis.contextSnapshot(), { ok: true });
  assert.deepEqual(globalThis.contextInterest.at(-1), [], "nobody listens yet");
  const stop = globalThis.contextListen();
  assert.deepEqual(globalThis.contextInterest.at(-1), ["app"], "the provider hears that someone listens to app");
  globalThis.contextEmit("app", { name: "Safari", id: "Safari.app" });
  await sleep(10);
  assert.deepEqual(globalThis.contextHeard, [{ name: "Safari", id: "Safari.app" }]);
  await host.serviceHub.windowCall("service.on", { service: "system-context/v1", event: "idle" }, "island");
  assert.deepEqual(globalThis.contextInterest.at(-1), ["app", "idle"], "a window subscribing counts too");
  await host.serviceHub.windowCall("service.off", { service: "system-context/v1", event: "idle" }, "island");
  await stop();
  assert.deepEqual(globalThis.contextInterest.at(-1), [], "and the provider hears when everyone has gone");
  await host.serviceHub.windowCall("service.on", { service: "system-context/v1", event: "app" }, "island", "@ann/no");
  assert.deepEqual(globalThis.contextInterest.at(-1), ["app"], "a window of a plugin that never declared it subscribes too");
});
