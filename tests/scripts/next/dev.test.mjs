import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { environment, route, stampOf, staleOnes } from "../../../scripts/next/dev.mjs";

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
});

test("a Mac builds what it is about to open, and only --win hands the build to Windows", () => {
  const mac = { env: {}, platform: "darwin" };
  assert.deepEqual(route({ ...mac }), { env: { FUYU_HEAVY_REMOTE: "off" }, launch: true });
  assert.deepEqual(route({ ...mac, buildOnly: true }), { env: { FUYU_HEAVY_REMOTE: "off" }, launch: false });
  assert.deepEqual(route({ ...mac, win: true, env: { FUYU_HEAVY_REMOTE: "off" } }), { env: {}, launch: false });
  assert.deepEqual(route({ win: true, env: {}, platform: "win32" }), { env: {}, launch: true });
});
