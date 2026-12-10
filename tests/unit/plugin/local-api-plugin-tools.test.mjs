import assert from "node:assert/strict";
import test from "node:test";
import { normalizePluginTools, toolsOffOf, toolsOffValue } from "../../../src/desktop/ui/features/local-api/pluginTools.ts";

test("the settings list keeps only tools it can switch, with a title in both languages", () => {
  const tools = normalizePluginTools({
    tools: [
      { key: "@fuyu/weather/forecast", name: "fuyu_weather__forecast", plugin: "@fuyu/weather", pluginName: "天气", tool: "forecast", title: { en: "Forecast" }, description: "Weather.", readOnly: true, enabled: true },
      { key: "x/y", name: "x__y", plugin: "x", tool: "y" },
      { name: "no_key__z", plugin: "x" },
      "junk",
    ],
  });
  assert.deepEqual(tools.map((tool) => tool.key), ["@fuyu/weather/forecast", "x/y"]);
  assert.deepEqual(tools[0].title, { "zh-CN": "Forecast", en: "Forecast" });
  assert.equal(tools[1].pluginName, "x", "a plugin without a display name shows its id");
  assert.deepEqual(tools[1].title, { "zh-CN": "y", en: "y" });
  assert.deepEqual(normalizePluginTools(null), []);
});

test("switching a tool off and on again keeps the stored list small and stable", () => {
  assert.deepEqual(toolsOffOf(undefined), []);
  assert.deepEqual(toolsOffOf("not json"), []);
  const once = toolsOffValue([], "b/x", false);
  assert.equal(once, '["b/x"]');
  const twice = toolsOffValue(toolsOffOf(once), "a/y", false);
  assert.equal(twice, '["a/y","b/x"]', "sorted, so the same choice always writes the same text");
  assert.equal(toolsOffValue(toolsOffOf(twice), "a/y", false), twice, "switching off twice does not add it twice");
  assert.equal(toolsOffValue(["b/x"], "b/x", true), null, "nothing off clears the setting instead of storing []");
});
