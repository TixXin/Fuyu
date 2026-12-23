import assert from "node:assert/strict";
import test from "node:test";
import { hasLoadedI18n, preloadI18n } from "../../../src/desktop/ui/i18n/runtime.ts";
import { serviceFeaturesForWindow } from "../../../src/desktop/ui/windowServicesMap.ts";

test("lightweight windows load zero feature window services while interactive windows load only needed ones", () => {
  for (const kind of ["pin", "drag-grid", "clipboard-preview", "tray-menu", "onboarding"]) {
    assert.deepEqual(serviceFeaturesForWindow(kind), [], kind);
  }
  assert.deepEqual(serviceFeaturesForWindow("translation"), ["ai-services"]);
  assert.deepEqual(serviceFeaturesForWindow("desktop-widgets"), ["calendar", "timer", "todos"]);
  assert.deepEqual(serviceFeaturesForWindow("clipboard"), ["ai-services", "clipboard"]);
  assert.deepEqual(serviceFeaturesForWindow("screenshot"), ["agent-status", "ai-services", "file-shelf"]);
  assert.equal(serviceFeaturesForWindow("settings").includes("todos"), false);
  assert.equal(serviceFeaturesForWindow("settings").includes("agent-status"), true);
  const island = serviceFeaturesForWindow(null);
  for (const kind of ["settings", "screenshot", "clipboard", "translation", "desktop-widgets"]) {
    assert.deepEqual(serviceFeaturesForWindow(kind).filter((feature) => !island.includes(feature)), [], kind);
  }
  assert.ok(island.includes("messages"));
});

test("preloadI18n loads only core copy for lightweight windows and layers settings and onboarding slices on demand", async () => {
  assert.equal(hasLoadedI18n("en", "pin"), false);
  const pinEn = await preloadI18n("en", "pin");
  assert.equal(pinEn.trayMenu.quit, "Quit");
  assert.equal(pinEn.settings.project.appName, "Fuyu");
  assert.equal("pluginHost" in pinEn.settings, false);
  assert.equal("hello" in pinEn.onboarding, false);
  assert.equal(hasLoadedI18n("en", "pin"), true);
  assert.equal(hasLoadedI18n("en", "settings"), false);
  assert.equal(hasLoadedI18n("en", null), false);

  const mainEn = await preloadI18n("en", null);
  assert.equal(typeof mainEn.onboarding.islandName, "string");
  assert.equal(typeof mainEn.island.v2Migration.notice(1), "string");
  assert.equal("pluginViews" in mainEn, false);
  assert.equal("pluginHost" in mainEn.settings, false);
  assert.equal("plugins" in mainEn.settings, false);
  assert.equal(hasLoadedI18n("en", null), true);
  assert.equal(hasLoadedI18n("zh-CN", null), false);
  assert.equal(hasLoadedI18n("en", "onboarding"), false);

  const onboardingEn = await preloadI18n("en", "onboarding");
  assert.equal(typeof onboardingEn.onboarding.hello.title, "string");
  assert.equal(onboardingEn.settings.categories.appearance, "Position and size");
  assert.equal(hasLoadedI18n("en", "settings"), true);
  assert.equal(hasLoadedI18n("en", "onboarding"), true);
  assert.equal(hasLoadedI18n("zh-CN", null), false);

  const upgradedZh = await preloadI18n("zh-CN", null);
  assert.equal(typeof upgradedZh.island.v2Migration.notice(2), "string");
  assert.equal(typeof upgradedZh.settings.categories.appearance, "string");
  assert.equal(typeof upgradedZh.onboarding.hello.title, "string");
  assert.equal(hasLoadedI18n("zh-CN", "settings"), true);
  assert.equal(hasLoadedI18n("zh-CN", "onboarding"), true);
});
