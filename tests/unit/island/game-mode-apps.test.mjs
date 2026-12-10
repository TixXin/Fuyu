import assert from "node:assert/strict";
import test from "node:test";
import { addGameModeApp, findGameModeApp, MAX_GAME_MODE_APPS, normalizeGameModeApps } from "../../../src/desktop/ui/lib/settings/gameModeApps.ts";
import { normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings.ts";
import { notifyUnlessGameQuiet } from "../../../src/desktop/ui/features/todos/gameQuiet.ts";
import { gameModeEffects } from "../../../src/desktop/ui/windows/island/gameMode.ts";

const off = { gameDoNotDisturb: false, gameAutoTuck: false, maximizedAutoTuck: false, browserAutoTuck: false };
const noFullscreen = { active: false, onIslandMonitor: false };
const front = (process, onIslandMonitor = true, extra = {}) => ({ process, name: process, onIslandMonitor, ...extra });

test("a listed app matches whatever case or .exe the user typed", () => {
  const apps = normalizeGameModeApps([{ process: "CS2", name: "Counter-Strike 2", action: "both" }]);
  assert.equal(findGameModeApp(apps, "cs2.exe")?.name, "Counter-Strike 2");
  assert.equal(findGameModeApp(apps, "cs2.EXE ")?.process, "CS2");
  assert.equal(findGameModeApp(apps, "cs"), null);
  assert.equal(findGameModeApp(apps, ""), null);
  assert.equal(findGameModeApp(apps, null), null);
});

test("saved lists survive bad data, duplicates and unknown actions", () => {
  assert.deepEqual(normalizeGameModeApps("nope"), []);
  assert.deepEqual(
    normalizeGameModeApps([null, { process: "  " }, { process: "Steam.exe", action: "fly" }, { process: "steam", name: "Steam 2", action: "quiet" }, { process: "obs64.exe", name: "OBS", action: "tuck" }]),
    [
      { process: "Steam.exe", name: "Steam.exe", action: "both" },
      { process: "obs64.exe", name: "OBS", action: "tuck" },
    ],
  );
  const many = Array.from({ length: MAX_GAME_MODE_APPS + 5 }, (_, index) => ({ process: `app${index}.exe` }));
  assert.equal(normalizeGameModeApps(many).length, MAX_GAME_MODE_APPS);
});

test("adding an app already on the list leaves the list as it was", () => {
  const apps = addGameModeApp([], "Valorant-Win64-Shipping.exe", "VALORANT");
  assert.deepEqual(apps, [{ process: "Valorant-Win64-Shipping.exe", name: "VALORANT", action: "both" }]);
  assert.deepEqual(addGameModeApp(apps, "valorant-win64-shipping"), apps);
  assert.deepEqual(addGameModeApp(apps, "   "), apps);
});

test("each action does only what it says while the listed app is in front", () => {
  const settings = (action) => ({ ...off, gameModeApps: [{ process: "game.exe", name: "Game", action }] });
  assert.deepEqual(gameModeEffects(noFullscreen, settings("both"), front("game.exe")), { quiet: true, tuck: true, passthrough: true });
  assert.deepEqual(gameModeEffects(noFullscreen, settings("tuck"), front("game.exe")), { quiet: false, tuck: true, passthrough: true });
  assert.deepEqual(gameModeEffects(noFullscreen, settings("quiet"), front("game.exe")), { quiet: true, tuck: false, passthrough: true });
  assert.deepEqual(gameModeEffects(noFullscreen, settings("both"), front("other.exe")), { quiet: false, tuck: false, passthrough: false });
  assert.deepEqual(gameModeEffects(noFullscreen, settings("both"), null), { quiet: false, tuck: false, passthrough: false });
});

test("a listed app on another screen keeps the island out but does not tuck it", () => {
  const settings = { ...off, gameModeApps: [{ process: "game.exe", name: "Game", action: "both" }] };
  assert.deepEqual(gameModeEffects(noFullscreen, settings, front("game.exe", false)), { quiet: true, tuck: false, passthrough: true });
});

test("the list and the full-screen rules add up", () => {
  const settings = { gameDoNotDisturb: true, gameAutoTuck: false, gameModeApps: [{ process: "obs64.exe", name: "OBS", action: "tuck" }] };
  assert.deepEqual(gameModeEffects({ active: true, onIslandMonitor: true }, settings, front("obs64.exe")), { quiet: true, tuck: true, passthrough: true });
  assert.deepEqual(gameModeEffects({ active: true, onIslandMonitor: true }, settings, front("game.exe")), { quiet: true, tuck: false, passthrough: true });
});

test("maximized and browser auto-tuck default to off and normalize strictly", () => {
  const defaults = normalizeSettings({});
  assert.equal(defaults.maximizedAutoTuck, false);
  assert.equal(defaults.browserAutoTuck, false);
  assert.equal(normalizeSettings({ maximizedAutoTuck: true, browserAutoTuck: true }).maximizedAutoTuck, true);
  assert.equal(normalizeSettings({ maximizedAutoTuck: true, browserAutoTuck: true }).browserAutoTuck, true);
  assert.equal(normalizeSettings({ maximizedAutoTuck: "yes", browserAutoTuck: 1 }).maximizedAutoTuck, false);
  assert.equal(normalizeSettings({ maximizedAutoTuck: "yes", browserAutoTuck: 1 }).browserAutoTuck, false);
});

test("maximized window auto-tuck tucks without passthrough and yields to fullscreen, preview and other monitors", () => {
  const settings = { ...off, maximizedAutoTuck: true };
  const maximized = front("code.exe", true, { maximized: true, isBrowser: false });
  assert.deepEqual(gameModeEffects(noFullscreen, settings, maximized), { quiet: false, tuck: true, passthrough: false });
  assert.deepEqual(gameModeEffects(noFullscreen, settings, front("code.exe", true, { maximized: false })), { quiet: false, tuck: false, passthrough: false });
  assert.deepEqual(gameModeEffects(noFullscreen, settings, front("code.exe", false, { maximized: true })), { quiet: false, tuck: false, passthrough: false });
  assert.deepEqual(gameModeEffects(noFullscreen, settings, maximized, { previewActive: true }), { quiet: false, tuck: false, passthrough: false });
  assert.deepEqual(gameModeEffects(noFullscreen, settings, maximized, { onTaskbar: true }), { quiet: false, tuck: false, passthrough: false });
  assert.deepEqual(gameModeEffects({ active: true, onIslandMonitor: true }, settings, maximized), { quiet: false, tuck: false, passthrough: false });
  assert.deepEqual(
    gameModeEffects({ active: true, onIslandMonitor: true }, { ...settings, gameAutoTuck: true }, maximized),
    { quiet: false, tuck: true, passthrough: true },
  );
});

test("browser auto-tuck cooperates with listed apps, preview and fullscreen", () => {
  const settings = { ...off, browserAutoTuck: true };
  const chrome = front("chrome.exe", true, { maximized: false, isBrowser: true });
  const doubao = front("doubao.exe", true, { maximized: false, isBrowser: false });
  assert.deepEqual(gameModeEffects(noFullscreen, settings, chrome), { quiet: false, tuck: true, passthrough: false });
  assert.deepEqual(gameModeEffects(noFullscreen, settings, doubao), { quiet: false, tuck: false, passthrough: false });
  assert.deepEqual(gameModeEffects(noFullscreen, settings, front("chrome.exe", false, { isBrowser: true })), { quiet: false, tuck: false, passthrough: false });
  assert.deepEqual(gameModeEffects(noFullscreen, settings, chrome, { previewActive: true }), { quiet: false, tuck: false, passthrough: false });
  assert.deepEqual(
    gameModeEffects(noFullscreen, { ...settings, gameModeApps: [{ process: "chrome.exe", name: "Chrome", action: "quiet" }] }, chrome),
    { quiet: true, tuck: true, passthrough: true },
  );
});

test("a todo system notification reads the screen when it is about to show, so a game already in front keeps it quiet", async () => {
  const reads = [];
  const read = (fullscreen, process) => ({
    fullscreen: async () => {
      reads.push("fullscreen");
      return { active: fullscreen };
    },
    app: async () => {
      reads.push("app");
      return process ? { process } : null;
    },
  });
  const attempt = async (settings, fullscreen, process) => {
    let shown = 0;
    reads.length = 0;
    const sent = await notifyUnlessGameQuiet(settings, read(fullscreen, process), async () => {
      shown += 1;
    });
    return { sent, shown, reads: [...reads] };
  };
  const apps = [{ process: "eldenring.exe", name: "Elden Ring", action: "quiet" }, { process: "obs64.exe", name: "OBS", action: "tuck" }];

  assert.deepEqual(await attempt({ gameDoNotDisturb: true, gameModeApps: [] }, true, null), { sent: false, shown: 0, reads: ["fullscreen"] });
  assert.deepEqual(await attempt({ gameDoNotDisturb: true, gameModeApps: [] }, false, null), { sent: true, shown: 1, reads: ["fullscreen"] });
  assert.deepEqual(await attempt({ gameDoNotDisturb: false, gameModeApps: apps }, false, "EldenRing"), { sent: false, shown: 0, reads: ["app"] });
  assert.deepEqual(await attempt({ gameDoNotDisturb: false, gameModeApps: apps }, true, "obs64.exe"), { sent: true, shown: 1, reads: ["app"] });
  assert.deepEqual(await attempt({ gameDoNotDisturb: false, gameModeApps: [] }, true, "EldenRing"), { sent: true, shown: 1, reads: [] });

  const broken = { fullscreen: () => Promise.reject(new Error("no window")), app: () => Promise.reject(new Error("no window")) };
  let shown = 0;
  assert.equal(await notifyUnlessGameQuiet({ gameDoNotDisturb: true, gameModeApps: apps }, broken, async () => { shown += 1; }), true);
  assert.equal(shown, 1);
});

test("a hanging foreground read times out and lets the todo notification through", async () => {
  const hanging = {
    fullscreen: () => new Promise(() => {}),
    app: () => new Promise(() => {}),
  };
  const apps = [{ process: "eldenring.exe", name: "Elden Ring", action: "quiet" }];
  let shown = 0;
  let guardTimer;
  try {
    const outcome = await Promise.race([
      notifyUnlessGameQuiet({ gameDoNotDisturb: true, gameModeApps: apps }, hanging, async () => {
        shown += 1;
      }),
      new Promise((resolve) => {
        guardTimer = setTimeout(() => resolve("hung"), 900);
      }),
    ]);
    assert.equal(outcome, true);
    assert.equal(shown, 1);
  } finally {
    clearTimeout(guardTimer);
  }
});
