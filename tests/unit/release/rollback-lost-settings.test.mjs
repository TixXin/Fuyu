import assert from "node:assert/strict";
import test from "node:test";
import { lostSettingsComeBack, settingsLostIn } from "../../../src/desktop/ui/features/updater/olderVersionSettings.ts";

const presets = (count) => Array.from({ length: count }, (_, index) => ({ id: `p${index}`, name: `P${index}` }));
const allInUse = {
  "fuyu-screenshot-settings": { historyDays: 0, version: 2 },
  "fuyu-agent-push": { enabled: true, channel: "ccConnect", titleOnly: true },
  "fuyu-setting-presets": presets(7),
};
const lost = (target, saved) => settingsLostIn(target, (key) => saved[key]);

test("going back to 0.4.0 or earlier names each setting in use that those versions do not know", () => {
  for (const target of ["0.4.0", "0.4.0-beta.3", "0.3.11"]) {
    assert.deepEqual(lost(target, allInUse), ["screenshotHistory", "titleOnly", "presets"], target);
  }
});

test("versions that know these settings lose nothing", () => {
  for (const target of ["0.4.1-beta.1", "0.4.1", "0.5.0"]) assert.deepEqual(lost(target, allInUse), [], target);
});

test("settings that are not in use are not mentioned", () => {
  const untouched = [
    {},
    { "fuyu-screenshot-settings": { historyDays: 7 }, "fuyu-agent-push": { enabled: true, channel: "ccConnect", titleOnly: false }, "fuyu-setting-presets": presets(6) },
    { "fuyu-agent-push": { enabled: false, channel: "ccConnect", titleOnly: true } },
    { "fuyu-agent-push": { enabled: true, channel: "bark", titleOnly: true } },
    { "fuyu-screenshot-settings": null, "fuyu-agent-push": "broken", "fuyu-setting-presets": { length: 9 } },
  ];
  for (const saved of untouched) assert.deepEqual(lost("0.4.0", saved), [], JSON.stringify(saved));
});

test("the settings are only said to come back when the older version keeps the copy and no old backup replaces it", () => {
  for (const target of ["0.4.0", "0.4.0-beta.3", "0.3.18"]) assert.equal(lostSettingsComeBack(target, false), true, target);
  assert.equal(lostSettingsComeBack("0.4.0", true), false);
  assert.equal(lostSettingsComeBack("0.3.17", false), false);
});
