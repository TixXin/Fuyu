import assert from "node:assert/strict";
import test from "node:test";
import {
  DEFAULT_SYSTEM_LEVELS_CONFIG,
  readSystemLevelsConfig,
  shouldHideNativeOsd,
} from "../../../src/desktop/ui/features/system-levels/systemLevelsConfig.ts";

test("hideNativeOsd defaults to false and only accepts boolean true", () => {
  assert.deepEqual(DEFAULT_SYSTEM_LEVELS_CONFIG, { hideNativeOsd: false });
  assert.deepEqual(readSystemLevelsConfig({}), { hideNativeOsd: false });
  assert.deepEqual(readSystemLevelsConfig({ hideNativeOsd: "true" }), { hideNativeOsd: false });
  assert.deepEqual(readSystemLevelsConfig({ hideNativeOsd: false }), { hideNativeOsd: false });
  assert.deepEqual(readSystemLevelsConfig({ hideNativeOsd: true }), { hideNativeOsd: true });
});

test("shouldHideNativeOsd is Windows-only and yields to quiet mode and plugin disable", () => {
  const on = { hideNativeOsd: true };
  const off = { hideNativeOsd: false };
  assert.equal(shouldHideNativeOsd(on, { isMacOS: false, quiet: false, pluginEnabled: true }), true);
  assert.equal(shouldHideNativeOsd(off, { isMacOS: false, quiet: false, pluginEnabled: true }), false);
  assert.equal(shouldHideNativeOsd(on, { isMacOS: true, quiet: false, pluginEnabled: true }), false);
  assert.equal(shouldHideNativeOsd(on, { isMacOS: false, quiet: true, pluginEnabled: true }), false);
  assert.equal(shouldHideNativeOsd(on, { isMacOS: false, quiet: false, pluginEnabled: false }), false);
});
