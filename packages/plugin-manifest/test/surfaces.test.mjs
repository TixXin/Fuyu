import assert from "node:assert/strict";
import { test } from "node:test";
import { APP_FIELDS, PLUGIN_SURFACES, manifestSchema, validateManifest } from "@fuyu/plugin-manifest";
import { withApp } from "./fixtures.mjs";

test("validateManifest accepts fuyu.surfaces: [\"macos-widget\"] and exposes it in schema", () => {
  assert.deepEqual(PLUGIN_SURFACES, ["macos-widget"]);
  assert.ok(APP_FIELDS.includes("surfaces"));

  const valid = validateManifest(
    withApp((app) => {
      app.surfaces = ["macos-widget"];
    }),
  );
  assert.equal(valid.ok, true, JSON.stringify(valid.errors));
  assert.deepEqual(valid.app.surfaces, ["macos-widget"]);
  assert.deepEqual(valid.warnings, []);

  const schema = manifestSchema();
  assert.deepEqual(schema.properties.fuyu.properties.surfaces.items.enum, ["macos-widget"]);
});

test("validateManifest rejects unknown or malformed surfaces and warns on duplicates", () => {
  const unknown = validateManifest(
    withApp((app) => {
      app.surfaces = ["ios-lockscreen"];
    }),
  );
  assert.equal(unknown.ok, false);
  assert.ok(unknown.errors.some((issue) => issue.path === "fuyu.surfaces[0]"));

  const nonArray = validateManifest(
    withApp((app) => {
      app.surfaces = "macos-widget";
    }),
  );
  assert.equal(nonArray.ok, false);
  assert.ok(nonArray.errors.some((issue) => issue.path === "fuyu.surfaces"));

  const dup = validateManifest(
    withApp((app) => {
      app.surfaces = ["macos-widget", "macos-widget"];
    }),
  );
  assert.equal(dup.ok, true);
  assert.ok(dup.warnings.some((issue) => issue.path === "fuyu.surfaces" && issue.code === "duplicate"));
});

test("validateManifest validates command-level surfaces against top-level fuyu.surfaces", () => {
  const validCmdSurface = validateManifest(
    withApp((app) => {
      app.surfaces = ["macos-widget"];
      app.commands = [{ id: "weather.refresh", title: { "zh-CN": "刷新", en: "Refresh" }, surfaces: ["macos-widget"] }];
    }),
  );
  assert.equal(validCmdSurface.ok, true, JSON.stringify(validCmdSurface.errors));

  const missingTopSurface = validateManifest(
    withApp((app) => {
      delete app.surfaces;
      app.commands = [{ id: "weather.refresh", title: { "zh-CN": "刷新", en: "Refresh" }, surfaces: ["macos-widget"] }];
    }),
  );
  assert.equal(missingTopSurface.ok, false);
  assert.ok(missingTopSurface.errors.some((issue) => issue.path === "fuyu.commands[0].surfaces" && issue.code === "command-surface-undeclared"));

  const invalidCmdSurface = validateManifest(
    withApp((app) => {
      app.surfaces = ["macos-widget"];
      app.commands = [{ id: "weather.refresh", title: { "zh-CN": "刷新", en: "Refresh" }, surfaces: ["lock-screen"] }];
    }),
  );
  assert.equal(invalidCmdSurface.ok, false);
  assert.ok(invalidCmdSurface.errors.some((issue) => issue.path === "fuyu.commands[0].surfaces[0]"));

  const schema = manifestSchema();
  assert.deepEqual(schema.properties.fuyu.properties.commands.items.properties.surfaces.items.enum, ["macos-widget"]);
});
