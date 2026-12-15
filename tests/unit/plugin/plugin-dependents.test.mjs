import test from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { findPluginDependents, hasPluginDependents } from "../../../src/desktop/ui/windows/settings/pluginDependents.ts";
import { missingRequiredPlugins, normalizeDependencyMap } from "../../../src/desktop/ui/features/updater/host/marketDependencies.mjs";
import { readInstalledPackages } from "../../../src/desktop/ui/features/updater/host/marketStore.mjs";
import { getMarketPluginDetails } from "../../../src/desktop/ui/features/updater/host/marketDetails.mjs";

test("findPluginDependents separates hard requires and soft enhances for disable vs uninstall", () => {
  const candidates = [
    { id: "@fuyu/base", title: "Base", enabled: true },
    { id: "@fuyu/hard-on", title: "Hard On", enabled: true, requires: { "@fuyu/base": "^1.0.0" } },
    { id: "@fuyu/hard-off", title: "Hard Off", enabled: false, requires: { "@fuyu/base": "^1.0.0" } },
    { id: "@fuyu/soft-on", title: "Soft On", enabled: true, enhances: { "@fuyu/base": "^1.0.0" } },
    { id: "@fuyu/soft-off", title: "Soft Off", enabled: false, enhances: { "@fuyu/base": "^1.0.0" } },
    { id: "@fuyu/both", title: "Both", enabled: true, requires: { "@fuyu/base": "^1.0.0" }, enhances: { "@fuyu/base": "^1.0.0" } },
    { id: "@fuyu/other", title: "Other", enabled: true, enhances: { "@fuyu/else": "^1.0.0" } },
  ];

  const onDisable = findPluginDependents("@fuyu/base", candidates, "disable");
  assert.equal(hasPluginDependents(onDisable), true);
  assert.deepEqual(onDisable.required.map((item) => item.id), ["@fuyu/both", "@fuyu/hard-on"]);
  assert.deepEqual(onDisable.enhanced.map((item) => item.id), ["@fuyu/soft-on"]);

  const onUninstall = findPluginDependents("@fuyu/base", candidates, "uninstall");
  assert.deepEqual(onUninstall.required.map((item) => [item.id, item.enabled]), [
    ["@fuyu/both", true],
    ["@fuyu/hard-on", true],
    ["@fuyu/hard-off", false],
  ]);
  assert.deepEqual(onUninstall.enhanced.map((item) => [item.id, item.enabled]), [
    ["@fuyu/soft-on", true],
    ["@fuyu/soft-off", false],
  ]);

  const leaf = findPluginDependents("@fuyu/other", candidates, "uninstall");
  assert.equal(hasPluginDependents(leaf), false);
});

test("marketStore and marketDetails expose requires and enhances from installed packages", async (t) => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-enhances-market-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const pkgDir = join(root, "packages", "@example", "focus-badge");
  const dataDir = join(root, "data");
  mkdirSync(pkgDir, { recursive: true });
  mkdirSync(dataDir, { recursive: true });
  writeFileSync(
    join(root, "plugins.yml"),
    '- id: "@example/focus-badge"\n  source: market\n  disabled: false\n',
    "utf8",
  );
  writeFileSync(
    join(pkgDir, "package.json"),
    JSON.stringify({
      name: "@example/focus-badge",
      version: "1.0.0",
      type: "module",
      license: "MIT",
      repository: "github:example/focus-badge",
      engines: { fuyu: ">=0.3.18-beta.1" },
      fuyu: {
        manifest: 1,
        displayName: { "zh-CN": "徽章", en: "Badge" },
        description: { "zh-CN": "增强示例", en: "Enhances example" },
        icon: "icon.svg",
        categories: ["productivity"],
        requires: { "@example/core": "^1.0.0" },
        enhances: { "@example/focus-base": "^1.0.0" },
      },
    }),
    "utf8",
  );

  const installed = readInstalledPackages(root);
  assert.equal(installed.length, 1);
  assert.deepEqual(installed[0].requires, { "@example/core": "^1.0.0" });
  assert.deepEqual(installed[0].enhances, { "@example/focus-base": "^1.0.0" });

  const details = await getMarketPluginDetails(
    { name: "@example/focus-badge", locale: "zh-CN" },
    { dataDir, pluginsDir: root, appVersion: "0.3.18-beta.1", platform: "macos", trust: { index: [], revocation: [] }, doc: null, revocations: [] },
  );
  assert.deepEqual(details.requires, { "@example/core": "^1.0.0" });
  assert.deepEqual(details.enhances, { "@example/focus-base": "^1.0.0" });
});

test("missingRequiredPlugins detects absent or incompatible hard dependencies", () => {
  assert.deepEqual(normalizeDependencyMap({ " @a/b ": " ^1.0.0 ", "": "^1.0.0" }), { "@a/b": "^1.0.0" });
  const installed = new Map([
    ["@a/ok", { version: "1.2.0" }],
    ["@a/old", { version: "0.9.0" }],
  ]);
  const missing = missingRequiredPlugins(
    { "@a/ok": "^1.0.0", "@a/old": "^1.0.0", "@a/gone": "^2.0.0" },
    installed,
  );
  assert.deepEqual(missing, ["@a/old", "@a/gone"]);
});
