import assert from "node:assert/strict";
import test from "node:test";
import {
  DEFAULT_SETTINGS,
  MAX_CUSTOM_SETTING_PRESETS,
  hexToRgba,
  isDefaultSettingPreset,
  isSameSettings,
  mergeWithDefaultSettingPresets,
  normalizeSettings,
  withLayoutFrom,
  withThemeFrom,
} from "../../../src/desktop/ui/lib/settings/settings.ts";
import {
  COLLAPSED_TEXT_DEFAULT_MIGRATION_KEY,
  SETTINGS_PRESETS_STORAGE_KEY,
  STORAGE_KEY,
  loadSettingPresets,
  loadSettings,
} from "../../../src/desktop/ui/lib/settings/storage.ts";

function withStorage(entries, run) {
  const descriptor = Object.getOwnPropertyDescriptor(globalThis, "window");
  const values = new Map(entries);
  const localStorage = { getItem: key => values.get(key) ?? null, setItem: (key, value) => values.set(key, String(value)) };
  Object.defineProperty(globalThis, "window", { configurable: true, value: { localStorage, crypto: globalThis.crypto } });
  try {
    run(values);
  } finally {
    if (descriptor) Object.defineProperty(globalThis, "window", descriptor);
    else delete globalThis.window;
  }
}

const t = { settings: { presets: { defaultName: (n) => `Preset ${n}` } } };

test("hex colors convert to rgba and invalid input falls back to the pulse color", () => {
  assert.equal(hexToRgba("#2F2F37", 0.5), "rgba(47, 47, 55, 0.5)");
  assert.equal(hexToRgba("nope", 1), "rgba(58, 228, 137, 1)");
});

test("settings are clamped and legacy fields are migrated", () => {
  const normalized = normalizeSettings({
    opacity: 10,
    glassIntensity: 999,
    margin: 40,
    sizeScale: 1.2,
    taskTitleColor: "#123456",
    appearanceMode: "neon",
    fontFamily: "pixel",
    todoRotationSeconds: 0.2,
  });
  assert.equal(normalized.opacity, 50);
  assert.equal(normalized.glassIntensity, 100);
  assert.equal(normalized.marginY, 40);
  assert.equal(normalized.collapsedScale, 1.2);
  assert.equal(normalized.expandedScale, 1.2);
  assert.equal(normalized.taskTextColor, "#123456");
  assert.equal(normalized.appearanceMode, "classic");
  assert.equal(normalized.fontFamily, "pixel");
  assert.equal(normalized.todoRotationSeconds, 1);
  assert.equal(normalized.topEdgeLayoutVersion, 2);
});

test("the top fillet radius is rounded, clamped, and defaults for older settings", () => {
  assert.equal(normalizeSettings({}).topFilletRadius, 8);
  assert.equal(normalizeSettings({ topFilletRadius: "10" }).topFilletRadius, 8);
  assert.equal(normalizeSettings({ topFilletRadius: Number.NaN }).topFilletRadius, 8);
  assert.equal(normalizeSettings({ topFilletRadius: 5.6 }).topFilletRadius, 6);
  assert.equal(normalizeSettings({ topFilletRadius: 0 }).topFilletRadius, 0);
  assert.equal(normalizeSettings({ topFilletRadius: -3 }).topFilletRadius, 0);
  assert.equal(normalizeSettings({ topFilletRadius: 40 }).topFilletRadius, 12);
});

test("the island corner radius is rounded, clamped, and defaults to 30 for older settings", () => {
  assert.equal(normalizeSettings({}).islandCornerRadius, 30);
  assert.equal(normalizeSettings({ islandCornerRadius: "20" }).islandCornerRadius, 30);
  assert.equal(normalizeSettings({ islandCornerRadius: Number.POSITIVE_INFINITY }).islandCornerRadius, 30);
  assert.equal(normalizeSettings({ islandCornerRadius: 24.4 }).islandCornerRadius, 24);
  assert.equal(normalizeSettings({ islandCornerRadius: 2 }).islandCornerRadius, 16);
  assert.equal(normalizeSettings({ islandCornerRadius: 99 }).islandCornerRadius, 40);
});

test("session starts stay quiet for new users and keep alerting every turn for older settings", () => {
  assert.equal(DEFAULT_SETTINGS.agentAlertStarted, "off");
  assert.equal(normalizeSettings({ agentAlertStarted: "hidden" }).agentAlertStarted, "hidden");
  assert.equal(normalizeSettings({}).agentAlertStarted, "everyTurn");
  assert.equal(normalizeSettings({ agentAlertStarted: "newSession" }).agentAlertStarted, "newSession");
  assert.equal(normalizeSettings({ agentAlertStarted: "off" }).agentAlertStarted, "off");
  assert.equal(normalizeSettings({ agentAlertStarted: true }).agentAlertStarted, "everyTurn");
});

test("the island corner shape is squircle unless round was chosen, older settings included", () => {
  assert.equal(DEFAULT_SETTINGS.islandMonitor, "primary");
  assert.equal(normalizeSettings({}).islandMonitor, "primary");
  assert.equal(normalizeSettings({ islandMonitor: "cursor" }).islandMonitor, "cursor");
  assert.equal(normalizeSettings({ islandMonitor: "foreground" }).islandMonitor, "foreground");
  assert.equal(normalizeSettings({ islandMonitor: "all" }).islandMonitor, "primary");
  assert.equal(DEFAULT_SETTINGS.menuBarPlacement, "below");
  assert.equal(normalizeSettings({}).menuBarPlacement, "below");
  assert.equal(normalizeSettings({ menuBarPlacement: "over" }).menuBarPlacement, "notch");
  assert.equal(normalizeSettings({ menuBarPlacement: "below" }).menuBarPlacement, "below");
  assert.equal(normalizeSettings({ menuBarPlacement: "middle" }).menuBarPlacement, "below");
  assert.equal(DEFAULT_SETTINGS.islandCornerShape, "squircle");
  assert.equal(normalizeSettings({}).islandCornerShape, "squircle");
  assert.equal(normalizeSettings({ islandCornerShape: "round" }).islandCornerShape, "round");
  assert.equal(normalizeSettings({ islandCornerShape: "bevel" }).islandCornerShape, "squircle");
});

test("expand trigger, hover delays and max panel height default for older settings and stay in range", () => {
  const older = normalizeSettings({});
  assert.equal(older.expandTrigger, "click");
  assert.equal(older.hoverExpandDelayMs, 300);
  assert.equal(older.maxPanelHeight, 490);
  assert.equal(normalizeSettings({ expandTrigger: "hover" }).expandTrigger, "hover");
  assert.equal(normalizeSettings({ expandTrigger: "doubleClick" }).expandTrigger, "click");
  assert.equal(DEFAULT_SETTINGS.clickCollapseOnLeave, false);
  assert.equal(older.clickCollapseOnLeave, false);
  assert.equal(normalizeSettings({ clickCollapseOnLeave: true }).clickCollapseOnLeave, true);
  assert.equal(normalizeSettings({ clickCollapseOnLeave: "yes" }).clickCollapseOnLeave, false);
  assert.equal(normalizeSettings({ hoverExpandDelayMs: -50 }).hoverExpandDelayMs, 0);
  assert.equal(normalizeSettings({ hoverExpandDelayMs: 5_000 }).hoverExpandDelayMs, 1_000);
  assert.equal(normalizeSettings({ hoverExpandDelayMs: "600" }).hoverExpandDelayMs, 300);
  assert.equal(older.hoverCollapseDelayMs, 400);
  assert.equal(older.revealOnMessage, true);
  assert.equal(normalizeSettings({ revealOnMessage: false }).revealOnMessage, false);
  assert.equal(normalizeSettings({ revealOnMessage: "no" }).revealOnMessage, true);
  assert.equal(older.messageNotice, "line");
  assert.equal(normalizeSettings({ messageNotice: "banner" }).messageNotice, "banner");
  assert.equal(normalizeSettings({ messageNotice: "card" }).messageNotice, "line");
  assert.equal(normalizeSettings({ messageNotice: "panel" }).messageNotice, "panel");
  assert.equal(older.messagePanelSeconds, 8);
  assert.equal(normalizeSettings({ messagePanelSeconds: 15 }).messagePanelSeconds, 15);
  assert.equal(normalizeSettings({ messagePanelSeconds: 7 }).messagePanelSeconds, 8);
  assert.equal(older.autoTuckRetract, true);
  assert.equal(older.autoTuckRetractDelayMs, 500);
  assert.equal(normalizeSettings({ autoTuckRetract: false }).autoTuckRetract, false);
  assert.equal(normalizeSettings({ autoTuckRetractDelayMs: 9_000 }).autoTuckRetractDelayMs, 3_000);
  assert.equal(normalizeSettings({ autoTuckRetractDelayMs: -1 }).autoTuckRetractDelayMs, 0);
  assert.equal(normalizeSettings({ hoverCollapseDelayMs: 9_000 }).hoverCollapseDelayMs, 2_000);
  assert.equal(normalizeSettings({ hoverCollapseDelayMs: 0 }).hoverCollapseDelayMs, 0);
  assert.equal(normalizeSettings({ maxPanelHeight: 100 }).maxPanelHeight, 320);
  assert.equal(normalizeSettings({ maxPanelHeight: 999 }).maxPanelHeight, 999, "a tall screen keeps a panel taller than the old 640 cap");
  assert.equal(normalizeSettings({ maxPanelHeight: 1e9 }).maxPanelHeight, 4320);
  assert.equal(normalizeSettings({ maxPanelHeight: 400.6 }).maxPanelHeight, 401);
  assert.equal(normalizeSettings({}).panelWidth, 560, "settings from before C25 keep the 560px panel");
  assert.equal(normalizeSettings({ panelWidth: 100 }).panelWidth, 480);
  assert.equal(normalizeSettings({ panelWidth: 2000 }).panelWidth, 2000, "a wide screen keeps a panel wider than the old 800 cap");
  assert.equal(normalizeSettings({ panelWidth: 1e9 }).panelWidth, 7680);
  assert.deepEqual(normalizeSettings({}).pageSizes, {}, "settings from before per-page sizes size every page from the defaults");
  assert.deepEqual(
    normalizeSettings({ pageSizes: { "panel:fuyu": { width: 1200.4, height: 500 }, todo: { width: 10, height: 1e9 }, bad: { width: "x", height: 300 }, "": { width: 600, height: 400 } } }).pageSizes,
    { "panel:fuyu": { width: 1200, height: 500 }, todo: { width: 480, height: 4320 } },
    "each page keeps its own size, clamped; broken entries are dropped",
  );
  assert.equal(older.minimizeAction, "tray");
  assert.equal(older.tuckedHoverAction, "reveal", "settings saved before the option only slide out, as before");
  assert.equal(normalizeSettings({ tuckedHoverAction: "expand" }).tuckedHoverAction, "expand");
  assert.equal(normalizeSettings({ tuckedHoverAction: "panel" }).tuckedHoverAction, "reveal");
  assert.equal(older.hoverSwitchPage, false, "page dots still need a click unless switched on");
  assert.equal(normalizeSettings({ hoverSwitchPage: true }).hoverSwitchPage, true);
  assert.equal(normalizeSettings({ hoverSwitchPage: "yes" }).hoverSwitchPage, false);
  assert.equal(older.hoverSwitchDelayMs, 0, "a page opens as soon as the pointer reaches its dot");
  assert.equal(normalizeSettings({ hoverSwitchDelayMs: 9_000 }).hoverSwitchDelayMs, 1_000);
  assert.equal(normalizeSettings({ hoverSwitchDelayMs: 249.6 }).hoverSwitchDelayMs, 250);
  assert.equal(older.pageDigitModifiers, "Alt");
  assert.equal(older.pageNextShortcut, "Ctrl+Tab");
  assert.equal(older.pagePreviousShortcut, "Ctrl+Shift+Tab");
  assert.equal(normalizeSettings({ pageDigitModifiers: "ctrl+shift" }).pageDigitModifiers, "Ctrl+Shift");
  assert.equal(normalizeSettings({ pageDigitModifiers: "Win+1" }).pageDigitModifiers, "Alt");
  assert.equal(normalizeSettings({ pageNextShortcut: "Alt+Tab" }).pageNextShortcut, "Ctrl+Tab");
  assert.equal(normalizeSettings({ pagePreviousShortcut: "alt+q" }).pagePreviousShortcut, "Alt+Q");
  assert.equal(normalizeSettings({ minimizeAction: "tuck" }).minimizeAction, "tuck");
  assert.equal(normalizeSettings({ minimizeAction: "hide" }).minimizeAction, "tray");
  for (const key of ["todoEnabled", "musicEnabled", "agentStatusEnabled", "mailEnabled", "shelfEnabled", "shelfExpandOnDrop", "translationEnabled"]) {
    assert.equal(older[key], true, key);
    assert.equal(normalizeSettings({ [key]: false })[key], false, key);
    assert.equal(normalizeSettings({ [key]: "no" })[key], true, key);
  }
});

test("old default margins and scales move to the current defaults", () => {
  assert.equal(normalizeSettings({ marginY: 31 }).marginY, DEFAULT_SETTINGS.marginY);
  assert.equal(normalizeSettings({ marginY: 31, topEdgeLayoutVersion: 1 }).marginY, 31);
  const scaled = normalizeSettings({ collapsedScale: 0.81, expandedScale: 0.88 });
  assert.equal(scaled.collapsedScale, 0.82);
  assert.equal(scaled.expandedScale, 1.05);
});

test("normalizing saved settings keeps the first-launch defaults", () => {
  assert.deepEqual(normalizeSettings(DEFAULT_SETTINGS), DEFAULT_SETTINGS);
  assert.equal(isSameSettings(DEFAULT_SETTINGS, { ...DEFAULT_SETTINGS }), true);
  assert.equal(isSameSettings(DEFAULT_SETTINGS, { ...DEFAULT_SETTINGS, opacity: 60 }), false);
});

test("first launch uses the maintainer's layout, while saved settings missing a field keep older behavior", () => {
  assert.equal(DEFAULT_SETTINGS.appearanceMode, "classic");
  assert.equal(DEFAULT_SETTINGS.islandBackgroundColor, "#030303");
  assert.equal(DEFAULT_SETTINGS.islandCornerRadius, 24);
  assert.equal(DEFAULT_SETTINGS.collapsedScale, 1);
  assert.equal(DEFAULT_SETTINGS.expandedScale, 1);
  assert.equal(normalizeSettings({ collapsedScale: 0.96, expandedScale: 1.05, islandCornerRadius: 16 }).expandedScale, 1.05);
  assert.equal(normalizeSettings({ collapsedScale: 0.96, expandedScale: 1.05, islandCornerRadius: 16 }).islandCornerRadius, 16);
  assert.equal(DEFAULT_SETTINGS.expandTrigger, "hover");
  assert.equal(DEFAULT_SETTINGS.autoTuck, false);
  assert.equal(DEFAULT_SETTINGS.minimizeAction, "tuck");
  assert.equal(DEFAULT_SETTINGS.translationTarget, "island");

  const older = normalizeSettings({ opacity: 95 });
  assert.equal(older.expandTrigger, "click");
  assert.equal(older.autoTuck, false);
  assert.equal(older.minimizeAction, "tray");
  assert.equal(older.translationTarget, "window");
  assert.equal(older.shelfShowCount, false);
  assert.equal(older.hoverCollapseDelayMs, 400);
});

test("first launch takes the maintainer's settings of 0.3.5-beta.5; saved settings without a field keep the earlier default", () => {
  const changed = {
    topFilletRadius: [8, 8], islandCornerRadius: [24, 30], maxPanelHeight: [320, 490], panelWidth: [800, 560],
    pulseBrightness: [160, 100], islandBackgroundColor: ["#030303", "#000000"], collapsedDark: [false, false],
    agentAlertSeconds: [8, 5], agentRemindSeconds: [0, 60], carryOverIncompleteTodos: [false, true],
    autoTuck: [false, false], autoTuckSeconds: [120, 30], messageNotice: ["banner", "line"],
    lyricsOnline: [true, false], lyricsOnIsland: [true, false],
  };
  const older = normalizeSettings({ opacity: 95 });
  for (const [key, [first, earlier]] of Object.entries(changed)) {
    assert.equal(DEFAULT_SETTINGS[key], first, `first launch ${key}`);
    assert.equal(older[key], earlier, `saved without ${key}`);
  }
  assert.equal(DEFAULT_SETTINGS.collapsedScale, 1);
  assert.equal(DEFAULT_SETTINGS.lyricsOffsetMs, 0);
  assert.deepEqual(normalizeSettings(DEFAULT_SETTINGS), DEFAULT_SETTINGS);
});

test("legacy default presets are dropped and custom presets are capped", () => {
  const preset = (id, name) => ({ id, name, settings: DEFAULT_SETTINGS, createdAt: 1 });
  const merged = mergeWithDefaultSettingPresets([
    preset("default-white", "White"),
    preset("x", " 卡其 "),
    ...Array.from({ length: 8 }, (_, i) => preset(`p${i}`, `P${i}`)),
  ]);
  assert.equal(merged.length, MAX_CUSTOM_SETTING_PRESETS);
  assert.deepEqual(merged.map((p) => p.id), ["p0", "p1", "p2", "p3", "p4", "p5"]);
  assert.ok(merged.every((p) => p.isDefault === false));
  assert.equal(isDefaultSettingPreset("default-khaki"), true);
  assert.equal(isDefaultSettingPreset("p0"), false);
});

test("first launch stores the collapsed-text migration marker and uses defaults", () => {
  withStorage([], (values) => {
    assert.deepEqual(loadSettings(), DEFAULT_SETTINGS);
    assert.equal(values.get(COLLAPSED_TEXT_DEFAULT_MIGRATION_KEY), "1");
  });
});

test("existing settings get collapsed text turned on once by the migration", () => {
  withStorage([[STORAGE_KEY, JSON.stringify({ showCollapsedText: false, opacity: 80 })]], (values) => {
    const migrated = loadSettings();
    assert.equal(migrated.showCollapsedText, true);
    assert.equal(migrated.opacity, 80);
    assert.equal(values.get(COLLAPSED_TEXT_DEFAULT_MIGRATION_KEY), "1");
    assert.equal(JSON.parse(values.get(STORAGE_KEY)).showCollapsedText, true);
  });
  withStorage([[STORAGE_KEY, JSON.stringify({ showCollapsedText: false })], [COLLAPSED_TEXT_DEFAULT_MIGRATION_KEY, "1"]], () => {
    assert.equal(loadSettings().showCollapsedText, false);
  });
  withStorage([[STORAGE_KEY, "{broken"]], () => {
    assert.deepEqual(loadSettings(), DEFAULT_SETTINGS);
  });
});

test("stored presets are normalized with fallback names", () => {
  const stored = [{ id: "a", name: "  Mine  ", settings: { opacity: 1 }, createdAt: 5 }, { name: "" }, { id: "default-white", name: "x" }];
  withStorage([[SETTINGS_PRESETS_STORAGE_KEY, JSON.stringify(stored)]], () => {
    const presets = loadSettingPresets(t);
    assert.equal(presets.length, 2);
    assert.equal(presets[0].name, "Mine");
    assert.equal(presets[0].settings.opacity, 50);
    assert.equal(presets[1].name, "Preset 2");
    assert.equal(typeof presets[1].id, "string");
  });
  withStorage([[SETTINGS_PRESETS_STORAGE_KEY, "{}"]], () => assert.deepEqual(loadSettingPresets(t), []));
});

test("taking the appearance from other settings keeps todo and tuck behavior", () => {
  const current = {
    ...DEFAULT_SETTINGS,
    opacity: 60,
    islandOpacity: 75,
    idleDim: true,
    idleDimSeconds: 45,
    idleDimOpacity: 25,
    pulseColor: "#123456",
    showTitle: true,
    carryOverIncompleteTodos: true,
    rotateTodos: true,
    todoRotationSeconds: 12,
    autoTuck: true,
    autoTuckSeconds: 90,
    marginY: 48,
    showIdleTodoCount: false,
  };
  const next = withThemeFrom(current, DEFAULT_SETTINGS);

  assert.equal(next.opacity, DEFAULT_SETTINGS.opacity);
  assert.equal(next.islandOpacity, DEFAULT_SETTINGS.islandOpacity);
  assert.equal(next.idleDim, true);
  assert.equal(next.idleDimSeconds, 45);
  assert.equal(next.idleDimOpacity, 25);
  assert.equal(next.pulseColor, DEFAULT_SETTINGS.pulseColor);
  assert.equal(next.showTitle, true);
  const layout = withLayoutFrom(current, DEFAULT_SETTINGS);
  assert.equal(layout.showTitle, DEFAULT_SETTINGS.showTitle);
  assert.equal(layout.opacity, 60);
  assert.equal(layout.islandOpacity, 75);
  assert.equal(layout.idleDim, true);
  assert.equal(layout.pulseColor, "#123456");
  assert.equal(next.carryOverIncompleteTodos, true);
  assert.equal(next.rotateTodos, true);
  assert.equal(next.todoRotationSeconds, 12);
  assert.equal(next.autoTuck, true);
  assert.equal(next.autoTuckSeconds, 90);
  assert.equal(next.marginY, 48);
  assert.equal(next.showIdleTodoCount, false);
  assert.deepEqual(withThemeFrom(DEFAULT_SETTINGS, DEFAULT_SETTINGS), DEFAULT_SETTINGS);
  assert.deepEqual(withLayoutFrom(DEFAULT_SETTINGS, DEFAULT_SETTINGS), DEFAULT_SETTINGS);
});

test("every page has the panel's height; only the cards that open by themselves fit their rows (C27)", async () => {
  const { getExpandedIslandHeight } = await import("../../../src/desktop/ui/windows/island/expandedHeight.ts");
  assert.equal(getExpandedIslandHeight({ maxPanelHeight: 420 }), 420);
  assert.equal(getExpandedIslandHeight({ maxPanelHeight: 420, panel: { height: 180 } }), 180);
  assert.ok(getExpandedIslandHeight({ maxPanelHeight: 420, panel: { height: 186 }, popup: true }) < 186);
  assert.equal(getExpandedIslandHeight({ maxPanelHeight: 420, panel: { saving: 4 }, popup: true }), getExpandedIslandHeight({ maxPanelHeight: 420, popup: true }) - 4);
  assert.equal("clipboardVisibleRows" in normalizeSettings({ clipboardVisibleRows: 4 }), false);
});

test("file shelf settings default for older settings and only take known values", () => {
  const older = normalizeSettings({});
  assert.equal(older.shelfAutoCleanupDays, 0);
  assert.equal(older.shelfRemoveMissing, false);
  assert.equal(older.shelfRemoveAfterDragOut, false);
  assert.equal(older.shelfMaxItems, 100);
  assert.equal(older.shelfDoubleClick, "open");
  assert.equal(older.shelfShowCount, false);
  assert.equal(normalizeSettings({ shelfAutoCleanupDays: 7 }).shelfAutoCleanupDays, 7);
  assert.equal(normalizeSettings({ shelfAutoCleanupDays: 3 }).shelfAutoCleanupDays, 0);
  assert.equal(normalizeSettings({ shelfAutoCleanupDays: "7" }).shelfAutoCleanupDays, 0);
  assert.equal(normalizeSettings({ shelfMaxItems: 5 }).shelfMaxItems, 20);
  assert.equal(normalizeSettings({ shelfMaxItems: 999 }).shelfMaxItems, 200);
  assert.equal(normalizeSettings({ shelfDoubleClick: "reveal" }).shelfDoubleClick, "reveal");
  assert.equal(normalizeSettings({ shelfDoubleClick: "delete" }).shelfDoubleClick, "open");
  assert.equal(normalizeSettings({ shelfRemoveMissing: true, shelfShowCount: true }).shelfShowCount, true);
});

test("game mode keeps quiet and tucks by default while keeping explicit user choices", () => {
  const older = normalizeSettings({});
  assert.equal(older.gameDoNotDisturb, true);
  assert.equal(older.gameAutoTuck, true);
  assert.equal(normalizeSettings({ gameDoNotDisturb: false, gameAutoTuck: false }).gameAutoTuck, false);
  assert.equal(normalizeSettings({ gameDoNotDisturb: false }).gameDoNotDisturb, false);
  assert.equal(normalizeSettings({ gameAutoTuck: true }).gameAutoTuck, true);
  assert.equal(normalizeSettings({ gameDoNotDisturb: "no", gameAutoTuck: "no" }).gameAutoTuck, true);
  assert.equal(normalizeSettings({ gameDoNotDisturb: "no" }).gameDoNotDisturb, true);
});

test("hovering takes the keyboard only when asked", () => {
  assert.equal(normalizeSettings({}).hoverTakesKeyboard, false);
  assert.equal(normalizeSettings({ hoverTakesKeyboard: true }).hoverTakesKeyboard, true);
  assert.equal(normalizeSettings({ hoverTakesKeyboard: "yes" }).hoverTakesKeyboard, false);
});

test("translation opens in its window unless the island page was chosen", () => {
  assert.equal(normalizeSettings({}).translationTarget, "window");
  assert.equal(normalizeSettings({ translationTarget: "island" }).translationTarget, "island");
  assert.equal(normalizeSettings({ translationTarget: "page" }).translationTarget, "window");
});

test("settings saved with the paper todo style read without it: there is one todo page", () => {
  const older = normalizeSettings({ todoStyle: "paper", todoBackgroundColor: "#f8f4e9" });
  assert.ok(!("todoStyle" in older) && !("todoBackgroundColor" in older));
  assert.ok(!("todoStyle" in DEFAULT_SETTINGS) && !("todoBackgroundColor" in DEFAULT_SETTINGS));
});

test("screenshot guide lines are on unless turned off, old settings included", () => {
  assert.equal(DEFAULT_SETTINGS.screenshotGuides, true);
  assert.equal(normalizeSettings({ opacity: 95 }).screenshotGuides, true);
  assert.equal(normalizeSettings({ screenshotGuides: false }).screenshotGuides, false);
});

test("the island layer shortcut counts only when it was set in settings, so the key 0.3.11 stored by default is dropped", () => {
  assert.equal(DEFAULT_SETTINGS.islandLayerShortcut, "");
  assert.equal(normalizeSettings({}).islandLayerShortcut, "");
  assert.equal(normalizeSettings({ islandLayerShortcut: "Ctrl+Alt+B" }).islandLayerShortcut, "");
  assert.equal(normalizeSettings({ islandLayerShortcut: "Ctrl+Alt+B", islandLayerShortcutChosen: "yes" }).islandLayerShortcut, "");
  const chosen = normalizeSettings({ islandLayerShortcut: " Ctrl+Alt+B ", islandLayerShortcutChosen: true });
  assert.equal(chosen.islandLayerShortcut, "Ctrl+Alt+B");
  assert.equal(chosen.islandLayerShortcutChosen, true);
});
