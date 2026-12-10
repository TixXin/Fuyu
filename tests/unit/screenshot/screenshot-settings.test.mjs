import assert from "node:assert/strict";
import test from "node:test";
import {
  autoAfterSelect,
  DEFAULT_SCREENSHOT_SETTINGS,
  normalizeScreenshotSettings,
  saveFolderOf,
  saveTargetOf,
  shortcutConfig,
} from "../../../src/desktop/ui/features/screenshot/settings.ts";

test("missing or broken screenshot settings fall back to Ctrl+Shift+digits, no PrintScreen and a 3 s card", () => {
  assert.deepEqual(normalizeScreenshotSettings(null), DEFAULT_SCREENSHOT_SETTINGS);
  assert.deepEqual(normalizeScreenshotSettings("x"), DEFAULT_SCREENSHOT_SETTINGS);
  assert.equal(DEFAULT_SCREENSHOT_SETTINGS.shortcuts.pins, "", "the global pins shortcut starts unset");
  assert.equal(DEFAULT_SCREENSHOT_SETTINGS.shortcuts.delayed, "", "the delayed screenshot shortcut starts unset");
  assert.equal(DEFAULT_SCREENSHOT_SETTINGS.delaySeconds, 3);
  assert.equal(DEFAULT_SCREENSHOT_SETTINGS.printScreen, false);
});

test("a cleared shortcut stays off, odd values are replaced, and the folder is trimmed", () => {
  const settings = normalizeScreenshotSettings({
    shortcuts: { region: "Alt+Q", copy: "", text: 3, delayed: "Ctrl+Shift+9", pins: "x".repeat(80) },
    printScreen: true,
    delaySeconds: 10,
    saveFolder: "  D:\\Shots  ",
    cardSeconds: 9,
    version: 2,
  });
  assert.equal(settings.shortcuts.region, "Alt+Q");
  assert.equal(settings.shortcuts.copy, "");
  assert.equal(settings.shortcuts.text, "Ctrl+Shift+3");
  assert.equal(settings.shortcuts.delayed, "Ctrl+Shift+9");
  assert.equal(settings.shortcuts.pins, "");
  assert.equal(settings.delaySeconds, 10);
  assert.equal(normalizeScreenshotSettings({ delaySeconds: 7 }).delaySeconds, 3);
  assert.equal(settings.printScreen, true);
  assert.equal(settings.saveFolder, "D:\\Shots");
  assert.equal(settings.cardSeconds, 3);
  assert.equal(settings.historyDays, 7);
  assert.equal(normalizeScreenshotSettings({ historyDays: 30 }).historyDays, 30);
  assert.equal(normalizeScreenshotSettings({}).historyText, true, "reading text in history screenshots is on by default");
  assert.equal(normalizeScreenshotSettings({ historyText: false }).historyText, false);
  assert.equal(normalizeScreenshotSettings({}).agentSource, true, "sending to an agent says where the screenshot came from by default");
  assert.equal(normalizeScreenshotSettings({ agentSource: false }).agentSource, false);
  assert.equal(normalizeScreenshotSettings({}).restorePins, true, "pins come back after a restart by default");
  assert.equal(normalizeScreenshotSettings({ restorePins: false }).restorePins, false);
  assert.equal(normalizeScreenshotSettings({ cardSeconds: 0, version: 2 }).cardSeconds, 0);
  assert.equal(normalizeScreenshotSettings({ cardSeconds: 8 }).cardSeconds, 3, "the 8 s default saved before version 2 moves to 3 s");
});

test("the native side gets every action in order, and an empty folder means the default", () => {
  assert.deepEqual(shortcutConfig(DEFAULT_SCREENSHOT_SETTINGS).map(({ action }) => action), ["region", "copy", "text", "translate", "long", "record", "fullscreen", "last", "delayed", "pins"]);
  assert.equal(saveFolderOf(DEFAULT_SCREENSHOT_SETTINGS), undefined);
  assert.equal(saveFolderOf({ ...DEFAULT_SCREENSHOT_SETTINGS, saveFolder: "D:\\Shots" }), "D:\\Shots");
});

test("saved screenshots are PNG unless JPEG or WebP was picked, and the format goes with every save", () => {
  assert.equal(normalizeScreenshotSettings({}).saveFormat, "png", "settings saved before the option load as PNG");
  assert.equal(normalizeScreenshotSettings({ saveFormat: "jpeg" }).saveFormat, "jpeg");
  assert.equal(normalizeScreenshotSettings({ saveFormat: "webp" }).saveFormat, "webp");
  assert.equal(normalizeScreenshotSettings({ saveFormat: "gif" }).saveFormat, "png");
  assert.deepEqual(saveTargetOf({ ...DEFAULT_SCREENSHOT_SETTINGS, saveFolder: "D:\\Shots", saveFormat: "webp" }, "Fuyu"), { folder: "D:\\Shots", folderName: "Fuyu", format: "webp", fileName: undefined });
});

test("a file name template is kept trimmed, too long a one is dropped, and an empty one leaves the old name to the native side", () => {
  assert.equal(normalizeScreenshotSettings({}).fileName, "");
  assert.equal(normalizeScreenshotSettings({ fileName: "  {app}_{date}  " }).fileName, "{app}_{date}");
  assert.equal(normalizeScreenshotSettings({ fileName: "x".repeat(121) }).fileName, "");
  assert.equal(normalizeScreenshotSettings({ fileName: 42 }).fileName, "");
  assert.equal(saveTargetOf({ ...DEFAULT_SCREENSHOT_SETTINGS, fileName: "{title}" }, "Fuyu").fileName, "{title}");
});

test("recording settings default to MP4 at 30 fps with system sound, and bad values fall back", () => {
  assert.deepEqual(normalizeScreenshotSettings({}).record, { fps: 30, quality: "standard", systemAudio: true, microphone: false, format: "mp4", ownWindows: false });
  assert.deepEqual(
    normalizeScreenshotSettings({ record: { fps: 60, quality: "high", systemAudio: false, microphone: true, format: "gif", ownWindows: true } }).record,
    { fps: 60, quality: "high", systemAudio: false, microphone: true, format: "gif", ownWindows: true },
  );
  assert.deepEqual(
    normalizeScreenshotSettings({ record: { fps: 24, quality: "ultra", systemAudio: "yes", microphone: "yes", format: "webm", ownWindows: "yes" } }).record,
    { fps: 30, quality: "standard", systemAudio: true, microphone: false, format: "mp4", ownWindows: false },
  );
});

test("a plain screenshot shows the toolbar unless copy, save or both was picked, and only the plain one acts on its own", () => {
  assert.equal(normalizeScreenshotSettings({}).afterSelect, "toolbar", "settings saved before the option keep the toolbar");
  assert.equal(normalizeScreenshotSettings({ afterSelect: "both" }).afterSelect, "both");
  assert.equal(normalizeScreenshotSettings({ afterSelect: "print" }).afterSelect, "toolbar");
  const save = { ...DEFAULT_SCREENSHOT_SETTINGS, afterSelect: "save" };
  assert.equal(autoAfterSelect("region", DEFAULT_SCREENSHOT_SETTINGS), null);
  assert.equal(autoAfterSelect("region", save), "save");
  for (const mode of ["copy", "text", "translate", "long", "record", "fullscreen", undefined]) assert.equal(autoAfterSelect(mode, save), null, `${mode} keeps its own behaviour`);
});
