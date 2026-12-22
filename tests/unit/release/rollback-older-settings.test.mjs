import assert from "node:assert/strict";
import test from "node:test";
import { mergeRollbackPreferences } from "../../../src/desktop/ui/features/updater/rollback.ts";
import { UPDATE_PREFERENCES_KEY } from "../../../src/desktop/ui/features/updater/storage.ts";
import { SETTINGS_FILE_SYNCED_KEY } from "../../../src/desktop/ui/lib/settings-backup/storage.ts";

const LISTED_BY_BETA_1 = [
  "fuyu-settings",
  "fuyu-setting-presets",
  "fuyu-locale",
  "fuyu-translation-settings",
  "fuyu-music-sources",
  "fuyu-qq-notifications-enabled",
  "fuyu-wechat-reminders-enabled",
  "fuyu-wechat-expose-ui",
  "fuyu-wechat-hide-taskbar-button",
  "fuyu-wechat-watch-contacts",
  "fuyu-wechat-watch-allow-mentions",
  "fuyu-qq-mail-settings",
  "fuyu-qq-mail-remote-images",
  "fuyu-collapsed-items",
  "fuyu-island-pages",
  "fuyu-side-docks",
  "fuyu-desktop-widgets",
  "fuyu-page-icons",
  "fuyu-custom-panels",
  "fuyu-collapsed-text",
  "fuyu-screenshot-annotation",
  "fuyu-screenshot-settings",
  "fuyu-save-directory",
  "fuyu-update-channel",
  "fuyu-update-preferences",
  "fuyu-agent-sounds",
  "fuyu-agent-session-filters",
  "fuyu-plugin-notice-mutes",
  "fuyu-agent-approval",
  "fuyu-agent-push",
  "fuyu-official-reset-feed",
  "fuyu-lyrics-offsets",
  "fuyu-lyrics-source-offsets",
  "fuyu-tray-menu-layout",
  "fuyu-voice-input",
  "fuyu-todo-prefs",
  "fuyu-calendar-prefs",
  "fuyu-battery-prefs",
  "fuyu-clock-prefs",
  "fuyu-break-reminders",
  "fuyu-market-plugins",
  "fuyu-actions",
  "fuyu-plugin-storage",
  "fuyu-shell-integration",
];
const LISTED_BY_BETA_2 = LISTED_BY_BETA_1.filter((key) => key !== "fuyu-update-channel");

function fingerprintOfThatVersion(listed, keys) {
  const text = JSON.stringify(listed.filter((key) => keys[key] !== undefined).map((key) => [key, keys[key]]));
  let hash = 0x811c9dc5;
  for (let at = 0; at < text.length; at += 1) {
    hash ^= text.charCodeAt(at);
    hash = Math.imul(hash, 0x01000193);
  }
  return `${(hash >>> 0).toString(16)}:${text.length}`;
}

const everyKey = Object.fromEntries(LISTED_BY_BETA_1.map((key) => [key, key === UPDATE_PREFERENCES_KEY ? "{\"autoUpdate\":\"install\"}" : "\"x\""]));
const goBackTo = (targetVersion, snapshot, switchToStable = false) => mergeRollbackPreferences(snapshot, { targetVersion, skipVersion: "0.4.1", switchToStable });

test("0.4.0-beta.1 still counts the update channel, so its settings keep the skipped version", () => {
  for (const channel of ["stable", "beta"]) {
    for (const switchToStable of [false, true]) {
      const snapshot = { ...everyKey, "fuyu-update-channel": channel };
      const merged = goBackTo("0.4.0-beta.1", snapshot, switchToStable);
      assert.equal(merged[SETTINGS_FILE_SYNCED_KEY], fingerprintOfThatVersion(LISTED_BY_BETA_1, snapshot));
      assert.equal(JSON.parse(merged[UPDATE_PREFERENCES_KEY]).skippedVersion, "0.4.1");
    }
  }
  const { "fuyu-update-channel": _, ...neverPicked } = everyKey;
  assert.equal(goBackTo("0.4.0-beta.1", neverPicked)[SETTINGS_FILE_SYNCED_KEY], fingerprintOfThatVersion(LISTED_BY_BETA_1, neverPicked));
});

test("later versions do not count the channel, and every key they list is still known here", () => {
  for (const version of ["0.4.0-beta.2", "0.4.0-beta.3", "0.4.0"]) {
    assert.equal(goBackTo(version, everyKey)[SETTINGS_FILE_SYNCED_KEY], fingerprintOfThatVersion(LISTED_BY_BETA_2, everyKey), version);
  }
});
