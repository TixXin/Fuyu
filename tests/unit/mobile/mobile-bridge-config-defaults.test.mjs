import assert from "node:assert/strict";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { DEFAULT_CONFIG } from "../../../plugins/v3/official/mobile-bridge/src/model.ts";
import { CONFIG_FILE, readConfig, writeConfig } from "../../../plugins/v3/official/mobile-bridge/src/store.ts";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-bridge-config-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function dirWith(content) {
  const dir = mkdtempSync(join(scratch, "d-"));
  if (content !== undefined) writeFileSync(join(dir, CONFIG_FILE), typeof content === "string" ? content : JSON.stringify(content));
  return dir;
}
const onDisk = (dir) => JSON.parse(readFileSync(join(dir, CONFIG_FILE), "utf8"));

const OLD_ALL_OFF = { enabled: false, port: 47821, lan: true, discoverable: true, relayMode: "off", relayUrl: "", allowDesktopControl: false, keepAwake: false, desktopName: "", pushGatewayUrl: "", pushMode: "custom" };

test("a fresh install defaults enabled, allowDesktopControl and keepAwake to on and writes nothing yet", () => {
  const dir = dirWith();
  const config = readConfig(dir);
  assert.deepEqual([config.enabled, config.allowDesktopControl, config.keepAwake], [true, true, true]);
  assert.deepEqual([DEFAULT_CONFIG.enabled, DEFAULT_CONFIG.allowDesktopControl, DEFAULT_CONFIG.keepAwake], [true, true, true]);
  assert.equal(existsSync(join(dir, CONFIG_FILE)), false);
});

test("hosted relay and push stay exactly as before", () => {
  const config = readConfig(dirWith());
  assert.equal(config.relayMode, DEFAULT_CONFIG.relayMode);
  assert.equal(config.pushMode, DEFAULT_CONFIG.pushMode);
  assert.equal(config.pushGatewayUrl, "");
});

test("an old file without a version keeps every stored value, including the old defaults it wrote itself, and gains the version once", () => {
  const dir = dirWith(OLD_ALL_OFF);
  const config = readConfig(dir);
  assert.deepEqual([config.enabled, config.allowDesktopControl, config.keepAwake], [false, false, false]);
  assert.equal(onDisk(dir).configVersion, 1);
  assert.equal(onDisk(dir).enabled, false);
  const again = readConfig(dir);
  assert.deepEqual(again, config);
  assert.equal(onDisk(dir).configVersion, 1);
});

test("an old file that chose some of the three keeps those choices", () => {
  const dir = dirWith({ ...OLD_ALL_OFF, enabled: true, keepAwake: true });
  const config = readConfig(dir);
  assert.deepEqual([config.enabled, config.allowDesktopControl, config.keepAwake], [true, false, true]);
});

test("an old file missing one of the three fields treats it as the old default (off), never as a new surprise", () => {
  const { allowDesktopControl: _a, keepAwake: _k, ...partial } = { ...OLD_ALL_OFF, enabled: true };
  const config = readConfig(dirWith(partial));
  assert.deepEqual([config.enabled, config.allowDesktopControl, config.keepAwake], [true, false, false]);
});

test("a file with a version is read as stored, and a missing field then takes the new default", () => {
  const dir = dirWith({ configVersion: 1, enabled: false, allowDesktopControl: false });
  const config = readConfig(dir);
  assert.deepEqual([config.enabled, config.allowDesktopControl, config.keepAwake], [false, false, true]);
});

test("writeConfig stamps the version and an explicit off survives a round trip", () => {
  const dir = dirWith();
  writeConfig(dir, { ...DEFAULT_CONFIG, enabled: false, allowDesktopControl: false, keepAwake: false });
  assert.equal(onDisk(dir).configVersion, 1);
  const config = readConfig(dir);
  assert.deepEqual([config.enabled, config.allowDesktopControl, config.keepAwake], [false, false, false]);
});

test("an unreadable config file falls back to the new defaults without throwing", () => {
  const config = readConfig(dirWith("{not json"));
  assert.equal(config.enabled, true);
});
