import assert from "node:assert/strict";
import test from "node:test";
import { lostSettingsComeBack, settingsLostIn } from "../../../src/desktop/ui/features/updater/olderVersionSettings.ts";

const presets = (count) => Array.from({ length: count }, (_, index) => ({ id: `p${index}`, name: `P${index}` }));
const allInUse = {
  "fuyu-screenshot-settings": { historyDays: 0, version: 2 },
  "fuyu-agent-push": { enabled: true, channel: "ccConnect", titleOnly: true },
  "fuyu-setting-presets": presets(7),
  "fuyu-settings": { notFullscreenApps: [{ process: "tool.exe", name: "Tool" }] },
  "fuyu-translation-settings": { provider: "ecdict" },
};
const lost = (target, saved) => settingsLostIn(target, (key) => saved[key]);

test("going back to 0.4.0 or earlier names each setting in use that those versions do not know", () => {
  for (const target of ["0.4.0", "0.4.0-beta.3", "0.3.11"]) {
    assert.deepEqual(lost(target, allInUse), ["screenshotHistory", "titleOnly", "presets", "notFullscreen", "pluginEngine"], target);
  }
});

test("the first two betas of 0.4.1 miss the list of programs that are not full screen, and only the first misses plugin engines", () => {
  assert.deepEqual(lost("0.4.1-beta.1", allInUse), ["notFullscreen", "pluginEngine"]);
  assert.deepEqual(lost("0.4.1-beta.2", allInUse), ["notFullscreen"]);
});

test("versions that know these settings lose nothing", () => {
  for (const target of ["0.4.1-beta.3", "0.4.1", "0.5.0"]) assert.deepEqual(lost(target, allInUse), [], target);
});

test("settings that are not in use are not mentioned", () => {
  const untouched = [
    {},
    { "fuyu-screenshot-settings": { historyDays: 7 }, "fuyu-agent-push": { enabled: true, channel: "ccConnect", titleOnly: false }, "fuyu-setting-presets": presets(6) },
    { "fuyu-agent-push": { enabled: false, channel: "ccConnect", titleOnly: true } },
    { "fuyu-agent-push": { enabled: true, channel: "bark", titleOnly: true } },
    { "fuyu-settings": { notFullscreenApps: [] } },
    { "fuyu-settings": { notFullscreenApps: "broken" } },
    ...["deepseek", "custom", "", "Not An Engine", 7, null].map((provider) => ({ "fuyu-translation-settings": { provider } })),
    { "fuyu-translation-settings": { provider: "openai", overrides: { translate: { provider: "ecdict", model: "" } } } },
    { "fuyu-screenshot-settings": null, "fuyu-agent-push": "broken", "fuyu-setting-presets": { length: 9 } },
  ];
  for (const saved of untouched) assert.deepEqual(lost("0.4.0", saved), [], JSON.stringify(saved));
});

test("the settings are only said to come back when the older version keeps the copy and no old backup replaces it", () => {
  for (const target of ["0.4.1-beta.1", "0.4.0", "0.4.0-beta.3", "0.3.18"]) assert.equal(lostSettingsComeBack(target, false, ["notFullscreen", "tuckChoices"]), true, target);
  assert.equal(lostSettingsComeBack("0.4.0", true, []), false);
  assert.equal(lostSettingsComeBack("0.3.17", false, ["tuckChoices"]), false);
});

test("a version that writes the copy itself leaves out what it does not know, so nothing is said to come back", () => {
  for (const target of ["0.4.1-beta.2", "0.4.1"]) assert.equal(lostSettingsComeBack(target, false, ["notFullscreen"]), false, target);
});

test("when listed apps tuck is named for every version before 0.4.2, and comes back from its own copy", () => {
  const app = { process: "slides.exe", name: "Slides", action: "both" };
  const waiting = { "fuyu-settings": { gameModeApps: [{ ...app, onlyWhenFilled: true }] } };
  const never = { "fuyu-settings": { appAutoTuck: false, gameModeApps: [app] } };
  for (const saved of [waiting, never]) {
    assert.deepEqual(lost("0.4.1", saved), ["tuckChoices"]);
    assert.deepEqual(lost("0.4.2-beta.1", saved), []);
  }
  const quiet = { ...app, action: "quiet" };
  for (const settings of [{ gameModeApps: [app] }, { appAutoTuck: false, gameModeApps: [] }, { appAutoTuck: false, gameModeApps: [quiet] }, { gameModeApps: [{ ...quiet, onlyWhenFilled: true }] }]) {
    assert.deepEqual(lost("0.4.1", { "fuyu-settings": settings }), [], JSON.stringify(settings));
  }
  assert.equal(lostSettingsComeBack("0.4.1", false, ["tuckChoices"]), true);
  assert.equal(lostSettingsComeBack("0.4.1-beta.2", false, ["notFullscreen", "tuckChoices"]), false, "not all of them come back");
});
