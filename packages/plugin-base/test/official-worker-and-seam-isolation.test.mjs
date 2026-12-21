import assert from "node:assert/strict";
import { join } from "node:path";
import { after, test } from "node:test";
import { EXTENSION_POINTS } from "@fuyu/plugin-base/protocol";
import { defineService } from "@fuyu/plugin-base/services";
import { startHost } from "@fuyu/plugin-base/host";
import { defineBuiltinSeam } from "../src/app/builtinSeam.mjs";
import { SOURCE } from "../src/host/sources-key.mjs";
import {
  MAIN_HOST_OFFICIAL_PACKAGES,
  TIER,
  isMainHostOfficialAllowed,
  withTier,
  workerDomainOf,
} from "../src/host/tiers.mjs";
import { selectHealthyWorkerSlot } from "../src/host/worker-slot.mjs";
import { until, workspace } from "./workspace.mjs";

globalThis.__threadTag = 0;
const cleanup = [];
after(async () => {
  for (const fn of cleanup.splice(0).reverse()) await fn();
});

function manifest(name, app = {}) {
  const scope = name.split("/")[0].slice(1);
  const owner = scope === "fuyu" ? "TixXin" : scope;
  return JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: `github:${owner}/plugins`,
    engines: { fuyu: ">=0.3.18" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": name, en: name },
      description: { "zh-CN": "测试", en: "Test" },
      icon: "icon.svg",
      categories: ["utilities"],
      host: "host.mjs",
      ...app,
    },
  });
}

test("pure tier classification sends verified official and seam-declaring plugins to worker domains unless explicitly in the shipped allowlist", () => {
  assert.deepEqual(MAIN_HOST_OFFICIAL_PACKAGES, []);

  const officialWeather = {
    id: "@fuyu/weather",
    source: "market",
    official: true,
    [SOURCE]: { host: "/p/host.mjs", source: "market", official: true, package: "@fuyu/weather" },
  };
  const officialBase = {
    id: "@fuyu/base-desktop-widgets",
    source: "market",
    official: true,
    [SOURCE]: { host: "/p/host.mjs", source: "market", official: true, package: "@fuyu/base-desktop-widgets" },
  };
  const officialSeam = {
    id: "@fuyu/ecdict",
    source: "manual",
    official: true,
    verified: true,
    [SOURCE]: {
      host: "/p/host.mjs",
      source: "manual",
      official: true,
      package: "@fuyu/ecdict",
      inject: { required: ["translator.engines"], optional: [] },
    },
  };
  const devSpoof = {
    id: "@fuyu/base-desktop-widgets",
    source: "dev",
    official: true,
    [SOURCE]: { host: "/p/host.mjs", source: "dev", official: false, package: "@fuyu/base-desktop-widgets" },
  };
  const thirdPartySeam = {
    id: "@ann/search-helper",
    source: "market",
    [SOURCE]: {
      host: "/p/host.mjs",
      source: "market",
      official: false,
      package: "@ann/search-helper",
      inject: { required: [], optional: ["search.sources"] },
    },
  };

  assert.equal(workerDomainOf(officialWeather), "official");
  assert.equal(workerDomainOf(officialBase), "official");
  assert.equal(workerDomainOf(officialSeam), "official");
  assert.equal(workerDomainOf(devSpoof), "third-party");
  assert.equal(workerDomainOf(thirdPartySeam), "third-party");

  assert.equal(isMainHostOfficialAllowed(officialBase), false);
  assert.equal(isMainHostOfficialAllowed(officialBase, ["@fuyu/base-desktop-widgets"]), true);
  assert.equal(isMainHostOfficialAllowed(devSpoof, ["@fuyu/base-desktop-widgets"]), false);
  assert.equal(isMainHostOfficialAllowed(thirdPartySeam, ["@ann/search-helper"]), false);

  const defaultTiered = withTier(
    [
      officialWeather,
      { ...officialWeather, id: "@fuyu/main-try", isolation: "main", [SOURCE]: { ...officialWeather[SOURCE], package: "@fuyu/main-try", isolation: "main" } },
      officialBase,
      officialSeam,
      devSpoof,
      thirdPartySeam,
    ],
    "main",
  );
  assert.deepEqual(
    defaultTiered.map((entry) => [entry.id, entry.source, entry[TIER] ?? "main"]),
    [
      ["@fuyu/weather", "market", "worker"],
      ["@fuyu/main-try", "market", "worker"],
      ["@fuyu/base-desktop-widgets", "market", "worker"],
      ["@fuyu/ecdict", "manual", "worker"],
      ["@fuyu/base-desktop-widgets", "dev", "worker"],
      ["@ann/search-helper", "market", "worker"],
    ],
  );

  for (const seam of EXTENSION_POINTS) {
    const [entry] = withTier(
      [
        {
          id: "@ann/seam-check",
          source: "market",
          [SOURCE]: { host: "/p/host.mjs", source: "market", official: false, package: "@ann/seam-check", inject: { required: [seam], optional: [] } },
        },
      ],
      "main",
    );
    assert.equal(entry[TIER], "worker", `third-party declaring ${seam} must run in worker`);
  }

  const allowlisted = withTier([officialBase, devSpoof, thirdPartySeam], "main", null, {
    mainHostOfficialAllowlist: ["@fuyu/base-desktop-widgets", "@ann/search-helper"],
  });
  assert.deepEqual(
    allowlisted.map((entry) => [entry.source, entry[TIER] ?? "main"]),
    [
      ["market", "main"],
      ["dev", "worker"],
      ["market", "worker"],
    ],
  );
});

test("selectHealthyWorkerSlot never mixes official and third-party worker domains", () => {
  const sharedView = new Int32Array(new SharedArrayBuffer(64));
  const officialSlot = { id: 1, domain: "official", assigned: new Set(["@fuyu/weather"]), heapUsedBytes: 1024, cpuRatio: 0, sharedView };
  const thirdPartySlot = { id: 2, domain: "third-party", assigned: new Set(["@ann/clock"]), heapUsedBytes: 1024, cpuRatio: 0, sharedView };
  const limits = {
    maxPluginsPerWorker: 16,
    maxOldGenerationSizeMb: 64,
    maxSlotHeapRatio: 0.6,
    maxSlotCpuRatio: 0.5,
    maxSlotLagMs: 150,
  };

  const pickedForThirdParty = selectHealthyWorkerSlot([officialSlot], new Set(), limits, "third-party");
  assert.equal(pickedForThirdParty.bestOpen, null);
  assert.equal(pickedForThirdParty.lightest, null);
  assert.equal(pickedForThirdParty.healthyCount, 0);

  const pickedForOfficial = selectHealthyWorkerSlot([officialSlot, thirdPartySlot], new Set(), limits, "official");
  assert.equal(pickedForOfficial.bestOpen, officialSlot);
  assert.equal(pickedForOfficial.healthyCount, 1);
});

test("verified official plugins share a dedicated official worker separate from third-party workers, own essential services, bridge legacy seams, and ignore forged worker.seams", async () => {
  void defineBuiltinSeam;
  const probeOfficialA = defineService("fuyu.probe-a/v1", { methods: { info: true }, events: {} });
  const probeOfficialB = defineService("fuyu.probe-b/v1", { methods: { info: true }, events: {} });
  const desktopWidgetsV1 = defineService("fuyu.desktop-widgets/v1", { methods: { info: true }, events: {} });
  const probeThirdParty = defineService("ann.probe/v1", { methods: { info: true }, events: {} });
  const searchMiniV1 = defineService("search/v1", { methods: { ask: true }, events: {} });

  const space = workspace({
    "app/builtins.json": JSON.stringify({
      format: 1,
      plugins: [
        { id: "core", kind: "essential", root: "core", host: "host.mjs", provides: ["fuyu.desktop-widgets/v1"] },
        { id: "search-mini", kind: "builtin", root: "search-mini", host: "host.mjs", provides: ["search/v1"] },
      ],
    }),
    "app/core/host.mjs": "export function apply() {}\n",
    "app/search-mini/host.mjs": `import { defineService } from "@fuyu/plugin-base/services";
import { defineBuiltinSeam } from ${JSON.stringify(new URL("../src/app/builtinSeam.mjs", import.meta.url).href)};
const searchMiniV1 = defineService("search/v1", { methods: { ask: true }, events: {} });
export function apply(ctx) {
  const seam = defineBuiltinSeam(ctx, {
    point: "search.sources/v1",
    legacySeam: "search.sources",
    accessor: "searchSources",
    service: "search/v1",
    toContribution: (spec) => ({
      id: spec.id,
      order: spec.order ?? 100,
      data: { id: spec.id, label: spec.label, hasSearch: true },
      handler: (payload) => spec.search({ text: payload.text, locale: payload.locale ?? "en" }),
    }),
  });
  ctx.services.provide(searchMiniV1, {
    ask: async ({ text }) => {
      const chunks = await Promise.all(seam.list().map((entry) => entry.invoke({ op: "search", text, locale: "en" })));
      return { titles: chunks.flat().map((item) => item.title).sort() };
    },
  });
}
`,
    "data/plugins.yml": [
      '- id: "@fuyu/probe-a"\n  source: market\n  official: true\n',
      '- id: "@fuyu/probe-b"\n  source: market\n  official: true\n',
      '- id: "@fuyu/base-desktop-widgets"\n  source: market\n  official: true\n',
      '- id: "@ann/probe"\n  source: market\n',
    ].join(""),
    "data/packages/@fuyu/probe-a/package.json": manifest("@fuyu/probe-a", {
      provides: ["fuyu.probe-a/v1"],
      inject: { optional: ["search.sources"] },
    }),
    "data/packages/@fuyu/probe-a/icon.svg": "<svg/>",
    "data/packages/@fuyu/probe-a/host.mjs": `import { defineService } from "@fuyu/plugin-base/services";
const threadId = (globalThis.__threadTag ??= 1 + Math.random());
const isMainThread = threadId === 0;
const svc = defineService("fuyu.probe-a/v1", { methods: { info: true }, events: {} });
export function apply(ctx) {
  ctx.services.provide(svc, { info: () => ({ isMainThread, threadId }) });
  ctx.inject(["search.sources"], (inner) => {
    inner.searchSources.register({
      id: "@fuyu/probe-a",
      label: { "zh-CN": "官方A", en: "Official A" },
      search: ({ text }) => [{ id: "a", title: "official:" + text }],
    });
  });
}
`,
    "data/packages/@fuyu/probe-b/package.json": manifest("@fuyu/probe-b", {
      provides: ["fuyu.probe-b/v1"],
    }),
    "data/packages/@fuyu/probe-b/icon.svg": "<svg/>",
    "data/packages/@fuyu/probe-b/host.mjs": `import { defineService } from "@fuyu/plugin-base/services";
const threadId = (globalThis.__threadTag ??= 1 + Math.random());
const isMainThread = threadId === 0;
const svc = defineService("fuyu.probe-b/v1", { methods: { info: true }, events: {} });
export function apply(ctx) {
  ctx.services.provide(svc, { info: () => ({ isMainThread, threadId }) });
}
`,
    "data/packages/@fuyu/base-desktop-widgets/package.json": manifest("@fuyu/base-desktop-widgets", {
      provides: ["fuyu.desktop-widgets/v1"],
    }),
    "data/packages/@fuyu/base-desktop-widgets/icon.svg": "<svg/>",
    "data/packages/@fuyu/base-desktop-widgets/host.mjs": `import { defineService } from "@fuyu/plugin-base/services";
const threadId = (globalThis.__threadTag ??= 1 + Math.random());
const isMainThread = threadId === 0;
const svc = defineService("fuyu.desktop-widgets/v1", { methods: { info: true }, events: {} });
export function apply(ctx) {
  ctx.services.provide(svc, { info: () => ({ isMainThread, threadId }) });
}
`,
    "data/packages/@ann/probe/package.json": manifest("@ann/probe", {
      provides: ["ann.probe/v1"],
      inject: { required: ["search.sources"] },
    }),
    "data/packages/@ann/probe/icon.svg": "<svg/>",
    "data/packages/@ann/probe/host.mjs": `import { defineService } from "@fuyu/plugin-base/services";
const threadId = (globalThis.__threadTag ??= 1 + Math.random());
const isMainThread = threadId === 0;
const svc = defineService("ann.probe/v1", { methods: { info: true }, events: {} });
export const inject = ["search.sources"];
export function apply(ctx) {
  ctx.services.provide(svc, { info: () => ({ isMainThread, threadId }) });
  ctx.searchSources.register({
    id: "@ann/probe",
    label: { "zh-CN": "三方", en: "Third-party" },
    search: ({ text }) => [{ id: "tp", title: "third:" + text }],
  });
}
`,
  });
  cleanup.push(space.remove);

  const host = await startHost({
    dir: join(space.dir, "data"),
    builtins: join(space.dir, "app"),
    tier: "main",
    memorySampling: false,
  });
  cleanup.push(() => host.stop());
  await host.settle();

  const ids = ["@fuyu/probe-a", "@fuyu/probe-b", "@fuyu/base-desktop-widgets", "@ann/probe"];
  assert.ok(
    await until(() => ids.every((id) => host.status().find((s) => s.id === id)?.state === "running"), 8000),
    JSON.stringify(host.status()),
  );

  for (const id of ids) {
    assert.equal(host.status().find((s) => s.id === id)?.tier, "worker", `${id} must run in worker tier`);
  }

  assert.equal(host.workerPool.workerCount("official"), 1);
  assert.equal(host.workerPool.workerCount("third-party"), 1);

  let clients;
  await host.ctx.plugin({
    name: "inspector",
    apply(ctx) {
      clients = {
        a: ctx.services.get(probeOfficialA),
        b: ctx.services.get(probeOfficialB),
        base: ctx.services.get(desktopWidgetsV1),
        tp: ctx.services.get(probeThirdParty),
        search: ctx.services.get(searchMiniV1),
      };
    },
  });

  const [infoA, infoB, infoBase, infoTp] = await Promise.all([
    clients.a.info({}),
    clients.b.info({}),
    clients.base.info({}),
    clients.tp.info({}),
  ]);
  assert.equal(infoA.isMainThread, false);
  assert.equal(infoB.isMainThread, false);
  assert.equal(infoBase.isMainThread, false);
  assert.equal(infoTp.isMainThread, false);
  assert.equal(infoA.threadId, infoB.threadId, "verified official plugins share the official worker");
  assert.equal(infoA.threadId, infoBase.threadId, "foundation official package shares the official worker");
  assert.notEqual(infoTp.threadId, infoA.threadId, "third-party plugins never share heap with the official worker");

  const searchRes = await clients.search.ask({ text: "hello" });
  assert.deepEqual(searchRes.titles, ["official:hello", "third:hello"]);

  const tpSlot = [...host.workerPool.slots.values()].find((s) => s.assigned.has("@ann/probe"));
  host.workerPool.handleWorkerNotify(tpSlot, "worker.seams", { plugin: "@ann/probe", seams: ["search.sources"] });
  await host.settle();
  assert.equal(host.status().find((s) => s.id === "@ann/probe")?.tier, "worker");
});
