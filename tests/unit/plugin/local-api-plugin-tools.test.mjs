import assert from "node:assert/strict";
import test from "node:test";
import { afterSwitch, normalizePluginTools, toolEnabled, toolKeysOf, toolKeysValue, toolSwitch } from "../../../src/desktop/ui/features/local-api/pluginTools.ts";

test("the settings list keeps only tools it can switch, with a title in both languages", () => {
  const tools = normalizePluginTools({
    tools: [
      { key: "@fuyu/weather/forecast", name: "fuyu_weather__forecast", plugin: "@fuyu/weather", pluginName: "天气", tool: "forecast", title: { en: "Forecast" }, description: "Weather.", readOnly: true, official: true, enabled: true },
      { key: "x/y", name: "x__y", plugin: "x", tool: "y" },
      { name: "no_key__z", plugin: "x" },
      "junk",
    ],
  });
  assert.deepEqual(tools.map((tool) => tool.key), ["@fuyu/weather/forecast", "x/y"]);
  assert.deepEqual(tools[0].title, { "zh-CN": "Forecast", en: "Forecast" });
  assert.equal(tools[1].pluginName, "x", "a plugin without a display name shows its id");
  assert.deepEqual(tools[1].title, { "zh-CN": "y", en: "y" });
  assert.deepEqual(tools.map((tool) => tool.official), [true, false], "a tool counts as official only when Fuyu says so");
  assert.deepEqual(normalizePluginTools(null), []);
});

test("switching a tool off and on again keeps the stored list small and stable", () => {
  assert.deepEqual(toolKeysOf(undefined), []);
  assert.deepEqual(toolKeysOf("not json"), []);
  const once = toolKeysValue([], "b/x", true);
  assert.equal(once, '["b/x"]');
  const twice = toolKeysValue(toolKeysOf(once), "a/y", true);
  assert.equal(twice, '["a/y","b/x"]', "sorted, so the same choice always writes the same text");
  assert.equal(toolKeysValue(toolKeysOf(twice), "a/y", true), twice, "listing twice does not add it twice");
  assert.equal(toolKeysValue(["b/x"], "b/x", false), null, "an empty list clears the setting instead of storing []");
});

test("official tools start on, other plugins' tools start off, and each switch is stored where it belongs", () => {
  const official = { key: "@fuyu/weather/forecast", official: true };
  const other = { key: "@ann/tools/run", official: false };
  const none = { off: [], on: [] };
  assert.deepEqual([toolEnabled(official, none), toolEnabled(other, none)], [true, false]);
  assert.deepEqual(toolSwitch(official, none, false), [["toolsOff", '["@fuyu/weather/forecast"]']]);
  assert.deepEqual(toolSwitch(official, { off: [official.key], on: [] }, true), [["toolsOff", null]]);
  assert.deepEqual(toolSwitch(other, none, true), [["toolsOn", '["@ann/tools/run"]']]);
  assert.deepEqual(toolSwitch(other, { off: [], on: [other.key] }, false), [["toolsOn", null]]);
  const once = { off: [other.key], on: [] };
  assert.equal(toolEnabled(other, { off: [other.key], on: [other.key] }), false);
  assert.deepEqual(toolSwitch(other, once, true), [["toolsOff", null], ["toolsOn", '["@ann/tools/run"]']], "one switched off by an earlier version can be switched on again");
});

test("two switches flipped in a row both stay, because the second starts from what the first will leave", () => {
  const [first, second] = [{ key: "@ann/a/run", official: false }, { key: "@ann/b/run", official: false }];
  const none = { off: [], on: [] };
  const between = afterSwitch(none, toolSwitch(first, none, true));
  assert.deepEqual(between, { off: [], on: ["@ann/a/run"] });
  assert.deepEqual(toolSwitch(second, between, true), [["toolsOn", '["@ann/a/run","@ann/b/run"]']]);
  assert.deepEqual(afterSwitch({ off: ["x"], on: ["y"] }, [["toolsOff", null]]), { off: [], on: ["y"] });
});
