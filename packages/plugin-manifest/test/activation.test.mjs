import assert from "node:assert/strict";
import { test } from "node:test";
import { activationOf, cronMatches, idleUnloadOf, manifestSchema, parseActivation, parseCron, parseIdleUnload, validateManifest } from "@fuyu/plugin-manifest";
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

test("event, uri and cron conditions parse, and malformed ones do not", () => {
  assert.deepEqual(parseActivation("event:system-context/v1#app"), { kind: "event", service: "system-context/v1", event: "app" });
  assert.deepEqual(parseActivation("uri:*"), { kind: "uri", path: "*" });
  assert.deepEqual(parseActivation("uri:ctx/switch"), { kind: "uri", path: "ctx/switch" });
  const cron = parseActivation("cron:*/15 9-18 * * 1-5");
  assert.equal(cron.kind, "cron");
  assert.equal(cron.cron, "*/15 9-18 * * 1-5");
  assert.deepEqual(cron.fields.minute, [0, 15, 30, 45]);
  assert.deepEqual(cron.fields.hour, [9, 10, 11, 12, 13, 14, 15, 16, 17, 18]);
  assert.deepEqual(cron.fields.weekday, [1, 2, 3, 4, 5]);
  for (const bad of ["event:system-context/v1", "event:system-context#app", "event:system-context/v1#", "uri:", "uri:/x", "uri:a//b", "cron:* * * *", "cron:60 * * * *", "cron:* * 0 * *", "cron:5-1 * * * *", "cron:*/0 * * * *"]) {
    assert.equal(parseActivation(bad), null, bad);
  }
});

test("cron fields read Sunday as 0 or 7 and match local times", () => {
  assert.deepEqual(parseCron("0 8 * * 7").weekday, [0]);
  assert.deepEqual(parseCron("0 8 * * 0,7").weekday, [0]);
  const fields = parseCron("30 8 1 * *");
  assert.ok(cronMatches(fields, new Date(2026, 11, 1, 8, 30)));
  assert.ok(!cronMatches(fields, new Date(2026, 11, 2, 8, 30)));
  assert.equal(parseCron(42), null);
});

test("event and uri conditions want their service or ctx.uri injected", () => {
  const missing = validateManifest(withApp((app) => {
    app.activation = ["event:system-context/v1#app", "uri:*", "cron:0 9 * * *"];
  }));
  assert.deepEqual(issues(missing, "errors"), []);
  assert.deepEqual(issues(missing, "warnings"), ["fuyu.activation[0]:activation-event", "fuyu.activation[1]:activation-uri"]);
  const wired = validateManifest(withApp((app) => {
    app.inject = { required: ["system-context/v1", "uri"] };
    app.activation = ["event:system-context/v1#app", "uri:*"];
  }));
  assert.deepEqual(issues(wired, "warnings"), []);
  const pattern = new RegExp(manifestSchema().properties.fuyu.properties.activation.items.pattern);
  for (const good of ["event:system-context/v1#app", "uri:*", "uri:ctx/switch", "cron:*/15 9-18 * * 1-5"]) assert.ok(pattern.test(good), good);
  for (const bad of ["event:system-context/v1", "uri:", "cron:* * *"]) assert.ok(!pattern.test(bad), bad);
});

test("idleUnload takes 5 minutes to 24 hours and only counts for a plugin that waits to start", () => {
  assert.equal(parseIdleUnload("15m"), 15);
  assert.equal(parseIdleUnload("2h"), 120);
  for (const bad of ["4m", "25h", "0m", "15", "15s", 15, null]) assert.equal(parseIdleUnload(bad), null, String(bad));
  assert.equal(idleUnloadOf({ activation: ["command:go"], idleUnload: "10m" }), 10);
  assert.equal(idleUnloadOf({ activation: ["startup"], idleUnload: "10m" }), null);
  assert.equal(idleUnloadOf({ idleUnload: "10m" }), null);
  const lazy = validateManifest(withApp((app) => {
    app.provides = ["someone.weather/v1"];
    app.activation = ["service:someone.weather/v1"];
    app.idleUnload = "30m";
  }));
  assert.deepEqual([...issues(lazy, "errors"), ...issues(lazy, "warnings")], []);
  const eager = validateManifest(withApp((app) => {
    app.idleUnload = "30m";
  }));
  assert.deepEqual(issues(eager, "warnings"), ["fuyu.idleUnload:idle-unload-startup"]);
  const wrong = validateManifest(withApp((app) => {
    app.idleUnload = "1m";
  }));
  assert.deepEqual(issues(wrong, "errors"), ["fuyu.idleUnload:idle-unload"]);
  const pattern = new RegExp(manifestSchema().properties.fuyu.properties.idleUnload.pattern);
  assert.ok(pattern.test("15m") && !pattern.test("15 m"));
});

test("extends: names a service someone else provides, and wakes the plugin when it is called", () => {
  assert.deepEqual(parseActivation("extends:search/v1"), { kind: "extends", service: "search/v1" });
  for (const bad of ["extends:search", "extends:", "extends:Search/v1"]) assert.equal(parseActivation(bad), null, bad);
  const other = validateManifest(withApp((app) => {
    app.activation = ["extends:search/v1", "extends:translator/v1"];
  }));
  assert.deepEqual([...issues(other, "errors"), ...issues(other, "warnings")], []);
  const own = validateManifest(withApp((app) => {
    app.provides = ["someone.weather/v1"];
    app.activation = ["extends:someone.weather/v1"];
  }));
  assert.deepEqual(issues(own, "errors"), ["fuyu.activation[0]:activation-extends"]);
  const pattern = new RegExp(manifestSchema().properties.fuyu.properties.activation.items.pattern);
  assert.ok(pattern.test("extends:screenshot.actions/v1"));
  assert.ok(!pattern.test("extends:search"));
});
