import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { JELLYFISH_STYLES } from "../../../packages/plugin-services/src/index.mjs";
import { JELLYFISH_STYLES as SETTING_STYLES } from "../../../src/desktop/ui/lib/settings/settingsLimits.ts";
import { appearanceFile, DEFAULT_APPEARANCE, readAppearance, reportedAppearance, writeAppearance } from "../../../src/desktop/ui/features/theme-market/host/appearance.mjs";

const island = { window: "island" };

test("appearance/v1 knows every jellyfish look the island settings offer", () => {
  assert.deepEqual([...JELLYFISH_STYLES].sort(), [...SETTING_STYLES].sort());
});

test("only the island window itself may report the look, not a plugin or another window", () => {
  const forbidden = (caller) => assert.throws(() => reportedAppearance(DEFAULT_APPEARANCE, { jellyfishStyle: "neon" }, caller, 5), (error) => error.code === "forbidden");
  forbidden({ window: "island", plugin: "@someone/spoof" });
  forbidden({ window: "settings" });
  forbidden(undefined);
  assert.deepEqual(reportedAppearance(DEFAULT_APPEARANCE, { jellyfishStyle: "neon" }, island, 5), {
    ...DEFAULT_APPEARANCE,
    jellyfishStyle: "neon",
    at: 5,
  });
  for (const bad of [{}, { jellyfishStyle: "pixel" }, null]) assert.throws(() => reportedAppearance(DEFAULT_APPEARANCE, bad, island, 5), (error) => error.code === "bad-params");
});

test("reporting the same look again changes nothing, so no changed event goes out", () => {
  const current = { ...DEFAULT_APPEARANCE, jellyfishStyle: "flat", at: 3 };
  assert.equal(reportedAppearance(current, { jellyfishStyle: "flat" }, island, 9), current);
  assert.deepEqual(reportedAppearance(DEFAULT_APPEARANCE, { jellyfishStyle: "vector" }, island, 9), {
    ...DEFAULT_APPEARANCE,
    jellyfishStyle: "vector",
    at: 9,
  }, "the first report is recorded even when it is the default");
});

test("the last look survives a host restart, and a broken file falls back to vector", () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-appearance-"));
  try {
    const file = appearanceFile(join(dir, "nested"));
    assert.deepEqual(readAppearance(file), DEFAULT_APPEARANCE);
    writeAppearance(file, { jellyfishStyle: "chunky", at: 7 });
    assert.deepEqual(readAppearance(file), { ...DEFAULT_APPEARANCE, jellyfishStyle: "chunky", at: 7 });
    writeFileSync(file, "{not json");
    assert.deepEqual(readAppearance(file), DEFAULT_APPEARANCE);
    writeFileSync(file, JSON.stringify({ jellyfishStyle: "glitter", at: 7 }));
    assert.deepEqual(readAppearance(file), DEFAULT_APPEARANCE);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
