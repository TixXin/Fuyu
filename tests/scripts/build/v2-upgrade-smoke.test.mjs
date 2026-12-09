import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { seedLegacyV2Home, verifyLegacyV2Upgrade } from "../../../scripts/release/v2-upgrade-smoke.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
const SCRIPT = path.join(ROOT, "scripts/release/v2-upgrade-smoke.mjs");

function makeMigratedV3(homeDir) {
  const v3 = path.join(homeDir, "plugins-v3");
  const weatherDir = path.join(v3, "data", "@fuyu", "weather");
  mkdirSync(weatherDir, { recursive: true });
  writeFileSync(
    path.join(v3, "v2-migrated.json"),
    JSON.stringify({ format: 1, migrated: ["focusd.timer", "focusd.claude-usage"] }),
    "utf8",
  );
  writeFileSync(
    path.join(v3, "plugins.yml"),
    "- id: timer\n  disabled: true\n  config:\n    sound: false\n",
    "utf8",
  );
  writeFileSync(
    path.join(v3, "v2-plugins-migration.json"),
    JSON.stringify({
      format: 1,
      configChecked: ["dev.focusd.weather"],
      configWritten: ["dev.focusd.weather"],
      ymlGuided: [],
      islandDismissed: [],
      settingsDismissed: [],
    }),
    "utf8",
  );
  writeFileSync(
    path.join(weatherDir, "config.json"),
    JSON.stringify({ city: "Shanghai", units: "celsius", showOnBar: true }),
    "utf8",
  );
}

test("seedLegacyV2Home writes legacy v2 plugins.json and third-party manifest, and verify fails before migration", () => {
  const dir = mkdtempSync(path.join(os.tmpdir(), "fuyu-v2-smoke-"));
  try {
    seedLegacyV2Home(dir);
    assert.ok(existsSync(path.join(dir, "plugins.json")));
    const parsed = JSON.parse(readFileSync(path.join(dir, "plugins.json"), "utf8"));
    assert.equal(parsed.plugins["focusd.timer"].enabled, false);
    assert.equal(parsed.plugins["dev.focusd.weather"].settings.city, "Shanghai");
    assert.ok(existsSync(path.join(dir, "plugins", "legacy-demo", "focusd-plugin.json")));

    const before = verifyLegacyV2Upgrade(dir);
    assert.ok(before.length >= 4, `expected failure before migration, got: ${before.join("; ")}`);

    makeMigratedV3(dir);
    assert.deepEqual(verifyLegacyV2Upgrade(dir), []);

    rmSync(path.join(dir, "plugins", "legacy-demo", "focusd-plugin.json"));
    const afterDelete = verifyLegacyV2Upgrade(dir);
    assert.equal(afterDelete.length, 1);
    assert.match(afterDelete[0], /unexpectedly deleted/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("v2-upgrade-smoke.mjs CLI exits non-zero before migration and zero after migration", () => {
  const dir = mkdtempSync(path.join(os.tmpdir(), "fuyu-v2-smoke-cli-"));
  try {
    const seeded = spawnSync(process.execPath, [SCRIPT, "--seed", dir], { cwd: ROOT, encoding: "utf8" });
    assert.equal(seeded.status, 0, seeded.stderr);

    const before = spawnSync(process.execPath, [SCRIPT, "--verify", dir], { cwd: ROOT, encoding: "utf8" });
    assert.notEqual(before.status, 0);
    assert.match(before.stderr, /v2 upgrade smoke/);

    makeMigratedV3(dir);
    const after = spawnSync(process.execPath, [SCRIPT, "--verify", dir], { cwd: ROOT, encoding: "utf8" });
    assert.equal(after.status, 0, after.stderr);
    assert.match(after.stdout, /Legacy v2 plugin upgrade verified/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
