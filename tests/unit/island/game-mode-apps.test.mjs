import assert from "node:assert/strict";
import test from "node:test";
import { addGameModeApp, appToAddProblem, findGameModeApp, MAX_GAME_MODE_APPS, normalizeGameModeApps } from "../../../src/desktop/ui/lib/settings/gameModeApps.ts";
import { addNotFullscreenApp, normalizeNotFullscreenApps } from "../../../src/desktop/ui/lib/settings/notFullscreenApps.ts";
import { DEFAULT_SETTINGS, normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings.ts";
import { STORAGE_KEY, loadSettings } from "../../../src/desktop/ui/lib/settings/storage.ts";
import { notifyUnlessGameQuiet } from "../../../src/desktop/ui/features/todos/gameQuiet.ts";
import { effectiveGameTuckStyle, gameModeBlocksInput, gameModeEffects, gameModeTuck, needsFullscreenState } from "../../../src/desktop/ui/windows/island/gameMode.ts";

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

test("a pasted path is saved as the name of the program, also when it was saved whole before", () => {
  const add = (typed) => addNotFullscreenApp([], typed)[0];
  for (const typed of ["C:\\Apps\\Player.exe", '"C:\\My Apps\\Player.exe"', "D:/Apps/Player.exe", '"C:\\My Apps\\Player.exe" /open "D:\\a.mkv"', "Player.exe /fullscreen", ` ${"C:\\deep".padEnd(200, "x")}\\Player.exe `]) {
    assert.deepEqual(add(typed), { process: "Player.exe", name: "Player.exe" }, typed);
  }
  assert.deepEqual(addGameModeApp([], "C:\\Apps\\Player.exe"), [{ process: "Player.exe", name: "Player.exe", action: "both" }]);

  const whole = "C:\\Apps\\Player.exe";
  const old = [{ process: whole, name: whole }, { process: "player", name: "Again" }, { process: "C:\\Apps\\", name: "C:\\Apps\\" }, { process: "D:\\notes.exe", name: "Notes" }];
  const kept = [{ process: "Player.exe", name: "Player.exe" }, { process: "notes.exe", name: "Notes" }];
  assert.deepEqual(normalizeNotFullscreenApps(old), kept);
  assert.deepEqual(normalizeGameModeApps(old), kept.map((app) => ({ ...app, action: "both" })));
});

test("what cannot be added is told apart", () => {
  const apps = [{ process: "player.exe" }];
  assert.equal(appToAddProblem(apps, "C:\\Apps\\other.exe"), null);
  assert.equal(appToAddProblem(apps, "other"), null);
  for (const typed of ["C:\\Apps\\", '""', "play*.exe", "C:\\Desktop\\Player.lnk", "/Applications/Player.app"]) assert.equal(appToAddProblem(apps, typed), "unusable", typed);
  assert.equal(appToAddProblem(apps, "C:\\Apps\\PLAYER.exe"), "listed");
  const full = Array.from({ length: MAX_GAME_MODE_APPS }, (_, index) => ({ process: `app${index}.exe` }));
  assert.equal(appToAddProblem(full, "other.exe"), "full");
  assert.equal(appToAddProblem(full, "app3.exe"), "listed");
});

test("the not-full-screen list is saved apart from the game list and starts empty", () => {
  assert.deepEqual(normalizeSettings({}).notFullscreenApps, []);
  assert.deepEqual(DEFAULT_SETTINGS.notFullscreenApps, []);
  const player = { process: "player.exe", name: "Player" };
  const saved = normalizeSettings({ gameModeApps: [{ ...player, action: "quiet" }], notFullscreenApps: [player] });
  assert.deepEqual(saved.notFullscreenApps, [player]);
  assert.deepEqual(saved.gameModeApps, [{ ...player, action: "quiet" }]);
  assert.equal(gameModeEffects(noFullscreen, saved, front("player.exe")).quiet, true);
});

test("the not-full-screen list survives bad data and keeps each app once", () => {
  assert.deepEqual(normalizeNotFullscreenApps({ process: "a.exe" }), []);
  const apps = normalizeNotFullscreenApps([null, 3, { process: " " }, { process: "Player.exe", action: "both" }, { process: "player", name: "Again" }]);
  assert.deepEqual(apps, [{ process: "Player.exe", name: "Player.exe" }]);
  assert.deepEqual(addNotFullscreenApp(apps, "PLAYER"), apps);
  assert.deepEqual(addNotFullscreenApp(apps, "  "), apps);
  assert.deepEqual(addNotFullscreenApp(apps, "notes.exe", "Notes"), [...apps, { process: "notes.exe", name: "Notes" }]);
  const many = Array.from({ length: MAX_GAME_MODE_APPS + 5 }, (_, index) => ({ process: `app${index}.exe` }));
  assert.equal(normalizeNotFullscreenApps(many).length, MAX_GAME_MODE_APPS);
});

test("an app that waits until it fills the screen leaves a windowed island alone, quiet included", () => {
  const settings = (action) => ({ ...off, gameModeApps: normalizeGameModeApps([{ process: "slides.exe", name: "Slides", action, onlyWhenFilled: true }]) });
  const nothing = { quiet: false, tuck: false, passthrough: false };
  const here = { active: true, onIslandMonitor: true };
  const elsewhere = { active: true, onIslandMonitor: false };
  const full = { quiet: true, tuck: true, passthrough: true };
  assert.deepEqual(gameModeEffects(noFullscreen, settings("both"), front("slides.exe")), nothing);
  assert.deepEqual(gameModeEffects(noFullscreen, settings("both"), front("slides.exe", true, { maximized: true })), full);
  assert.deepEqual(gameModeEffects(here, settings("both"), front("slides.exe")), full);
  assert.deepEqual(gameModeEffects(noFullscreen, settings("tuck"), front("slides.exe")), nothing);
  assert.deepEqual(gameModeEffects(noFullscreen, settings("tuck"), front("slides.exe", true, { maximized: true })), { ...full, quiet: false });
  assert.deepEqual(gameModeEffects(elsewhere, settings("both"), front("slides.exe")), nothing, "a video on the other screen is not this app");
  assert.deepEqual(gameModeEffects(elsewhere, settings("both"), front("slides.exe", false)), { quiet: true, tuck: false, passthrough: false });
  assert.deepEqual(gameModeEffects(noFullscreen, settings("quiet"), front("slides.exe")), { quiet: true, tuck: false, passthrough: false }, "only-quiet rows do not offer the choice");
  assert.equal(effectiveGameTuckStyle("edge", gameModeTuck(noFullscreen, settings("both"), front("slides.exe", true, { maximized: true }))), "hidden");
});

test("the choice to wait is saved only when made, so lists saved before stay as they were", () => {
  const app = { process: "slides.exe", name: "Slides", action: "both" };
  assert.deepEqual(normalizeGameModeApps([{ ...app, onlyWhenFilled: true }]), [{ ...app, onlyWhenFilled: true }]);
  for (const value of [undefined, false, "yes", 1]) assert.deepEqual(normalizeGameModeApps([{ ...app, onlyWhenFilled: value }]), [app]);
});

test("with the switch for listed apps off the list still keeps things quiet but does not tuck", () => {
  const settings = { ...off, appAutoTuck: false, gameModeApps: [{ process: "game.exe", name: "Game", action: "both" }] };
  assert.deepEqual(gameModeEffects(noFullscreen, settings, front("game.exe")), { quiet: true, tuck: false, passthrough: false });
});

test("each action does only what it says while the listed app is in front", () => {
  const settings = (action) => ({ ...off, gameModeApps: [{ process: "game.exe", name: "Game", action }] });
  assert.deepEqual(gameModeEffects(noFullscreen, settings("both"), front("game.exe")), { quiet: true, tuck: true, passthrough: false });
  assert.deepEqual(gameModeEffects(noFullscreen, settings("tuck"), front("game.exe")), { quiet: false, tuck: true, passthrough: false });
  assert.deepEqual(gameModeEffects(noFullscreen, settings("quiet"), front("game.exe")), { quiet: true, tuck: false, passthrough: false });
  assert.deepEqual(gameModeEffects(noFullscreen, settings("both"), front("other.exe")), { quiet: false, tuck: false, passthrough: false });
  assert.deepEqual(gameModeEffects(noFullscreen, settings("both"), null), { quiet: false, tuck: false, passthrough: false });
});

test("a listed app in a window leaves the strip in reach of the mouse, one that fills the screen does not", () => {
  const settings = (action) => ({ ...off, gameModeApps: [{ process: "editor.exe", name: "Editor", action }] });
  const here = { active: true, onIslandMonitor: true };
  const elsewhere = { active: true, onIslandMonitor: false };
  const lip = (fullscreen, action, app) => effectiveGameTuckStyle("edge", gameModeTuck(fullscreen, settings(action), app));
  const windowed = front("editor.exe");
  const maximized = front("editor.exe", true, { maximized: true });
  for (const action of ["tuck", "both"]) {
    const quiet = action === "both";
    assert.deepEqual(gameModeEffects(noFullscreen, settings(action), windowed), { quiet, tuck: true, passthrough: false }, action);
    assert.equal(lip(noFullscreen, action, windowed), "edge", action);
    assert.deepEqual(gameModeEffects(elsewhere, settings(action), windowed), { quiet, tuck: true, passthrough: false }, "a video on the other screen is not this app");
    for (const [fullscreen, app] of [[noFullscreen, maximized], [here, windowed]]) {
      assert.deepEqual(gameModeEffects(fullscreen, settings(action), app), { quiet, tuck: true, passthrough: true }, action);
      assert.equal(lip(fullscreen, action, app), "hidden", action);
    }
    assert.equal(gameModeEffects(noFullscreen, settings(action), windowed, { onTaskbar: true }).tuck, true, "the list also counts for an island on the taskbar");
    assert.equal(gameModeEffects(noFullscreen, settings(action), windowed, { previewActive: true }).tuck, false, "a message preview is not cut short");
  }
});

test("do not disturb for a listed app only stops the user's own hover and click once the app fills the screen", () => {
  const here = { active: true, onIslandMonitor: true };
  const windowed = front("editor.exe");
  const maximized = front("editor.exe", true, { maximized: true });
  for (const action of ["both", "quiet"]) {
    const settings = { ...off, gameModeApps: [{ process: "editor.exe", name: "Editor", action }] };
    assert.equal(gameModeEffects(noFullscreen, settings, windowed).quiet, true, action);
    assert.equal(gameModeBlocksInput(noFullscreen, settings, windowed), false, action);
    assert.equal(gameModeBlocksInput(noFullscreen, settings, maximized), true, action);
    assert.equal(gameModeBlocksInput(here, settings, windowed), true, action);
    assert.equal(gameModeEffects(noFullscreen, settings, maximized).passthrough, true, action);
    assert.equal(gameModeEffects(here, settings, windowed).passthrough, true, action);
  }
  const games = { ...off, gameDoNotDisturb: true };
  assert.equal(gameModeBlocksInput(here, games, null), true);
  assert.equal(gameModeBlocksInput(noFullscreen, games, windowed), false);
});

test("a listed app on another screen keeps the island quiet but does not tuck it or take the focus from it", () => {
  const settings = { ...off, gameModeApps: [{ process: "game.exe", name: "Game", action: "both" }] };
  assert.deepEqual(gameModeEffects(noFullscreen, settings, front("game.exe", false)), { quiet: true, tuck: false, passthrough: false });
});

test("a listed app in front on the island's screen counts there even when the full-screen one is elsewhere", () => {
  const settings = { gameDoNotDisturb: true, gameAutoTuck: true, gameModeApps: [{ process: "obs64.exe", name: "OBS", action: "quiet" }] };
  const video = { active: true, onIslandMonitor: false };
  assert.deepEqual(gameModeEffects(video, settings, front("obs64.exe")), { quiet: true, tuck: false, passthrough: false });
  assert.deepEqual(gameModeEffects(video, settings, front("notes.exe")), { quiet: true, tuck: false, passthrough: false });
});

test("the list and the full-screen rules add up", () => {
  const settings = { gameDoNotDisturb: true, gameAutoTuck: false, gameModeApps: [{ process: "obs64.exe", name: "OBS", action: "tuck" }] };
  assert.deepEqual(gameModeEffects({ active: true, onIslandMonitor: true }, settings, front("obs64.exe")), { quiet: true, tuck: true, passthrough: true });
  assert.deepEqual(gameModeEffects({ active: true, onIslandMonitor: true }, settings, front("game.exe")), { quiet: true, tuck: false, passthrough: true });
});

test("maximized and browser auto-tuck default to off while game auto-tuck defaults to on and preserves saved false", () => {
  assert.equal(DEFAULT_SETTINGS.gameAutoTuck, true);
  const defaults = normalizeSettings({});
  assert.equal(defaults.gameAutoTuck, true);
  assert.equal(defaults.maximizedAutoTuck, false);
  assert.equal(defaults.browserAutoTuck, false);
  assert.equal(normalizeSettings({ maximizedAutoTuck: true, browserAutoTuck: true }).maximizedAutoTuck, true);
  assert.equal(normalizeSettings({ maximizedAutoTuck: true, browserAutoTuck: true }).browserAutoTuck, true);
  assert.equal(normalizeSettings({ maximizedAutoTuck: "yes", browserAutoTuck: 1 }).maximizedAutoTuck, false);
  assert.equal(normalizeSettings({ maximizedAutoTuck: "yes", browserAutoTuck: 1 }).browserAutoTuck, false);

  const descriptor = Object.getOwnPropertyDescriptor(globalThis, "window");
  const values = new Map();
  const localStorage = { getItem: (key) => values.get(key) ?? null, setItem: (key, value) => values.set(key, String(value)) };
  Object.defineProperty(globalThis, "window", { configurable: true, value: { localStorage } });
  try {
    assert.equal(loadSettings().gameAutoTuck, true);
    values.set(STORAGE_KEY, JSON.stringify({ opacity: 95 }));
    assert.equal(loadSettings().gameAutoTuck, true);
    values.set(STORAGE_KEY, JSON.stringify({ gameAutoTuck: false }));
    assert.equal(loadSettings().gameAutoTuck, false);
    values.set(STORAGE_KEY, JSON.stringify({ gameAutoTuck: true }));
    assert.equal(loadSettings().gameAutoTuck, true);
  } finally {
    if (descriptor) Object.defineProperty(globalThis, "window", descriptor);
    else delete globalThis.window;
  }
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
    { quiet: true, tuck: true, passthrough: false },
  );
});

test("the browser switch works wherever listing the browser by hand does", () => {
  const settings = { ...off, browserAutoTuck: true };
  const chrome = front("chrome.exe", true, { maximized: false, isBrowser: true });
  const video = { active: true, onIslandMonitor: false };
  const tucked = { quiet: false, tuck: true, passthrough: false };
  assert.deepEqual(gameModeEffects(noFullscreen, settings, chrome, { onTaskbar: true }), tucked, "island on the taskbar");
  assert.deepEqual(gameModeEffects(video, settings, chrome), tucked, "a full-screen app on the other screen");
  assert.deepEqual(gameModeEffects(video, { ...off, maximizedAutoTuck: true }, front("code.exe", true, { maximized: true })), tucked);
  assert.equal(gameModeEffects({ active: true, onIslandMonitor: true }, settings, chrome).tuck, false, "full screen has its own switch");
});

test("game mode tuck hides the visible lip strip completely while window auto-tuck and normal tuck keep user tuck style", () => {
  const fullscreenOnIsland = { active: true, onIslandMonitor: true };
  const fullscreenElsewhere = { active: true, onIslandMonitor: false };
  const gameSettings = { ...off, gameDoNotDisturb: true, gameAutoTuck: true };

  assert.equal(gameModeTuck(fullscreenOnIsland, gameSettings), true);
  assert.equal(effectiveGameTuckStyle("edge", gameModeTuck(fullscreenOnIsland, gameSettings)), "hidden");
  assert.equal(effectiveGameTuckStyle("line", gameModeTuck(fullscreenOnIsland, gameSettings)), "hidden");

  assert.equal(gameModeTuck(fullscreenElsewhere, gameSettings), false);
  assert.equal(effectiveGameTuckStyle("edge", gameModeTuck(fullscreenElsewhere, gameSettings)), "edge");

  assert.equal(gameModeTuck(fullscreenOnIsland, { ...gameSettings, gameAutoTuck: false }), false);
  assert.equal(effectiveGameTuckStyle("edge", gameModeTuck(fullscreenOnIsland, { ...gameSettings, gameAutoTuck: false })), "edge");

  const listedTuck = { ...off, gameModeApps: [{ process: "League of Legends.exe", name: "LoL", action: "both" }] };
  assert.equal(gameModeTuck(fullscreenOnIsland, listedTuck, front("League of Legends.exe", true)), true);
  assert.equal(effectiveGameTuckStyle("edge", gameModeTuck(fullscreenOnIsland, listedTuck, front("League of Legends.exe", true))), "hidden");
  assert.equal(gameModeTuck(fullscreenElsewhere, listedTuck, front("League of Legends.exe", false)), false);

  const windowTuckOnly = { ...off, maximizedAutoTuck: true, browserAutoTuck: true };
  const maxChrome = front("chrome.exe", true, { maximized: true, isBrowser: true });
  assert.equal(gameModeEffects(noFullscreen, windowTuckOnly, maxChrome).tuck, true);
  assert.equal(gameModeTuck(noFullscreen, windowTuckOnly, maxChrome), false);
  assert.equal(effectiveGameTuckStyle("edge", gameModeTuck(noFullscreen, windowTuckOnly, maxChrome)), "edge");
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

  const waiting = [{ process: "slides.exe", name: "Slides", action: "both", onlyWhenFilled: true }];
  const slides = async (fullscreen, app) => {
    let sent = false;
    const reads = { fullscreen: async () => fullscreen, app: async () => ({ process: "slides.exe", onIslandMonitor: true, maximized: false, ...app }) };
    await notifyUnlessGameQuiet({ gameDoNotDisturb: false, gameModeApps: waiting }, reads, async () => { sent = true; });
    return sent;
  };
  assert.equal(await slides({ active: false, onIslandMonitor: false }, {}), true, "windowed slides do not hold a reminder back");
  assert.equal(await slides({ active: false, onIslandMonitor: false }, { maximized: true }), false);
  assert.equal(await slides({ active: true, onIslandMonitor: true }, {}), false);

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

test("full screen is watched as soon as an app is listed, so a borderless game stays undisturbed", () => {
  const listed = (action) => ({ ...off, gameModeApps: [{ process: "game.exe", name: "Game", action }] });
  assert.equal(needsFullscreenState(off), false);
  for (const action of ["tuck", "both", "quiet"]) assert.equal(needsFullscreenState(listed(action)), true, action);
  for (const key of Object.keys(off)) assert.equal(needsFullscreenState({ ...off, [key]: true }), true, key);
  const borderless = gameModeEffects({ active: true, onIslandMonitor: true }, listed("tuck"), front("game.exe"));
  assert.equal(borderless.passthrough, true);
});
