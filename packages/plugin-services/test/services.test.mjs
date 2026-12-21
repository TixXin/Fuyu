import assert from "node:assert/strict";
import { test } from "node:test";
import * as services from "@fuyu/plugin-services";

const definitions = Object.values(services).filter((value) => services.isServiceDefinition(value));

test("SERVICES names every built-in service the package defines, with its version", () => {
  assert.deepEqual([...services.SERVICES, ...services.EXPERIMENTAL_SERVICES].sort(), definitions.map((definition) => definition.name).sort());
  assert.ok(services.SERVICES.includes("timers/v1"));
  assert.ok(services.SERVICES.includes("translator/v1"));
  assert.ok(services.SERVICES.includes("ai/v1"));
  assert.ok(services.SERVICES.includes("ask/v1"));
  assert.ok(services.SERVICES.includes("text-actions/v1"));
  assert.ok(services.SERVICES.includes("reminders/v1"));
  assert.ok(services.SERVICES.includes("calendar/v1"));
  assert.ok(services.SERVICES.includes("file-shelf/v1"));
  assert.ok(services.SERVICES.includes("screenshot.actions/v1"));
  assert.ok(services.SERVICES.includes("secrets/v1"));
  assert.ok(services.SERVICES.includes("media/v1"));
  assert.ok(services.SERVICES.includes("clipboard/v1"));
  assert.ok(services.SERVICES.includes("agents/v1"));
  assert.ok(services.SERVICES.includes("agents.control/v1"));
  assert.ok(services.SERVICES.includes("agents.transcript/v1"));
  assert.ok(services.SERVICES.includes("approvals/v1"));
  assert.ok(services.SERVICES.includes("fuyu.countdown/v1"));
  assert.ok(services.SERVICES.includes("fuyu.pomodoro/v1"));
  assert.ok(services.SERVICES.includes("fuyu.stock/v1"));
  assert.ok(services.SERVICES.includes("fuyu.weather/v1"));
  assert.ok(services.SERVICES.includes("fuyu.world-clock/v1"));
  assert.ok(services.SERVICES.includes("system-control/v1"));
  assert.ok(services.SERVICES.includes("appearance/v1"));
  assert.deepEqual(Object.keys(services.appearanceV1.methods).sort(), ["clearMood", "current", "get", "moods", "report", "setMood", "themes"]);
  assert.deepEqual(Object.keys(services.appearanceV1.events).sort(), ["changed", "moodChanged"]);
  assert.ok(services.SERVICES.includes("sound/v1"));
  assert.deepEqual(Object.keys(services.soundV1.methods).sort(), ["events", "packs", "play", "reportPacks", "setPolicy"]);
  assert.deepEqual(Object.keys(services.soundV1.events).sort(), ["changed", "playRequested"]);
  assert.deepEqual(Object.keys(services.systemControlV1.events), ["changed"]);
  for (const name of services.SERVICES) assert.match(name, services.SERVICE_NAME);
  assert.ok(Object.isFrozen(services.SERVICES));
});

test("system-context/v1 is a stable service in the official list, and only the E119 and E125 experimental services are experimental", () => {
  assert.equal(services.systemContextV1.name, "system-context/v1");
  assert.deepEqual(Object.keys(services.systemContextV1.events).sort(), [...services.SYSTEM_CONTEXT_EVENTS].sort());
  assert.ok(services.SERVICES.includes("system-context/v1"), "it graduated on 2026-12-04");
  assert.deepEqual([...services.EXPERIMENTAL_SERVICES].sort(), ["fuyu.desktop-widgets/v1", "notifications/v1", "selection/v1", "windows.manage/v1"]);
  assert.deepEqual(Object.keys(services.fuyuDesktopWidgetsV1.methods).sort(), ["add", "list", "remove", "status", "update"]);
  assert.deepEqual(Object.keys(services.fuyuDesktopWidgetsV1.events).sort(), ["instanceAdded", "instanceChanged", "instanceRemoved"]);
  assert.ok(!services.SERVICES.includes(services.fuyuDesktopWidgetsV1.name));
});

test("selection/v1, windows.manage/v1 and notifications/v1 declare what E119.10-12 implement", () => {
  assert.deepEqual(Object.keys(services.selectionV1.methods).sort(), ["get", "permissions"]);
  assert.deepEqual(services.selectionV1.events, {});
  assert.deepEqual(Object.keys(services.windowsManageV1.methods).sort(), ["focus", "list", "minimize", "move", "permissions", "resize", "snap"]);
  assert.deepEqual([...services.WINDOWS_MANAGE_WRITE_METHODS].sort(), ["focus", "minimize", "move", "resize", "snap"]);
  assert.ok(services.SNAP_LAYOUTS.includes("left-half") && services.SNAP_LAYOUTS.includes("maximize"));
  assert.deepEqual(Object.keys(services.notificationsV1.methods).sort(), ["close", "permissions", "show"]);
  assert.deepEqual(Object.keys(services.notificationsV1.events), ["action"]);
  for (const definition of [services.selectionV1, services.windowsManageV1, services.notificationsV1]) assert.ok(!services.SERVICES.includes(definition.name), definition.name);
});

test("commands/v1 opens and drives command views, and the view limits are published", () => {
  assert.deepEqual(Object.keys(services.commandsV1.methods).sort(), ["action", "closeView", "list", "run", "setKeybinding", "view"]);
  assert.deepEqual(Object.keys(services.commandsV1.events).sort(), ["changed", "viewUpdated"]);
  assert.equal(services.commandsV1.methods.view.timeoutMs, services.COMMAND_VIEW_LIMITS.viewTimeoutMs);
  assert.equal(services.commandsV1.methods.action.timeoutMs, services.COMMAND_VIEW_LIMITS.actionTimeoutMs);
  assert.deepEqual([...services.COMMAND_VIEW_TYPES], ["list", "grid", "detail", "form"]);
  assert.equal(services.COMMAND_VIEW_LIMITS.depth, 8);
  assert.ok(services.VIEW_RESERVED_SHORTCUTS.includes("mod+k"));
});

test("accounts/v1 is a stable service, has only its owner-only changed event and gives sign-in the time a person needs", () => {
  assert.equal(services.accountsV1.name, "accounts/v1");
  assert.deepEqual(Object.keys(services.accountsV1.methods).sort(), ["request", "signIn", "signOut", "status"]);
  assert.deepEqual(Object.keys(services.accountsV1.events), ["changed"], "changed goes only to the owning plugin (tests/unit/plugin/plugin-accounts.test.mjs)");
  assert.ok(services.accountsV1.methods.signIn.timeoutMs >= services.SIGN_IN_TIMEOUT_SECONDS * 1000);
  assert.ok(!services.EXPERIMENTAL_SERVICES.includes("accounts/v1") && services.SERVICES.includes("accounts/v1"), "it graduated on 2026-12-03");
});

test("capture/v1, ocr/v1, drag/v1 and rich media/clipboard contracts are stable services", () => {
  for (const name of ["capture/v1", "ocr/v1", "drag/v1"]) {
    assert.ok(services.SERVICES.includes(name), name);
    assert.ok(!services.EXPERIMENTAL_SERVICES.includes(name), name);
  }
  assert.deepEqual(Object.keys(services.captureV1.methods).sort(), ["capture", "displays", "permissions", "targets"]);
  assert.deepEqual(Object.keys(services.ocrV1.methods).sort(), ["readQr", "recognize"]);
  assert.deepEqual(Object.keys(services.dragV1.methods).sort(), ["permissions", "start"]);
  assert.deepEqual(Object.keys(services.mediaV1.methods).sort(), ["next", "nowPlaying", "playPause", "previous", "seek", "sessions"]);
  assert.deepEqual(Object.keys(services.clipboardV1.events).sort(), ["captured", "changed"]);
});

test("biometrics/v1 is a stable host-only service with no events and an interactive timeout", () => {
  assert.equal(services.biometricsV1.name, "biometrics/v1");
  assert.deepEqual(Object.keys(services.biometricsV1.methods).sort(), ["authenticate", "available", "permissions"]);
  assert.deepEqual(services.biometricsV1.events, {});
  assert.ok(services.biometricsV1.methods.authenticate.timeoutMs >= services.BIOMETRICS_TIMEOUT_SECONDS * 1000);
  assert.ok(!services.EXPERIMENTAL_SERVICES.includes("biometrics/v1") && services.SERVICES.includes("biometrics/v1"));
});

test("desktop.canvas/v1 and settings.kv/v1 are stable L0 primitive services", () => {
  assert.equal(services.desktopCanvasV1.name, "desktop.canvas/v1");
  assert.deepEqual(Object.keys(services.desktopCanvasV1.methods).sort(), [
    "displays",
    "ensureAddGrant",
    "grantStatus",
    "listMedia",
    "pickMedia",
    "removeMedia",
    "state",
    "syncOwnedWidgets",
  ]);
  assert.deepEqual(Object.keys(services.desktopCanvasV1.events), ["grantDecision"]);
  assert.ok(services.SERVICES.includes("desktop.canvas/v1") && !services.EXPERIMENTAL_SERVICES.includes("desktop.canvas/v1"));

  assert.equal(services.settingsKvV1.name, "settings.kv/v1");
  assert.deepEqual(Object.keys(services.settingsKvV1.methods).sort(), ["cas", "get", "keys"]);
  assert.deepEqual(Object.keys(services.settingsKvV1.events), ["changed"]);
  assert.ok(services.SERVICES.includes("settings.kv/v1") && !services.EXPERIMENTAL_SERVICES.includes("settings.kv/v1"));
});
