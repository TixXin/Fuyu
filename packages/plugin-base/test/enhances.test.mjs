import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { validateManifest } from "@fuyu/plugin-manifest";
import { startHost } from "../src/host/index.mjs";
import { until, workspace } from "./workspace.mjs";

const EXAMPLES = fileURLToPath(new URL("../examples/enhances", import.meta.url));
const BASE_DIR = join(EXAMPLES, "focus-base");
const BADGE_DIR = join(EXAMPLES, "focus-badge");

function byId(host, id) {
  return host.status().find((item) => item.id === id);
}

async function untilAsync(check, ms = 5000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (await check()) return true;
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
  return Boolean(await check());
}

test("example foundation and enhancement plugins both pass manifest validation", () => {
  const basePkg = JSON.parse(readFileSync(join(BASE_DIR, "package.json"), "utf8"));
  const badgePkg = JSON.parse(readFileSync(join(BADGE_DIR, "package.json"), "utf8"));
  const baseCheck = validateManifest(basePkg);
  const badgeCheck = validateManifest(badgePkg);
  assert.equal(baseCheck.ok, true, JSON.stringify(baseCheck.errors));
  assert.equal(badgeCheck.ok, true, JSON.stringify(badgeCheck.errors));
  assert.deepEqual(badgePkg.fuyu.enhances, { "@example/focus-base": "^1.0.0" });
});

test("real foundation + enhances pair degrades gracefully when foundation is disabled and recovers when re-enabled", async (t) => {
  const ws = workspace({});
  t.after(() => ws.remove());
  const hardManifest = JSON.stringify({
    name: "@example/focus-hard",
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: "github:example/focus-hard",
    engines: { fuyu: ">=0.3.18-beta.1" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": "硬依赖示例", en: "Hard Dep Example" },
      description: { "zh-CN": "强依赖基座", en: "Requires foundation" },
      icon: "icon.svg",
      categories: ["productivity"],
      host: "host.mjs",
      requires: { "@example/focus-base": "^1.0.0" },
    },
  });
  ws.write({
    "app/hard/package.json": hardManifest,
    "app/hard/icon.svg": "<svg xmlns='http://www.w3.org/2000/svg'/>",
    "app/hard/host.mjs": "export const name = 'hard'; export function apply() {}\n",
  });
  const writeConfig = (baseDisabled) => {
    const lines = [
      '- id: "@example/focus-base"',
      "  source: dev",
      `  path: ${JSON.stringify(BASE_DIR)}`,
      ...(baseDisabled ? ["  disabled: true"] : []),
      '- id: "@example/focus-badge"',
      "  source: dev",
      `  path: ${JSON.stringify(BADGE_DIR)}`,
      '- id: "@example/focus-hard"',
      "  source: dev",
      "  path: ../app/hard",
      "",
    ];
    ws.write({ "data/plugins.yml": lines.join("\n") });
  };
  writeConfig(false);

  const host = await startHost({ dir: join(ws.dir, "data"), watch: true, enableWorkerPool: false, memorySampling: false });
  t.after(() => host.stop());
  await host.settle();

  assert.ok(await until(() => byId(host, "@example/focus-base")?.state === "running"), JSON.stringify(host.status()));
  assert.ok(await until(() => byId(host, "@example/focus-badge")?.state === "running"), JSON.stringify(host.status()));
  assert.ok(await until(() => byId(host, "@example/focus-hard")?.state === "running"), JSON.stringify(host.status()));
  assert.ok(await until(() => byId(host, "@example/focus-badge")?.enhances?.[0]?.active === true), JSON.stringify(byId(host, "@example/focus-badge")));

  assert.deepEqual(byId(host, "@example/focus-hard").requires, { "@example/focus-base": "^1.0.0" });
  assert.deepEqual(byId(host, "@example/focus-badge").enhances, [
    { id: "@example/focus-base", range: "^1.0.0", found: "1.0.0", off: false, active: true },
  ]);

  assert.ok(
    await untilAsync(async () => (await host.ctx.clients.call("@example/focus-badge", "state", {}, "island"))?.mode === "enhanced"),
    "enhancement plugin should report enhanced mode while foundation is active",
  );
  const enhancedState = await host.ctx.clients.call("@example/focus-badge", "state", {}, "island");
  assert.equal(enhancedState.enhanced, true);
  assert.equal(enhancedState.baseSummary?.label, "Deep Work");

  const baseDiag = host.diagnose("@example/focus-base");
  assert.ok(baseDiag?.usedBy.some((item) => item.plugin === "@example/focus-hard" && item.required === true), JSON.stringify(baseDiag));
  assert.ok(baseDiag?.usedBy.some((item) => item.plugin === "@example/focus-badge" && item.required === false), JSON.stringify(baseDiag));

  writeConfig(true);
  assert.ok(await until(() => byId(host, "@example/focus-base")?.state === "disabled"), JSON.stringify(host.status()));
  assert.ok(await until(() => byId(host, "@example/focus-hard")?.state === "waiting"), "hard dependent stops waiting when foundation is disabled");
  assert.ok(await until(() => byId(host, "@example/focus-badge")?.enhances?.[0]?.active === false), JSON.stringify(byId(host, "@example/focus-badge")));
  assert.equal(byId(host, "@example/focus-badge").state, "running");
  assert.deepEqual(byId(host, "@example/focus-badge").enhances, [
    { id: "@example/focus-base", range: "^1.0.0", found: "1.0.0", off: true, active: false },
  ]);

  assert.ok(
    await untilAsync(async () => (await host.ctx.clients.call("@example/focus-badge", "state", {}, "island"))?.mode === "base"),
    "enhancement plugin should fall back to base mode while foundation is disabled",
  );
  const degradedState = await host.ctx.clients.call("@example/focus-badge", "state", {}, "island");
  assert.equal(degradedState.core, "badge-ready");
  assert.equal(degradedState.enhanced, false);
  assert.equal(degradedState.baseSummary, null);

  writeConfig(false);
  assert.ok(await until(() => byId(host, "@example/focus-base")?.state === "running"), JSON.stringify(host.status()));
  assert.ok(await until(() => byId(host, "@example/focus-hard")?.state === "running"), "hard dependent resumes when foundation comes back");
  assert.ok(await until(() => byId(host, "@example/focus-badge")?.enhances?.[0]?.active === true), JSON.stringify(byId(host, "@example/focus-badge")));
  assert.ok(
    await untilAsync(async () => (await host.ctx.clients.call("@example/focus-badge", "state", {}, "island"))?.mode === "enhanced"),
    "enhancement plugin should restore enhanced mode once foundation is back",
  );
});

test("enhances plugin still runs when foundation is absent or incompatible", async (t) => {
  const ws = workspace({});
  t.after(() => ws.remove());
  const oldBase = JSON.stringify({
    name: "@example/focus-base",
    version: "0.5.0",
    type: "module",
    license: "MIT",
    repository: "github:example/focus-base",
    engines: { fuyu: ">=0.3.18-beta.1" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": "旧基座", en: "Old Base" },
      description: { "zh-CN": "旧版本", en: "Old version" },
      icon: "icon.svg",
      categories: ["productivity"],
      host: "host.mjs",
    },
  });
  ws.write({
    "app/old-base/package.json": oldBase,
    "app/old-base/icon.svg": "<svg xmlns='http://www.w3.org/2000/svg'/>",
    "app/old-base/host.mjs": "export const name = 'old-base'; export function apply() {}\n",
    "data/plugins.yml": [
      '- id: "@example/focus-badge"',
      "  source: dev",
      `  path: ${JSON.stringify(BADGE_DIR)}`,
      "",
    ].join("\n"),
  });

  const host = await startHost({ dir: join(ws.dir, "data"), watch: true, enableWorkerPool: false, memorySampling: false });
  t.after(() => host.stop());
  await host.settle();

  const alone = byId(host, "@example/focus-badge");
  assert.equal(alone.state, "running");
  assert.deepEqual(alone.enhances, [{ id: "@example/focus-base", range: "^1.0.0", found: null, off: false, active: false }]);

  ws.write({
    "data/plugins.yml": [
      '- id: "@example/focus-base"',
      "  source: dev",
      "  path: ../app/old-base",
      '- id: "@example/focus-badge"',
      "  source: dev",
      `  path: ${JSON.stringify(BADGE_DIR)}`,
      "",
    ].join("\n"),
  });
  assert.ok(await until(() => byId(host, "@example/focus-badge")?.enhances?.[0]?.found === "0.5.0"), JSON.stringify(byId(host, "@example/focus-badge")));
  assert.equal(byId(host, "@example/focus-badge").state, "running");
  assert.equal(byId(host, "@example/focus-badge").enhances[0].active, false);
});
