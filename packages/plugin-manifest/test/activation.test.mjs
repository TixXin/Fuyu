import assert from "node:assert/strict";
import { test } from "node:test";
import { activationOf, manifestSchema, parseActivation, validateManifest } from "@fuyu/plugin-manifest";
import { withApp } from "./fixtures.mjs";

const issues = (result, key) => result[key].map((issue) => `${issue.path}:${issue.code}`);

test("each kind of condition parses, and anything else does not", () => {
  assert.deepEqual(parseActivation("startup"), { kind: "startup" });
  assert.deepEqual(parseActivation("service:weather/v1"), { kind: "service", service: "weather/v1" });
  assert.deepEqual(parseActivation("command:weather.refresh"), { kind: "command", command: "weather.refresh" });
  assert.deepEqual(parseActivation("window:island"), { kind: "window", window: "island" });
  assert.deepEqual(parseActivation("schedule:30m"), { kind: "schedule", minutes: 30 });
  assert.deepEqual(parseActivation("schedule:2h"), { kind: "schedule", minutes: 120 });
  for (const bad of ["", "later", "service:weather", "window:Island", "schedule:0m", "schedule:25h", "schedule:30s", "command:", 3, null]) assert.equal(parseActivation(bad), null, String(bad));
});

test("activationOf gives the conditions only when the plugin waits for one", () => {
  assert.equal(activationOf({}), null);
  assert.equal(activationOf({ activation: ["startup", "window:island"] }), null);
  assert.deepEqual(activationOf({ activation: ["service:weather/v1", "schedule:1h"] }), [{ kind: "service", service: "weather/v1" }, { kind: "schedule", minutes: 60 }]);
});

test("the manifest accepts conditions that point at what the plugin declares", () => {
  const result = validateManifest(withApp((app) => {
    app.provides = ["someone.weather/v1"];
    app.activation = ["service:someone.weather/v1", "command:weather.refresh", "window:island", "schedule:30m"];
  }));
  assert.deepEqual(issues(result, "errors"), []);
  assert.deepEqual(issues(result, "warnings"), []);
});

test("the manifest rejects conditions that can never fire and warns about ones that do nothing", () => {
  const result = validateManifest(withApp((app) => {
    app.activation = ["service:traffic/v1", "command:nope", "window:clipboard", "later", "window:clipboard"];
  }));
  assert.deepEqual(issues(result, "errors"), [
    "fuyu.activation[0]:activation-service",
    "fuyu.activation[1]:activation-command",
    "fuyu.activation[3]:activation",
    "fuyu.activation[4]:duplicate",
  ]);
  assert.deepEqual(issues(result, "warnings"), ["fuyu.activation[2]:activation-window"]);
  assert.deepEqual(issues(validateManifest(withApp((app) => (app.activation = []))), "errors"), ["fuyu.activation:empty"]);
  assert.deepEqual(issues(validateManifest(withApp((app) => (app.activation = "startup"))), "errors"), ["fuyu.activation:type"]);
  assert.deepEqual(issues(validateManifest(withApp((app) => (app.activation = ["startup", "window:island"]))), "warnings"), ["fuyu.activation:activation-startup"]);
});

test("the JSON schema knows the field and the same condition shapes", () => {
  const field = manifestSchema().properties.fuyu.properties.activation;
  const pattern = new RegExp(field.items.pattern);
  for (const good of ["startup", "service:weather/v1", "command:weather.refresh", "window:island", "schedule:2h"]) assert.ok(pattern.test(good), good);
  for (const bad of ["later", "service:weather", "schedule:30s"]) assert.ok(!pattern.test(bad), bad);
  assert.equal(field.minItems, 1);
});
