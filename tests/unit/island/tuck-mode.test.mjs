import assert from "node:assert/strict";
import test from "node:test";
import { DEFAULT_SETTINGS, normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings.ts";
import { tuckModeOf, tuckModePatch, tuckScenePatch } from "../../../src/desktop/ui/lib/settings/tuckMode.ts";
import { gameModeEffects } from "../../../src/desktop/ui/windows/island/gameMode.ts";

const LISTS = {
  empty: [],
  quiet: [{ process: "game.exe", name: "Game", action: "quiet" }],
  tuck: [{ process: "game.exe", name: "Game", action: "tuck" }],
  both: [{ process: "game.exe", name: "Game", action: "both" }],
};
const SWITCHES = ["autoTuck", "gameAutoTuck", "maximizedAutoTuck", "browserAutoTuck"];
const saved = Object.entries(LISTS).flatMap(([list, gameModeApps]) =>
  Array.from({ length: 2 ** SWITCHES.length }, (_, bits) => ({
    name: `${list} ${SWITCHES.filter((_, index) => bits & (1 << index)).join("+") || "none"}`,
    stored: { ...Object.fromEntries(SWITCHES.map((key, index) => [key, Boolean(bits & (1 << index))])), gameDoNotDisturb: false, gameModeApps },
  })));

const nowhere = { active: false, onIslandMonitor: false };
const here = { active: true, onIslandMonitor: true };
const app = (process, extra = {}) => ({ process, name: process, onIslandMonitor: true, maximized: false, isBrowser: false, ...extra });
const MOMENTS = {
  fullscreen: [here, app("other.exe")],
  maximized: [nowhere, app("other.exe", { maximized: true })],
  browser: [nowhere, app("other.exe", { isBrowser: true })],
  apps: [nowhere, app("game.exe")],
};
const tucksAt = (settings) => Object.keys(MOMENTS).filter((scene) => gameModeEffects(MOMENTS[scene][0], settings, MOMENTS[scene][1]).tuck);
const listTucks = (stored) => stored.gameModeApps.some((item) => item.action !== "quiet");
const apply = (settings, patch) => normalizeSettings({ ...settings, ...patch });

test("settings saved before the three ways tuck at the same moments, and show the way that says so", () => {
  for (const { name, stored } of saved) {
    const settings = normalizeSettings(stored);
    const moments = [stored.gameAutoTuck && "fullscreen", stored.maximizedAutoTuck && "maximized", stored.browserAutoTuck && "browser", listTucks(stored) && "apps"].filter(Boolean);
    assert.deepEqual(tucksAt(settings), moments, name);
    assert.equal(settings.autoTuck, stored.autoTuck, name);
    assert.equal(tuckModeOf(settings), stored.autoTuck ? "idle" : moments.length > 0 ? "scenes" : "never", name);
  }
  assert.equal(tuckModeOf(DEFAULT_SETTINGS), "scenes");
});

test("each way can be picked from any saved settings and leaves the list of apps alone", () => {
  for (const { name, stored } of saved) {
    const settings = normalizeSettings(stored);
    for (const mode of ["never", "scenes", "idle"]) {
      const picked = apply(settings, tuckModePatch(settings, mode));
      assert.equal(tuckModeOf(picked), mode, `${name} -> ${mode}`);
      assert.deepEqual(picked.gameModeApps, settings.gameModeApps, name);
      if (mode === "never") assert.deepEqual(tucksAt(picked), [], name);
      if (mode === tuckModeOf(settings)) assert.deepEqual(picked, settings, `${name}: picking it again changes nothing`);
    }
  }
});

test("coming back from never brings back the moments chosen before, also by way of idle and after a restart", () => {
  for (const { name, stored } of saved) {
    const settings = normalizeSettings(stored);
    if (tuckModeOf(settings) === "never") continue;
    const moments = tucksAt(settings);
    const never = apply(settings, tuckModePatch(settings, "never"));
    const read = normalizeSettings(JSON.parse(JSON.stringify(never)));
    const back = apply(read, tuckModePatch(read, "scenes"));
    assert.deepEqual(tucksAt(back), moments.length > 0 ? moments : ["fullscreen"], name);
    const idle = apply(read, tuckModePatch(read, "idle"));
    assert.deepEqual(tucksAt(apply(idle, tuckModePatch(idle, "scenes"))), tucksAt(back), `${name} by way of idle`);
  }
});

test("a round trip through never from the defaults ends at the defaults", () => {
  const defaults = normalizeSettings(DEFAULT_SETTINGS);
  const never = apply(defaults, tuckModePatch(defaults, "never"));
  assert.deepEqual(apply(never, tuckModePatch(never, "scenes")), defaults);
});

test("switching off the last moment by hand is remembered like picking never", () => {
  const browser = normalizeSettings({ gameAutoTuck: false, browserAutoTuck: true });
  const off = apply(browser, tuckScenePatch(browser, "browser", false));
  assert.equal(tuckModeOf(off), "never");
  assert.deepEqual(tucksAt(apply(off, tuckModePatch(off, "scenes"))), ["browser"]);
  const maximized = apply(off, tuckScenePatch(off, "maximized", true));
  const never = apply(maximized, tuckModePatch(maximized, "never"));
  assert.deepEqual(tucksAt(apply(never, tuckModePatch(never, "scenes"))), ["maximized"], "the latest choice counts");
});

test("a remembered list with nothing left to tuck for falls back to full screen", () => {
  const listed = normalizeSettings({ gameAutoTuck: false, gameModeApps: LISTS.tuck });
  const never = { ...apply(listed, tuckModePatch(listed, "never")), gameModeApps: [] };
  const back = apply(never, tuckModePatch(never, "scenes"));
  assert.equal(tuckModeOf(back), "scenes");
  assert.deepEqual(tucksAt(back), ["fullscreen"]);
});

test("what is remembered survives bad data, and the switch for listed apps starts on", () => {
  assert.equal(normalizeSettings({}).appAutoTuck, true);
  assert.equal(normalizeSettings({ appAutoTuck: "no" }).appAutoTuck, true);
  assert.equal(normalizeSettings({ appAutoTuck: false }).appAutoTuck, false);
  for (const damaged of [undefined, null, "browser", {}, [7, null, "somewhere"]]) assert.deepEqual(normalizeSettings({ tuckScenesKept: damaged }).tuckScenesKept, []);
  assert.deepEqual(normalizeSettings({ tuckScenesKept: ["browser", "fullscreen", "browser", "x"] }).tuckScenesKept, ["fullscreen", "browser"]);
});
