import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { DEFAULT_CONFIG } from "../../../plugins/v3/official/mobile-bridge/src/model.ts";
import { CONFIG_FILE, CONFIG_VERSION, readConfig, writeConfig } from "../../../plugins/v3/official/mobile-bridge/src/store.ts";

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
  assert.equal(onDisk(dir).configVersion, CONFIG_VERSION);
  assert.equal(onDisk(dir).enabled, false);
  const again = readConfig(dir);
  assert.deepEqual(again, config);
  assert.equal(onDisk(dir).configVersion, CONFIG_VERSION);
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
  assert.equal(onDisk(dir).configVersion, CONFIG_VERSION);
  const config = readConfig(dir);
  assert.deepEqual([config.enabled, config.allowDesktopControl, config.keepAwake], [false, false, false]);
});

test("a config file that exists but cannot be used reads as the old defaults (all off) and is left untouched", () => {
  for (const content of ["{not json", "[1,2]", "null", "42"]) {
    const dir = dirWith(content);
    const config = readConfig(dir);
    assert.deepEqual([config.enabled, config.allowDesktopControl, config.keepAwake], [false, false, false], content);
    assert.equal(readFileSync(join(dir, CONFIG_FILE), "utf8"), content, content);
  }
});

test("a config path that exists but cannot be read as a file reads as the old defaults and is left alone", () => {
  const dir = mkdtempSync(join(scratch, "d-"));
  mkdirSync(join(dir, CONFIG_FILE));
  const config = readConfig(dir);
  assert.deepEqual([config.enabled, config.allowDesktopControl, config.keepAwake], [false, false, false]);
  assert.equal(statSync(join(dir, CONFIG_FILE)).isDirectory(), true);
});

test("LAN discovery is off for a fresh install and is switched off once for every file written before version 2", () => {
  assert.equal(DEFAULT_CONFIG.discoverable, false);
  assert.equal(readConfig(dirWith()).discoverable, false);
  for (const stored of [OLD_ALL_OFF, { ...OLD_ALL_OFF, configVersion: 1, discoverable: true }]) {
    const dir = dirWith(stored);
    assert.equal(readConfig(dir).discoverable, false);
    assert.equal(onDisk(dir).discoverable, false);
    assert.equal(onDisk(dir).configVersion, CONFIG_VERSION);
  }
});

test("turning LAN discovery back on after the switch sticks", () => {
  const dir = dirWith({ ...OLD_ALL_OFF, configVersion: 1, discoverable: true });
  writeConfig(dir, { ...readConfig(dir), discoverable: true });
  assert.equal(readConfig(dir).discoverable, true);
  assert.equal(readConfig(dir).discoverable, true);
});

test("only a missing file counts as a fresh install", () => {
  const config = readConfig(dirWith());
  assert.deepEqual([config.enabled, config.allowDesktopControl, config.keepAwake], [true, true, true]);
});

test("the default relay and push mode never switch to hosted on their own", () => {
  assert.equal(DEFAULT_CONFIG.relayMode, "off");
  assert.equal(DEFAULT_CONFIG.pushMode, "custom");
  const model = readFileSync(new URL("../../../plugins/v3/official/mobile-bridge/src/model.ts", import.meta.url), "utf8");
  const block = model.slice(model.indexOf("export const DEFAULT_CONFIG"), model.indexOf("export const LEGACY_DEFAULT_FLAGS"));
  assert.doesNotMatch(block, /hostedAvailable|"hosted"/);
});
