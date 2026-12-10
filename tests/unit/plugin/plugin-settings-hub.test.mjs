import assert from "node:assert/strict";
import { test } from "node:test";
import { pluginHubGroups, pluginHubSelection } from "../../../src/desktop/ui/windows/settings/pluginSettingsHub.ts";

function entry(id, title, extra = {}) {
  return { id, title, description: null, publisher: null, settings: true, setup: null, ...extra };
}

const weather = entry("@fuyu/weather", "Weather");
const picker = entry("@someone/picker", "Color picker", { settings: false });
const uploader = entry("@someone/uploader", "Image uploader", { setup: { hint: "API token" } });
const clock = entry("@fuyu/world-clock", "World clock", { settings: null });

test("plugins without settings go to their own group, unknown ones stay with the rest", () => {
  const groups = pluginHubGroups([weather, picker, uploader, clock], "");
  assert.deepEqual(groups.withSettings.map((item) => item.id), ["@fuyu/weather", "@someone/uploader", "@fuyu/world-clock"]);
  assert.deepEqual(groups.without.map((item) => item.id), ["@someone/picker"]);
});

test("the search narrows both groups", () => {
  const groups = pluginHubGroups([weather, picker, uploader, clock], "picker");
  assert.deepEqual(groups.withSettings, []);
  assert.deepEqual(groups.without.map((item) => item.id), ["@someone/picker"]);
});

test("the first plugin shown is one waiting for setup, then one with settings", () => {
  assert.equal(pluginHubSelection([weather, picker, uploader], null), "@someone/uploader");
  assert.equal(pluginHubSelection([picker, weather], null), "@fuyu/weather");
  assert.equal(pluginHubSelection([picker], null), "@someone/picker");
  assert.equal(pluginHubSelection([], null), null);
});

test("a picked plugin stays selected until it is uninstalled", () => {
  assert.equal(pluginHubSelection([weather, picker, uploader], "@someone/picker"), "@someone/picker");
  assert.equal(pluginHubSelection([weather, picker], "@someone/uploader"), "@fuyu/weather");
});
