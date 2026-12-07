import assert from "node:assert/strict";
import test from "node:test";
import { addGameModeApp, findGameModeApp, MAX_GAME_MODE_APPS, normalizeGameModeApps } from "../../src/lib/settings/gameModeApps.ts";
import { gameModeEffects } from "../../src/windows/island/gameMode.ts";

const off = { gameDoNotDisturb: false, gameAutoTuck: false };
const noFullscreen = { active: false, onIslandMonitor: false };
const front = (process, onIslandMonitor = true) => ({ process, name: process, onIslandMonitor });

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
