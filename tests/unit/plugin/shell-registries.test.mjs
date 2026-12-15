import assert from "node:assert/strict";
import test from "node:test";
import {
  collectCollapsedLayoutItems,
  filterUnavailableWidgetSizes,
  isCollapsedItemHiddenByAvailability,
  registerCollapsedItemAvailability,
  registerCollapsedLayoutItems,
  registerCollapsedPreviewGlyph,
  registerWidgetAvailability,
  renderCollapsedPreviewGlyph,
} from "../../../src/desktop/ui/features/plugin-kernel/layoutPreviewRegistry.ts";
import {
  getTrayAgentsProvider,
  getTrayMediaProvider,
  getTrayMeetingProvider,
  getTrayScreenshotDelays,
  getTrayShortcutProvider,
  registerTrayAgentsProvider,
  registerTrayMediaProvider,
  registerTrayMeetingProvider,
  registerTrayScreenshotDelays,
  registerTrayShortcutProvider,
} from "../../../src/desktop/ui/features/plugin-kernel/trayRegistry.ts";
import {
  getOnboardingAgentNotice,
  getOnboardingFileShelfWatcher,
  getOnboardingPushInstallExtras,
  getOnboardingRemoteHosts,
  getOnboardingSetupStep,
  registerOnboardingAgentNotice,
  registerOnboardingFileShelfWatcher,
  registerOnboardingPushInstallExtra,
  registerOnboardingRemoteHosts,
  registerOnboardingSetupStep,
} from "../../../src/desktop/ui/features/plugin-kernel/onboardingRegistry.ts";

test("layoutPreviewRegistry registers and cleans up glyphs, items and availability filters", () => {
  const disposeGlyph = registerCollapsedPreviewGlyph("test-prefix:", (id) => (id === "test-prefix:a" ? "glyph-a" : null));
  const disposeItems = registerCollapsedLayoutItems("test-plugin", () => [["test-item", "Test Item"]]);
  let available = false;
  let probes = 0;
  const store = { owner: "system-widgets", probe: () => { probes += 1; }, subscribe: () => () => undefined, available: () => available };
  const disposeCollapsed = registerCollapsedItemAvailability("battery-test", store);
  const disposeWidget = registerWidgetAvailability("battery-widget", store);
  try {
    assert.equal(renderCollapsedPreviewGlyph("test-prefix:a"), "glyph-a");
    assert.equal(renderCollapsedPreviewGlyph("unknown"), null);
    assert.deepEqual(collectCollapsedLayoutItems(null, {}), [["test-item", "Test Item"]]);
    assert.equal(isCollapsedItemHiddenByAvailability("battery-test"), true);
    assert.equal(isCollapsedItemHiddenByAvailability("battery-test", () => false), false);
    const filtered = filterUnavailableWidgetSizes((id) => (id === "battery-widget" ? ["s", "m"] : ["s"]));
    assert.equal(filtered("battery-widget"), null);
    assert.deepEqual(filtered("other"), ["s"]);
    const filteredDisabled = filterUnavailableWidgetSizes((id) => (id === "battery-widget" ? ["s", "m"] : ["s"]), () => false);
    assert.deepEqual(filteredDisabled("battery-widget"), ["s", "m"]);
    assert.equal(probes, 0);
    available = true;
    assert.equal(isCollapsedItemHiddenByAvailability("battery-test"), false);
    assert.deepEqual(filtered("battery-widget"), ["s", "m"]);
  } finally {
    disposeGlyph();
    disposeItems();
    disposeCollapsed();
    disposeWidget();
  }
  assert.equal(renderCollapsedPreviewGlyph("test-prefix:a"), null);
  assert.deepEqual(collectCollapsedLayoutItems(null, {}), []);
});

test("trayRegistry returns null/empty when providers are absent and restores on dispose", () => {
  assert.equal(getTrayMediaProvider(), null);
  assert.equal(getTrayMeetingProvider(), null);
  assert.equal(getTrayAgentsProvider(), null);
  assert.equal(getTrayShortcutProvider("clipboard"), null);
  assert.deepEqual(getTrayScreenshotDelays(), []);

  const media = { read: async () => null, command: async () => null };
  const meeting = { read: async () => null, join: async () => undefined };
  const agents = { read: async () => null };
  const shortcut = { readSync: () => "Ctrl+1" };
  const d1 = registerTrayMediaProvider(media);
  const d2 = registerTrayMeetingProvider(meeting);
  const d3 = registerTrayAgentsProvider(agents);
  const d4 = registerTrayShortcutProvider("screenshot", shortcut);
  const d5 = registerTrayScreenshotDelays([3, 5, 10]);
  try {
    assert.equal(getTrayMediaProvider(), media);
    assert.equal(getTrayMeetingProvider(), meeting);
    assert.equal(getTrayAgentsProvider(), agents);
    assert.equal(getTrayShortcutProvider("screenshot"), shortcut);
    assert.deepEqual(getTrayScreenshotDelays(), [3, 5, 10]);
  } finally {
    d1();
    d2();
    d3();
    d4();
    d5();
  }
  assert.equal(getTrayMediaProvider(), null);
  assert.deepEqual(getTrayScreenshotDelays(), []);
});

test("onboardingRegistry registers and disposes steps, actions and extras cleanly", () => {
  const step = () => null;
  const notice = () => undefined;
  const watcher = () => () => undefined;
  const hosts = async () => [{ host: "dev" }];
  const extra = () => null;
  const d1 = registerOnboardingSetupStep("push", step);
  const d2 = registerOnboardingAgentNotice(notice);
  const d3 = registerOnboardingFileShelfWatcher(watcher);
  const d4 = registerOnboardingRemoteHosts(hosts);
  const d5 = registerOnboardingPushInstallExtra("ssh-tunnel", extra);
  try {
    assert.equal(getOnboardingSetupStep("push"), step);
    assert.equal(getOnboardingAgentNotice(), notice);
    assert.equal(getOnboardingFileShelfWatcher(), watcher);
    assert.equal(getOnboardingRemoteHosts(), hosts);
    assert.deepEqual(getOnboardingPushInstallExtras(), [["ssh-tunnel", extra]]);
  } finally {
    d1();
    d2();
    d3();
    d4();
    d5();
  }
  assert.equal(getOnboardingSetupStep("push"), null);
  assert.equal(getOnboardingAgentNotice(), null);
  assert.equal(getOnboardingFileShelfWatcher(), null);
  assert.equal(getOnboardingRemoteHosts(), null);
  assert.deepEqual(getOnboardingPushInstallExtras(), []);
});
