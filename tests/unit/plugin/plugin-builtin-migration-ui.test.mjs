import assert from "node:assert/strict";
import { test } from "node:test";
import { takePendingSection } from "../../../src/desktop/ui/lib/settings/sectionFocus.ts";
import {
  builtinDisplayName,
  builtinMigrationStatusKind,
  builtinSettingsPageFor,
  marketPluginStage1Migration,
  matchesStagedMigration,
  openBuiltinMigrationSettings,
  readStage1Migration,
  stagedBuiltinMigrations,
} from "../../../src/desktop/ui/windows/settings/pluginBuiltinMigration.ts";

test("readStage1Migration accepts all suppressed phases, classifies status copy kind, and maps built-in settings pages", () => {
  assert.deepEqual(readStage1Migration({ builtinId: "desktop-widgets", phase: "stage1-verified" }), {
    builtinId: "desktop-widgets",
    phase: "stage1-verified",
    kind: "ready",
    settingsPage: "appearance",
  });
  assert.deepEqual(readStage1Migration({ builtinId: "desktop-widgets", phase: "stage1-pending" }), {
    builtinId: "desktop-widgets",
    phase: "stage1-pending",
    kind: "preparing",
    settingsPage: "appearance",
  });
  assert.deepEqual(readStage1Migration({ builtinId: "desktop-widgets", phase: "stage1-invalid" }), {
    builtinId: "desktop-widgets",
    phase: "stage1-invalid",
    kind: "invalid",
    settingsPage: "appearance",
  });
  assert.deepEqual(readStage1Migration({ builtinId: "desktop-widgets", phase: "rolled-back" }), {
    builtinId: "desktop-widgets",
    phase: "rolled-back",
    kind: "rolledBack",
    settingsPage: "appearance",
  });
  assert.deepEqual(readStage1Migration({ builtinId: "desktop-widgets", phase: "waiting-package" }), {
    builtinId: "desktop-widgets",
    phase: "waiting-package",
    kind: "waiting",
    settingsPage: "appearance",
  });
  assert.equal(builtinMigrationStatusKind("untrusted-target"), "invalid");
  assert.equal(builtinMigrationStatusKind("config-corrupt"), "invalid");
  assert.equal(builtinMigrationStatusKind("held"), "waiting");
  assert.equal(readStage1Migration({ builtinId: "desktop-widgets", phase: "" }), null);
  assert.equal(readStage1Migration(null), null);
  assert.equal(builtinSettingsPageFor("desktop-widgets"), "appearance");
  assert.equal(builtinSettingsPageFor("unknown-builtin"), null);
});

test("marketPluginStage1Migration ignores uninstalled catalog items and stagedBuiltinMigrations skips already hosted plugins", () => {
  const uninstalled = {
    name: "@fuyu/base-desktop-widgets",
    installedVersion: null,
    pendingBuiltinMigration: { builtinId: "desktop-widgets", phase: "stage1-pending" },
  };
  assert.equal(marketPluginStage1Migration(uninstalled), null);
  assert.equal(
    marketPluginStage1Migration(
      {
        name: "@fuyu/base-desktop-widgets",
        installedVersion: "1.0.0",
        pendingBuiltinMigration: { builtinId: "desktop-widgets", phase: "stage1-verified" },
      },
      new Set(["@fuyu/base-desktop-widgets"]),
    ),
    null,
  );

  const snapshot = {
    plugins: [
      {
        name: "@fuyu/base-desktop-widgets",
        official: true,
        publisher: { github: "TixXin", official: true },
        displayName: { "zh-CN": "桌面组件", en: "Desktop widgets" },
        description: { "zh-CN": "桌面画布", en: "Desktop canvas" },
        categories: ["utilities"],
        installedVersion: "1.0.0",
        enabled: true,
        source: "market",
        pendingBuiltinMigration: { builtinId: "desktop-widgets", phase: "stage1-verified" },
        revoked: false,
        install: null,
        manual: null,
        autoUpdate: null,
      },
      {
        name: "@fuyu/weather",
        official: true,
        publisher: { github: "TixXin", official: true },
        displayName: { "zh-CN": "天气", en: "Weather" },
        description: { "zh-CN": "天气", en: "Weather" },
        categories: ["information"],
        installedVersion: "1.2.0",
        enabled: true,
        source: "market",
        revoked: false,
        install: null,
        manual: null,
        autoUpdate: null,
      },
    ],
    installed: [
      {
        id: "@fuyu/base-desktop-widgets",
        version: "1.0.0",
        source: "market",
        enabled: true,
        pendingBuiltinMigration: { builtinId: "desktop-widgets", phase: "stage1-verified" },
      },
      {
        id: "@fuyu/weather",
        version: "1.2.0",
        source: "market",
        enabled: true,
      },
    ],
    updatedAt: null,
    manualAllowed: false,
    error: null,
  };

  const stagedZh = stagedBuiltinMigrations(snapshot, new Set(["@fuyu/weather"]), "zh-CN");
  assert.equal(stagedZh.length, 1);
  assert.equal(stagedZh[0].id, "@fuyu/base-desktop-widgets");
  assert.equal(stagedZh[0].title, "桌面组件");
  assert.equal(stagedZh[0].builtinId, "desktop-widgets");
  assert.equal(stagedZh[0].settingsPage, "appearance");
  assert.equal(matchesStagedMigration(stagedZh[0], "桌面组件", "desktop"), true);
  assert.equal(matchesStagedMigration(stagedZh[0], "桌面组件", "桌面"), true);
  assert.equal(matchesStagedMigration(stagedZh[0], "桌面组件", "pomodoro"), false);

  assert.deepEqual(
    stagedBuiltinMigrations(snapshot, new Set(["@fuyu/weather", "@fuyu/base-desktop-widgets"]), "en"),
    [],
  );
});

test("openBuiltinMigrationSettings focuses the built-in section and navigates to its settings category", () => {
  const opened = [];
  assert.equal(openBuiltinMigrationSettings("desktop-widgets", (page) => opened.push(page)), true);
  assert.deepEqual(opened, ["appearance"]);
  assert.equal(takePendingSection("desktop-widgets"), true);
  assert.equal(builtinDisplayName("desktop-widgets", { "desktop-widgets": "桌面组件" }, "fallback"), "桌面组件");
  assert.equal(openBuiltinMigrationSettings("non-existent", (page) => opened.push(page)), false);
});
