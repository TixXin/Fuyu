import assert from "node:assert/strict";
import test from "node:test";
import {
  allowedDesktopMaterials,
  coerceConfigFieldValue,
  extractConfigSchemaFields,
  resolveEffectiveDesktopMaterial,
} from "../../../src/desktop/ui/windows/desktop-widgets/configSchemaFields.ts";
import {
  builtinWidgetIdsFromManifest,
  starterDesktopWidgetsFromManifest,
} from "../../../src/desktop/ui/features/desktop-widgets/manifestCatalog.ts";
import { islandFeaturesFromBuiltins } from "../../../src/desktop/ui/windows/desktop-widgets/runnerFeatures.ts";
import {
  BASE_DESKTOP_WIDGETS_ID,
  installAndEnableBaseDesktopWidgets,
  shouldShowDesktopWidgetsInstallRow,
} from "../../../src/desktop/ui/windows/settings/sections/desktopFormsInstall.ts";

test("allowCustomBackdrop restricts allowed materials and coerces disallowed saved backdrops", () => {
  assert.deepEqual(allowedDesktopMaterials(undefined), ["solid", "liquid-glass", "image", "frameless"]);
  assert.deepEqual(allowedDesktopMaterials(true), ["solid", "liquid-glass", "image", "frameless"]);
  assert.deepEqual(allowedDesktopMaterials(false), ["solid", "frameless"]);

  assert.equal(
    resolveEffectiveDesktopMaterial({
      itemMaterial: "image",
      defaultMaterial: "solid",
      chromeLocked: false,
      allowCustomBackdrop: true,
    }),
    "image",
  );
  assert.equal(
    resolveEffectiveDesktopMaterial({
      itemMaterial: "image",
      defaultMaterial: "solid",
      chromeLocked: false,
      allowCustomBackdrop: false,
    }),
    "solid",
  );
  assert.equal(
    resolveEffectiveDesktopMaterial({
      itemMaterial: "liquid-glass",
      defaultMaterial: "frameless",
      chromeLocked: false,
      allowCustomBackdrop: false,
    }),
    "frameless",
  );
  assert.equal(
    resolveEffectiveDesktopMaterial({
      itemMaterial: undefined,
      defaultMaterial: "liquid-glass",
      chromeLocked: false,
      allowCustomBackdrop: false,
    }),
    "solid",
  );
  assert.equal(
    resolveEffectiveDesktopMaterial({
      itemMaterial: "solid",
      defaultMaterial: "frameless",
      chromeLocked: true,
      allowCustomBackdrop: true,
    }),
    "frameless",
  );
});

test("extractConfigSchemaFields renders >8 properties across all JSON Schema types and skips secrets", () => {
  const schema = {
    type: "object",
    properties: {
      apiKey: { type: "string", format: "secret", title: "API Key" },
      showHeader: { type: "boolean", title: "Show Header", default: true },
      unit: { type: "string", enum: ["c", "f"], title: "Unit", default: "c" },
      city: { type: "string", title: "City", maxLength: 12, default: "Shanghai" },
      refreshMin: { type: "integer", title: "Refresh", minimum: 1, maximum: 60, default: 15 },
      opacityScale: { type: "number", title: "Scale", minimum: 0.2, maximum: 2.0, multipleOf: 0.1, default: 1.0 },
      tags: { type: "array", title: "Tags", items: { type: "string" }, maxItems: 3, default: ["work"] },
      thresholds: {
        type: "object",
        title: "Thresholds",
        properties: {
          warn: { type: "number", title: "Warn", minimum: 0, maximum: 100, default: 70 },
          crit: { type: "integer", title: "Crit", minimum: 0, maximum: 100, default: 90 },
          mute: { type: "boolean", title: "Mute", default: false },
        },
      },
      extra1: { type: "string", title: "Extra 1" },
      extra2: { type: "string", title: "Extra 2" },
      extra3: { type: "number", title: "Extra 3" },
      extra4: { type: "boolean", title: "Extra 4" },
    },
  };

  const fields = extractConfigSchemaFields(schema);
  assert.equal(fields.some((f) => f.key === "apiKey"), false, "secret fields must be skipped");
  assert.equal(fields.length, 11, "must not truncate at 8 fields");

  const byKey = Object.fromEntries(fields.map((f) => [f.key, f]));
  assert.equal(byKey.showHeader.kind, "boolean");
  assert.equal(byKey.unit.kind, "enum");
  assert.equal(byKey.city.kind, "string");
  assert.equal(byKey.refreshMin.kind, "integer");
  assert.equal(byKey.opacityScale.kind, "number");
  assert.equal(byKey.tags.kind, "array");
  assert.equal(byKey.thresholds.kind, "object");
  assert.equal(byKey.thresholds.subFields.length, 3);

  assert.deepEqual(coerceConfigFieldValue(byKey.city, "0123456789abcdef"), { ok: true, value: "0123456789ab" });
  assert.deepEqual(coerceConfigFieldValue(byKey.refreshMin, "42.9"), { ok: true, value: 42 });
  assert.deepEqual(coerceConfigFieldValue(byKey.refreshMin, "999"), { ok: true, value: 60 });
  assert.deepEqual(coerceConfigFieldValue(byKey.refreshMin, "-5"), { ok: true, value: 1 });
  assert.deepEqual(coerceConfigFieldValue(byKey.refreshMin, "not-a-number"), { ok: false });
  assert.deepEqual(coerceConfigFieldValue(byKey.tags, "alpha, beta, gamma, delta"), {
    ok: true,
    value: ["alpha", "beta", "gamma"],
  });
});

test("manifestCatalog dynamically derives starter widgets, builtin widget IDs, and island runner features", () => {
  const starters = starterDesktopWidgetsFromManifest();
  assert.deepEqual(
    starters.map((s) => s.id),
    ["todos", "next-meeting", "month-calendar", "weather", "timer", "system-status", "music", "lyrics"],
  );
  const allIds = builtinWidgetIdsFromManifest();
  assert.equal(allIds.has("todos"), true);
  assert.equal(allIds.has("usage:claudeCode"), true);
  assert.equal(allIds.has("year-progress"), true);

  const features = islandFeaturesFromBuiltins([
    { id: "todos", kind: "builtin", enabled: true, background: [], config: {} },
    { id: "calendar", kind: "builtin", enabled: false, background: [], config: {} },
    { id: "timer", kind: "builtin", enabled: true, background: [], config: {} },
    { id: "messages", kind: "builtin", enabled: true, background: [], config: { wechat: true } },
  ]);
  assert.equal(features.todo, true);
  assert.equal(features.calendar, false);
  assert.equal(features.timer, true);
  assert.equal(features.wechat, true);
});

test("DesktopForms install row appears only when base-desktop-widgets is uninstalled with no builtin fallback, and auto-enables after install", async () => {
  assert.equal(
    shouldShowDesktopWidgetsInstallRow({
      formRowCount: 1,
      builtins: [{ id: "desktop-widgets", kind: "builtin", enabled: false, retired: true, background: [], config: {} }],
      builtinsSettled: true,
      installedPluginIds: new Set(),
      dormantPluginIds: new Set(),
    }),
    false,
  );
  assert.equal(
    shouldShowDesktopWidgetsInstallRow({
      formRowCount: 0,
      builtins: [{ id: "desktop-widgets", kind: "builtin", enabled: false, background: [], config: {} }],
      builtinsSettled: true,
      installedPluginIds: new Set(),
      dormantPluginIds: new Set(),
    }),
    false,
  );
  assert.equal(
    shouldShowDesktopWidgetsInstallRow({
      formRowCount: 0,
      builtins: [{ id: "desktop-widgets", kind: "builtin", enabled: false, retired: true, background: [], config: {} }],
      builtinsSettled: true,
      installedPluginIds: new Set(),
      dormantPluginIds: new Set(),
    }),
    true,
  );
  assert.equal(
    shouldShowDesktopWidgetsInstallRow({
      formRowCount: 0,
      builtins: [],
      builtinsSettled: true,
      installedPluginIds: new Set([BASE_DESKTOP_WIDGETS_ID]),
      dormantPluginIds: new Set(),
    }),
    false,
  );

  let refreshed = 0;
  const installedCalls = [];
  let savedState = { enabled: false, monitorKey: "0,0:1920x1080", locked: false, opacity: 84, widgets: [{ id: "todos", size: "m", x: 32, y: 32 }] };
  const nativeCalls = [];

  await installAndEnableBaseDesktopWidgets({
    installMarket: async (params) => {
      installedCalls.push(params);
      if (installedCalls.length === 1) {
        const err = new Error("Market index is not available");
        err.code = "no-index";
        throw err;
      }
      return { id: BASE_DESKTOP_WIDGETS_ID };
    },
    refreshMarket: async () => {
      refreshed += 1;
    },
    saveDesktopWidgets: (updater) => {
      savedState = updater(savedState);
      return savedState;
    },
    enableNativeDesktopWidgets: async (open, monitorKey, monitorKeys) => {
      nativeCalls.push({ open, monitorKey, monitorKeys });
    },
  });

  assert.equal(refreshed, 1);
  assert.equal(installedCalls.length, 2);
  assert.equal(savedState.enabled, true);
  assert.equal(nativeCalls.length, 1);
  assert.equal(nativeCalls[0].open, true);
});
