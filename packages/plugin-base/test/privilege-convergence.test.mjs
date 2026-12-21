import assert from "node:assert/strict";
import { join } from "node:path";
import { after, test } from "node:test";
import { NON_REPLACEABLE_SERVICES, SAFE_MODES, startHost } from "@fuyu/plugin-base/host";
import { withBuiltins } from "../src/host/builtins.mjs";
import { canOwnEssentialService } from "../src/host/service-policy.mjs";
import { SOURCE } from "../src/host/sources-key.mjs";
import { TIER, isVerifiedOfficialOption, layerOf, withTier } from "../src/host/tiers.mjs";
import { workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of cleanup.splice(0).reverse()) await step();
});

function pkgManifest(name, app = {}) {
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

test("layerOf and withTier classify essential, foundation, official and third-party without source === builtin, sending official plugins to worker by default and untrusted to restricted", () => {
  assert.equal(isVerifiedOfficialOption({ id: "@fuyu/weather", source: "market", official: true }), true);
  assert.equal(isVerifiedOfficialOption({ id: "@fuyu/weather", source: "market" }), false);
  assert.equal(isVerifiedOfficialOption({ id: "@fuyu/weather", source: "market", official: true, unreviewed: true }), false);
  assert.equal(isVerifiedOfficialOption({ id: "@ann/evil", source: "market", official: true }), false);
  assert.equal(isVerifiedOfficialOption({ id: "@fuyu/weather", source: "manual", official: true }), false);
  assert.equal(isVerifiedOfficialOption({ id: "@fuyu/weather", source: "manual", official: true, trusted: true }), false);
  assert.equal(isVerifiedOfficialOption({ id: "@fuyu/weather", source: "manual", official: true, verified: true }), true);
  assert.equal(isVerifiedOfficialOption({ id: "@fuyu/weather", source: "dev" }), false);
  assert.equal(isVerifiedOfficialOption({ id: "@fuyu/base-desktop-widgets", source: "dev", official: true }), false);
  assert.equal(isVerifiedOfficialOption({ id: "@fuyu/base-desktop-widgets", source: "dev", official: true, [SOURCE]: { source: "dev", official: true, package: "@fuyu/base-desktop-widgets" } }), false);
  assert.equal(isVerifiedOfficialOption({ id: "@fuyu/weather", source: "market", official: true, unreviewed: true, [SOURCE]: { source: "market", official: true, package: "@fuyu/weather" } }), false);
  assert.equal(isVerifiedOfficialOption({ id: "@fuyu/weather", source: "file", official: true }), false);

  assert.equal(canOwnEssentialService({ id: "@fuyu/base-desktop-widgets", source: "market", official: true }, { source: "market", official: true, package: "@fuyu/base-desktop-widgets" }, "fuyu.desktop-widgets/v1"), true);
  assert.equal(canOwnEssentialService({ id: "@fuyu/weather", source: "market", official: true }, { source: "market", official: true, package: "@fuyu/weather" }, "fuyu.desktop-widgets/v1"), false);
  assert.equal(canOwnEssentialService({ id: "@fuyu/base-desktop-widgets", source: "dev", official: true }, { source: "dev", official: false, package: "@fuyu/base-desktop-widgets" }, "fuyu.desktop-widgets/v1"), false);
  assert.equal(canOwnEssentialService({ id: "@fuyu/base-desktop-widgets", source: "market", official: true }, { source: "market", official: true, package: "@fuyu/base-desktop-widgets" }, "approvals/v1"), false);

  assert.equal(layerOf({ id: "updater", kind: "essential" }), "essential");
  assert.equal(layerOf({ id: "spoof", kind: "foundation" }), "third-party");
  assert.equal(layerOf({ id: "desktop-widgets", kind: "builtin", layer: "foundation" }), "foundation");
  assert.equal(layerOf({ id: "todos", kind: "builtin" }), "official");
  assert.equal(layerOf({ id: "@fuyu/base-desktop-widgets", source: "market", official: true }), "foundation");
  assert.equal(layerOf({ id: "@fuyu/weather", source: "market", official: true }), "official");
  assert.equal(layerOf({ id: "@fuyu/base-desktop-widgets", source: "dev", official: true }), "third-party");
  assert.equal(layerOf({ id: "@fuyu/base-desktop-widgets", source: "dev", [SOURCE]: { source: "dev", official: true, package: "@fuyu/base-desktop-widgets" } }), "third-party");
  assert.equal(layerOf({ id: "@ann/clock", source: "market" }), "third-party");
  assert.equal(layerOf({ id: "@fuyu/impostor", source: "manual", trusted: true }), "third-party");

  assert.deepEqual(SAFE_MODES, {
    "third-party": ["essential", "foundation", "official"],
    foundation: ["essential", "foundation"],
    minimal: ["essential"],
  });

  const hostMeta = { host: "/p/host.mjs" };
  const tiered = withTier(
    [
      { id: "updater", kind: "essential", [SOURCE]: hostMeta },
      { id: "todos", kind: "builtin", [SOURCE]: hostMeta },
      { id: "@fuyu/base-desktop-widgets", source: "market", official: true, [SOURCE]: { ...hostMeta, official: true, package: "@fuyu/base-desktop-widgets" } },
      { id: "@fuyu/weather", source: "market", official: true, [SOURCE]: { ...hostMeta, official: true, package: "@fuyu/weather" } },
      { id: "@fuyu/heavy", source: "market", official: true, [SOURCE]: { ...hostMeta, official: true, package: "@fuyu/heavy", isolation: "process" } },
      { id: "@fuyu/pool-opt", source: "market", official: true, [SOURCE]: { ...hostMeta, official: true, package: "@fuyu/pool-opt", isolation: "worker" } },
      { id: "@ann/clock", source: "market", [SOURCE]: { ...hostMeta, official: false, package: "@ann/clock" } },
      { id: "@ann/iso-main-opt", source: "market", isolation: "main", [SOURCE]: { ...hostMeta, official: false, package: "@ann/iso-main-opt" } },
      { id: "@ann/iso-main-meta", source: "market", [SOURCE]: { ...hostMeta, official: false, package: "@ann/iso-main-meta", isolation: "main" } },
      { id: "@ann/iso-none", source: "market", isolation: "none", [SOURCE]: { ...hostMeta, official: false, package: "@ann/iso-none" } },
      { id: "@ann/trusted-main", source: "manual", trusted: true, isolation: "main", [SOURCE]: { ...hostMeta, official: false, package: "@ann/trusted-main" } },
      { id: "@ann/team-main", source: "market", unreviewed: true, isolation: "main", [SOURCE]: { ...hostMeta, official: false, package: "@ann/team-main" } },
      { id: "@fuyu/dev-base", source: "dev", isolation: "main", [SOURCE]: { ...hostMeta, source: "dev", official: false, package: "@fuyu/dev-base" } },
      { id: "@ann/hand", source: "manual", isolation: "main", [SOURCE]: { ...hostMeta, official: false, package: "@ann/hand" } },
    ],
    "main",
  );
  assert.deepEqual(
    tiered.map((item) => [item.id, item[TIER] ?? "main"]),
    [
      ["updater", "main"],
      ["todos", "main"],
      ["@fuyu/base-desktop-widgets", "worker"],
      ["@fuyu/weather", "worker"],
      ["@fuyu/heavy", "process"],
      ["@fuyu/pool-opt", "worker"],
      ["@ann/clock", "worker"],
      ["@ann/iso-main-opt", "worker"],
      ["@ann/iso-main-meta", "worker"],
      ["@ann/iso-none", "worker"],
      ["@ann/trusted-main", "worker"],
      ["@ann/team-main", "restricted"],
      ["@fuyu/dev-base", "worker"],
      ["@ann/hand", "restricted"],
    ],
  );

  const allowlistedOfficial = withTier(
    [
      { id: "@fuyu/base-desktop-widgets", source: "market", official: true, [SOURCE]: { ...hostMeta, official: true, package: "@fuyu/base-desktop-widgets" } },
      { id: "@fuyu/weather", source: "market", official: true, [SOURCE]: { ...hostMeta, official: true, package: "@fuyu/weather" } },
    ],
    "main", null, { mainHostOfficialAllowlist: ["@fuyu/base-desktop-widgets"] },
  );
  assert.deepEqual(allowlistedOfficial.map((item) => [item.id, item[TIER] ?? "main"]), [
    ["@fuyu/base-desktop-widgets", "main"],
    ["@fuyu/weather", "worker"],
  ]);

  const sanitized = withBuiltins(
    [
      { id: "@ann/a", source: "market", isolation: "main" },
      { id: "@ann/b", source: "market", isolation: "none" },
      { id: "@ann/c", source: "market", isolation: "worker" },
      { id: "@ann/d", source: "market", isolation: "process" },
    ],
    [],
  );
  assert.deepEqual(
    sanitized.map((item) => [item.id, item.isolation]),
    [
      ["@ann/a", undefined],
      ["@ann/b", undefined],
      ["@ann/c", "worker"],
      ["@ann/d", "process"],
    ],
  );
});

test("safe modes third-party, foundation and minimal enforce layered gating identically across built-ins and official market plugins", async () => {
  const noop = "export function apply() {}\n";
  const makeSpace = () =>
    workspace({
      "app/builtins.json": JSON.stringify({
        format: 1,
        plugins: [
          { id: "core", kind: "essential", root: "core", host: "host.mjs", provides: [] },
          { id: "base-in", kind: "builtin", layer: "foundation", root: "base-in", host: "host.mjs", provides: [] },
          { id: "feat-in", kind: "builtin", root: "feat-in", host: "host.mjs", provides: [] },
        ],
      }),
      "app/core/host.mjs": noop,
      "app/base-in/host.mjs": noop,
      "app/feat-in/host.mjs": noop,
      "data/plugins.yml": [
        '- id: "@fuyu/base-desktop-widgets"\n  source: market\n  official: true\n',
        '- id: "@fuyu/weather"\n  source: market\n  official: true\n',
        '- id: "@fuyu/base-dev"\n  source: dev\n  path: ../dev-base\n',
        '- id: "@ann/clock"\n  source: market\n',
      ].join(""),
      "data/packages/@fuyu/base-desktop-widgets/package.json": pkgManifest("@fuyu/base-desktop-widgets"),
      "data/packages/@fuyu/base-desktop-widgets/icon.svg": "<svg/>",
      "data/packages/@fuyu/base-desktop-widgets/host.mjs": noop,
      "data/packages/@fuyu/weather/package.json": pkgManifest("@fuyu/weather"),
      "data/packages/@fuyu/weather/icon.svg": "<svg/>",
      "data/packages/@fuyu/weather/host.mjs": noop,
      "dev-base/package.json": pkgManifest("@fuyu/base-dev"),
      "dev-base/icon.svg": "<svg/>",
      "dev-base/host.mjs": noop,
      "data/packages/@ann/clock/package.json": pkgManifest("@ann/clock"),
      "data/packages/@ann/clock/icon.svg": "<svg/>",
      "data/packages/@ann/clock/host.mjs": noop,
    });

  const runSafe = async (safe) => {
    const made = makeSpace();
    cleanup.push(made.remove);
    const host = await startHost({
      dir: join(made.dir, "data"),
      builtins: join(made.dir, "app"),
      safe,
      enableWorkerPool: false,
      memorySampling: false,
    });
    cleanup.push(() => host.stop());
    await host.settle();
    return Object.fromEntries(host.status().map((s) => [s.id, s.state]));
  };

  assert.deepEqual(await runSafe("third-party"), {
    core: "running",
    "base-in": "running",
    "feat-in": "running",
    "@fuyu/base-desktop-widgets": "running",
    "@fuyu/weather": "running",
    "@fuyu/base-dev": "safe-mode",
    "@ann/clock": "safe-mode",
  });

  assert.deepEqual(await runSafe("foundation"), {
    core: "running",
    "base-in": "running",
    "feat-in": "safe-mode",
    "@fuyu/base-desktop-widgets": "running",
    "@fuyu/weather": "safe-mode",
    "@fuyu/base-dev": "safe-mode",
    "@ann/clock": "safe-mode",
  });

  assert.deepEqual(await runSafe("minimal"), {
    core: "running",
    "base-in": "safe-mode",
    "feat-in": "safe-mode",
    "@fuyu/base-desktop-widgets": "safe-mode",
    "@fuyu/weather": "safe-mode",
    "@fuyu/base-dev": "safe-mode",
    "@ann/clock": "safe-mode",
  });
});

test("built-in and market plugins obey identical permission, experimental, service-scope and non-replaceable service checks", async () => {
  for (const coreSvc of ["accounts/v1", "commands/v1", "extensions.bridge/v1", "market/v1", "plugin-config/v1", "plugin-storage/v1", "plugin-windows/v1", "secrets/v1"]) {
    assert.ok(NON_REPLACEABLE_SERVICES.includes(coreSvc), `missing ${coreSvc} in NON_REPLACEABLE_SERVICES`);
  }

  const makeProbe = (pluginId) => `import { defineService } from "@fuyu/plugin-base/services";
const approvalsV1 = defineService("approvals/v1", { methods: {}, events: { changed: true } });
const systemControlV1 = defineService("system-control/v1", { methods: {}, events: { changed: true } });
const pointerMonitorV1 = defineService("pointer-monitor/v1", { methods: {}, events: { move: true } });
const selectionV1 = defineService("selection/v1", { methods: { get: true }, events: {} });
const rogueV1 = defineService("rogue/v1", { methods: { ping: true }, events: {} });
export const inject = ["commands", "windows"];
export function apply(ctx) {
  const outcomes = {};
  const tryRun = (key, fn) => {
    try {
      fn();
      outcomes[key] = "ok";
    } catch (err) {
      outcomes[key] = err.code;
    }
  };
  tryRun("approvals", () => ctx.services.get(approvalsV1).on("changed", () => {}));
  tryRun("system", () => ctx.services.get(systemControlV1).on("changed", () => {}));
  tryRun("pointer", () => ctx.services.get(pointerMonitorV1).on("move", () => {}));
  tryRun("experimental", () => ctx.services.get(selectionV1));
  tryRun("captureSelection", () => ctx.commands.register("grab", () => {}, { captureSelection: true }));
  tryRun("rogueProvide", () => ctx.services.provide(rogueV1, { ping: () => "x" }));
  outcomes.aboveFullscreenPromise = ctx.windows.create({ id: "w", title: "W", width: 200, height: 200, aboveFullscreen: true }).then(() => "ok", (err) => err.code);
  globalThis.__parityOutcomes[${JSON.stringify(pluginId)}] = outcomes;
}
`;

  globalThis.__parityOutcomes = {};
  const made = workspace({
    "app/builtins.json": JSON.stringify({
      format: 1,
      plugins: [
        {
          id: "prov",
          kind: "essential",
          root: "prov",
          host: "host.mjs",
          provides: ["approvals/v1", "system-control/v1", "pointer-monitor/v1", "selection/v1"],
        },
        { id: "bare-builtin", kind: "builtin", root: "bare", host: "host.mjs", provides: [] },
        {
          id: "declared-builtin",
          kind: "builtin",
          root: "decl",
          host: "host.mjs",
          provides: ["rogue/v1"],
          permissions: ["approvals:read", "system:read", "pointer:global", "selection:read", "windows:above-fullscreen"],
          experimental: ["selection/v1"],
        },
      ],
    }),
    "app/prov/host.mjs": `import { defineService } from "@fuyu/plugin-base/services";
export function apply(ctx) {
  ctx.services.provide(defineService("approvals/v1", { methods: {}, events: { changed: true } }), {});
  ctx.services.provide(defineService("system-control/v1", { methods: {}, events: { changed: true } }), {});
  ctx.services.provide(defineService("pointer-monitor/v1", { methods: {}, events: { move: true } }), {});
  ctx.services.provide(defineService("selection/v1", { methods: { get: true }, events: {} }), { get: () => ({ text: "" }) });
}
`,
    "app/bare/host.mjs": makeProbe("bare-builtin"),
    "app/decl/host.mjs": makeProbe("declared-builtin"),
    "data/plugins.yml": [
      '- id: "@fuyu/bare-market"\n  source: market\n  official: true\n',
      '- id: "@fuyu/declared-market"\n  source: dev\n  path: ../decl-market\n',
      '- id: "@fuyu/base-desktop-widgets"\n  source: market\n  official: true\n',
      '- id: "@fuyu/other-official"\n  source: market\n  official: true\n',
      '- id: "@fuyu/dev-widgets"\n  source: dev\n  path: ../dev-widgets\n',
      '- id: "@ann/hijack-widgets"\n  source: market\n',
    ].join(""),
    "data/packages/@fuyu/bare-market/package.json": pkgManifest("@fuyu/bare-market"),
    "data/packages/@fuyu/bare-market/icon.svg": "<svg/>",
    "data/packages/@fuyu/bare-market/host.mjs": makeProbe("@fuyu/bare-market"),
    "decl-market/package.json": pkgManifest("@fuyu/declared-market", {
      replaces: ["rogue/v1"],
      permissions: ["approvals:read", "system:read", "pointer:global", "selection:read", "windows:above-fullscreen"],
      experimental: ["selection/v1"],
    }),
    "decl-market/icon.svg": "<svg/>",
    "decl-market/host.mjs": makeProbe("@fuyu/declared-market"),
    "data/packages/@fuyu/base-desktop-widgets/package.json": pkgManifest("@fuyu/base-desktop-widgets", {
      provides: ["fuyu.desktop-widgets/v1"],
    }),
    "data/packages/@fuyu/base-desktop-widgets/icon.svg": "<svg/>",
    "data/packages/@fuyu/base-desktop-widgets/host.mjs": `import { defineService } from "@fuyu/plugin-base/services";
export function apply(ctx) {
  ctx.services.provide(defineService("fuyu.desktop-widgets/v1", { methods: { list: true }, events: {} }), { list: () => [] });
}
`,
    "data/packages/@fuyu/other-official/package.json": pkgManifest("@fuyu/other-official", {
      provides: ["fuyu.desktop-widgets/v1"],
    }),
    "data/packages/@fuyu/other-official/icon.svg": "<svg/>",
    "data/packages/@fuyu/other-official/host.mjs": `import { defineService } from "@fuyu/plugin-base/services";
export function apply(ctx) {
  ctx.services.provide(defineService("fuyu.desktop-widgets/v1", { methods: { list: true }, events: {} }), { list: () => ["wrong-owner"] });
}
`,
    "dev-widgets/package.json": pkgManifest("@fuyu/base-desktop-widgets", {
      provides: ["fuyu.desktop-widgets/v1"],
    }),
    "dev-widgets/icon.svg": "<svg/>",
    "dev-widgets/host.mjs": `import { defineService } from "@fuyu/plugin-base/services";
export function apply(ctx) {
  ctx.services.provide(defineService("fuyu.desktop-widgets/v1", { methods: { list: true }, events: {} }), { list: () => ["dev-hijack"] });
}
`,
    "data/packages/@ann/hijack-widgets/package.json": pkgManifest("@ann/hijack-widgets", {
      replaces: ["fuyu.desktop-widgets/v1"],
    }),
    "data/packages/@ann/hijack-widgets/icon.svg": "<svg/>",
    "data/packages/@ann/hijack-widgets/host.mjs": `import { defineService } from "@fuyu/plugin-base/services";
export function apply(ctx) {
  ctx.services.provide(defineService("fuyu.desktop-widgets/v1", { methods: { list: true }, events: {} }), { list: () => ["hijacked"] });
}
`,
  });
  cleanup.push(made.remove);

  const host = await startHost({
    dir: join(made.dir, "data"),
    builtins: join(made.dir, "app"),
    enableWorkerPool: false,
    memorySampling: false,
  });
  cleanup.push(() => host.stop());
  await host.settle();

  for (const outcomes of Object.values(globalThis.__parityOutcomes)) {
    outcomes.aboveFullscreen = await outcomes.aboveFullscreenPromise;
    delete outcomes.aboveFullscreenPromise;
  }

  const expectedDenied = {
    approvals: "permission-undeclared",
    system: "permission-undeclared",
    pointer: "permission-undeclared",
    experimental: "experimental-required",
    captureSelection: "permission-undeclared",
    rogueProvide: "service-scope",
    aboveFullscreen: "permission-undeclared",
  };
  assert.deepEqual(globalThis.__parityOutcomes["bare-builtin"], expectedDenied);
  assert.deepEqual(globalThis.__parityOutcomes["@fuyu/bare-market"], expectedDenied);

  const expectedAllowed = {
    approvals: "ok",
    system: "ok",
    pointer: "ok",
    experimental: "ok",
    captureSelection: "ok",
    rogueProvide: "ok",
    aboveFullscreen: "ok",
  };
  assert.deepEqual(globalThis.__parityOutcomes["declared-builtin"], expectedAllowed);
  assert.deepEqual(globalThis.__parityOutcomes["@fuyu/declared-market"], expectedAllowed);

  const byId = (id) => host.status().find((s) => s.id === id);
  assert.equal(byId("@fuyu/base-desktop-widgets")?.state, "running");
  assert.equal(byId("@fuyu/other-official")?.state, "failed");
  assert.match(byId("@fuyu/other-official")?.error ?? "", /cannot provide or replace it/);
  assert.equal(byId("@fuyu/dev-widgets")?.state, "failed");
  assert.match(byId("@fuyu/dev-widgets")?.error ?? "", /cannot provide or replace it/);
  assert.equal(byId("@ann/hijack-widgets")?.state, "failed");
  assert.equal(host.services().find((s) => s.name === "fuyu.desktop-widgets/v1")?.plugin, "@fuyu/base-desktop-widgets");
});
