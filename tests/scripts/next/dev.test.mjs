import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { buildEnvironment, cargoArgs, environment, publish, route, stampOf, staleOnes } from "../../../scripts/next/dev.mjs";
import { classify, combine } from "../../../scripts/next/watch.mjs";

test("a stamp follows what a plugin is built from, not its tests or build output", (t) => {
  const base = mkdtempSync(join(tmpdir(), "dev-next-"));
  t.after(() => rmSync(base, { recursive: true, force: true }));
  for (const folder of ["src", "tests", "target"]) mkdirSync(join(base, folder));
  writeFileSync(join(base, "src", "lib.rs"), "one");
  const first = stampOf([base], base);
  writeFileSync(join(base, "tests", "a.rs"), "a test");
  writeFileSync(join(base, "target", "out"), "built");
  assert.equal(stampOf([base], base), first);
  writeFileSync(join(base, "src", "lib.rs"), "two");
  assert.notEqual(stampOf([base], base), first);
  assert.equal(stampOf([join(base, "missing")], base), stampOf([], base));
});

test("only the named libraries are optimized and nothing else about the build changes", () => {
  const plain = cargoArgs("Cargo.toml", "app", "out");
  assert.deepEqual(plain, ["build", "--manifest-path", "Cargo.toml", "-p", "app", "--target-dir", "out"]);
  const faster = cargoArgs("Cargo.toml", "app", "out", ["gpui", "taffy"]);
  assert.deepEqual(faster.slice(1, 5), ["--config", "profile.dev.package.gpui.opt-level=3", "--config", "profile.dev.package.taffy.opt-level=3"]);
  assert.deepEqual([faster[0], ...faster.slice(5)], plain);
});

test("the dev build leaves the debug settings to Cargo.toml, so it shares its libraries with a plain cargo build", () => {
  const env = buildEnvironment({ PATH: "/bin" });
  assert.deepEqual(env, { PATH: "/bin", CARGO_INCREMENTAL: "0" });
  assert.deepEqual(buildEnvironment({ PATH: "/bin" }, true), { PATH: "/bin", CARGO_INCREMENTAL: "1" });
});

test("only the plugins whose stamp changed are built again", () => {
  const built = { same: "1", changed: "1" };
  const stale = staleOnes(["same", "changed", "new"], {
    stampFor: (name) => (name === "same" ? "1" : "2"),
    builtStamp: (name) => built[name] ?? null,
  });
  assert.deepEqual(stale, ["changed", "new"]);
});

test("only a person at the keyboard gets a build that may change their own files", () => {
  const own = "C:\\Users\\someone";
  assert.equal(environment({ A: "1" }, own).FUYU_USER_HOME, own);
  assert.equal(environment({ CLAUDECODE: "1" }, own).FUYU_USER_HOME, undefined);
  assert.equal(environment({ FUYU_NEXT_HOME: "D:\\test" }, own).FUYU_USER_HOME, undefined);
  assert.equal(environment({ FUYU_USER_HOME: "D:\\test" }, own).FUYU_USER_HOME, "D:\\test");
  assert.equal(environment({}, undefined).FUYU_USER_HOME, undefined);
  assert.equal(environment({}, own).FUYU_NEXT_PAGE, undefined);
  assert.equal(environment({ CLAUDECODE: "1" }, own, "D:\\page.exe").FUYU_NEXT_PAGE, "D:\\page.exe");
});

test("a Mac builds what it is about to open, and only --win hands the build to Windows", () => {
  const mac = { env: {}, platform: "darwin" };
  assert.deepEqual(route({ ...mac }), { env: { FUYU_HEAVY_REMOTE: "off" }, launch: true });
  assert.deepEqual(route({ ...mac, buildOnly: true }), { env: { FUYU_HEAVY_REMOTE: "off" }, launch: false });
  assert.deepEqual(route({ ...mac, win: true, env: { FUYU_HEAVY_REMOTE: "off" } }), { env: {}, launch: false });
  assert.deepEqual(route({ win: true, env: {}, platform: "win32" }), { env: {}, launch: true });
});

test("saving the settings layout or a selected plugin does not restart the host", () => {
  const route = (path) => classify(path, new Set(["clock"]));
  assert.equal(route("src/fuyu/app/shell/settings/live.json"), "layout");
  assert.equal(route("src\\fuyu\\plugins\\clock\\text\\zh.toml"), "plugins");
  assert.equal(route("src/fuyu/plugins/other/src/lib.rs"), null);
  assert.equal(route("src/fuyu/app/target/dev/watch-123/result"), null);
  assert.equal(route("src/fuyu/app/shell/settings/src/fresh/pages.rs"), "host");
  assert.equal(route("src/fuyu/sdk/view/src/lib.rs"), "all");
  assert.equal(combine("plugins", "plugins"), "plugins");
  assert.equal(combine("plugins", "host"), "all");
  assert.equal(combine("all", "plugins"), "all");
});

test("a failed switch restores the previous executable and plugins together", (t) => {
  const dev = mkdtempSync(join(tmpdir(), "dev-next-"));
  t.after(() => rmSync(dev, { recursive: true, force: true }));
  const stage = join(dev, "stage");
  const name = process.platform === "win32" ? "fuyu-next.exe" : process.platform === "darwin" ? "Fuyu" : "fuyu-next";
  for (const [dir, version] of [[dev, "old"], [stage, "new"]]) {
    mkdirSync(join(dir, "develop", "clock"), { recursive: true });
    writeFileSync(join(dir, "develop", "clock", "plugin.wasm"), version);
    writeFileSync(join(dir, name), version);
  }
  const plan = { names: [], develop: ["clock"], stamps: [["develop", "clock", "1"]] };
  writeFileSync(join(stage, "packages.json"), JSON.stringify(plan));
  writeFileSync(join(dev, "stamps"), "blocked");
  assert.throws(() => publish(stage, false, dev));
  assert.equal(readFileSync(join(dev, "develop", "clock", "plugin.wasm"), "utf8"), "old");
  assert.equal(readFileSync(join(dev, name), "utf8"), "old");
  rmSync(join(dev, "stamps"));
  assert.deepEqual(publish(stage, false, dev), { bundled: [], develop: ["clock"] });
  assert.equal(readFileSync(join(dev, name), "utf8"), "new");
});
