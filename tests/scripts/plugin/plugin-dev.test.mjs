import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { after, test } from "node:test";
import { defaultOutDir, detectDevPluginsDir, resolvePluginDir, restoreMarketEntry } from "../../../scripts/plugins-v3/dev-official.mjs";
import { snapshotPluginSources } from "../../../packages/plugin-cli/src/dev.mjs";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-plugin-dev-test-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

test("resolvePluginDir resolves official slugs, @fuyu ids, and explicit plugin paths", () => {
  const bySlug = resolvePluginDir("weather");
  assert.equal(bySlug.official, true);
  assert.equal(bySlug.slug, "weather");
  assert.ok(bySlug.dir.endsWith(join("plugins", "v3", "official", "weather")));

  const byId = resolvePluginDir("@fuyu/weather");
  assert.equal(byId.dir, bySlug.dir);
  assert.equal(byId.official, true);

  const byPath = resolvePluginDir(bySlug.dir);
  assert.equal(byPath.dir, bySlug.dir);
  assert.equal(byPath.official, true);

  assert.throws(() => resolvePluginDir("definitely-not-a-plugin"), /plugin not found/);
});

test("detectDevPluginsDir picks the most recently updated lane and honors explicit overrides", () => {
  const home = join(scratch, "home");
  const lane1 = join(home, "Library", "Application Support", "com.tixxin.fuyu.lane-1", "plugins-v3");
  const lane2 = join(home, "Library", "Application Support", "com.tixxin.fuyu.lane-2", "plugins-v3");
  mkdirSync(lane1, { recursive: true });
  mkdirSync(lane2, { recursive: true });
  const yml1 = join(lane1, "plugins.yml");
  const yml2 = join(lane2, "plugins.yml");
  writeFileSync(yml1, "[]\n");
  writeFileSync(yml2, "[]\n");
  utimesSync(yml1, new Date(1000), new Date(1000));
  utimesSync(yml2, new Date(2000), new Date(2000));

  assert.equal(detectDevPluginsDir({ platform: "darwin", env: {}, home }), lane2);
  assert.equal(detectDevPluginsDir({ platform: "darwin", env: { FUYU_DEV_LANE: "1" }, home }), lane1);
  assert.equal(detectDevPluginsDir({ platform: "darwin", env: { FUYU_PLUGINS_V3_DIR: "/tmp/custom" }, home }), resolve("/tmp/custom"));
  assert.equal(detectDevPluginsDir({ platform: "darwin", env: {}, home, lane: "3" }), join(home, "Library", "Application Support", "com.tixxin.fuyu.lane-3", "plugins-v3"));
});

test("restoreMarketEntry switches a dev entry back to source: market with official: true only for @fuyu plugins", () => {
  const yml = join(scratch, "plugins.yml");
  writeFileSync(
    yml,
    [
      "- id: messages",
      "  disabled: false",
      '- id: "@fuyu/weather"',
      "  source: dev",
      '  path: "/tmp/fuyu-plugin-dev/weather"',
      '- id: "@someone/clock"',
      "  source: dev",
      '  path: "/tmp/fuyu-plugin-dev/clock"',
      '- id: "@fuyu/world-clock"',
      "  source: market",
      "  official: true",
      "",
    ].join("\n"),
  );
  restoreMarketEntry(yml, "@fuyu/weather");
  restoreMarketEntry(yml, "@someone/clock");
  const next = readFileSync(yml, "utf8");
  assert.match(next, /- id: "@fuyu\/weather"\n  source: market\n  official: true\n/);
  assert.match(next, /- id: "@someone\/clock"\n  source: market\n/);
  assert.doesNotMatch(next, /- id: "@someone\/clock"\n  source: market\n  official: true/);
  assert.doesNotMatch(next, /source: dev/);
  assert.match(next, /- id: "@fuyu\/world-clock"\n  source: market\n  official: true/);
  assert.match(next, /- id: messages/);
});

test("the default dev build folder stays out of the system temp folder", () => {
  const out = resolve(defaultOutDir("alarm"));
  const temp = realpathSync(tmpdir());
  assert.ok(!out.startsWith(tmpdir()) && !out.startsWith(temp), `${out} is under ${temp}, which macOS empties of files untouched for three days`);
  assert.ok(out.endsWith(join("fuyu-plugin-dev", "alarm")));
});

test("snapshotPluginSources ignores touch-only mtime noise and detects content or asset edits", () => {
  const dir = join(scratch, "fp-plugin");
  mkdirSync(join(dir, "src"), { recursive: true });
  mkdirSync(join(dir, "assets"), { recursive: true });
  const pkg = join(dir, "package.json");
  const entry = join(dir, "src", "settings.tsx");
  const icon = join(dir, "assets", "icon.svg");
  writeFileSync(pkg, '{"name":"@test/fp","version":"0.1.0"}\n');
  writeFileSync(entry, "export default function apply() {}\n");
  writeFileSync(icon, "<svg/>\n");

  const initial = snapshotPluginSources(dir);
  utimesSync(pkg, new Date(10_000), new Date(10_000));
  utimesSync(entry, new Date(10_000), new Date(10_000));
  assert.equal(snapshotPluginSources(dir), initial);

  writeFileSync(entry, "export default function apply() { return 1; }\n");
  const afterSrc = snapshotPluginSources(dir);
  assert.notEqual(afterSrc, initial);

  writeFileSync(icon, "<svg viewBox=\"0 0 24 24\"/>\n");
  const afterAsset = snapshotPluginSources(dir);
  assert.notEqual(afterAsset, afterSrc);
});
