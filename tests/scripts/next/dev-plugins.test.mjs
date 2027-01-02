import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { publish } from "../../../scripts/next/dev.mjs";
import { handOver, takeOver } from "../../../scripts/next/keep.mjs";
import { dataFolder, followInstalled } from "../../../scripts/next/installed.mjs";
import { BUILD_LOG, PLUGIN_LOG, writeBuildLog } from "../../../scripts/next/build-log.mjs";
import { brokenIn, classify, realChanges } from "../../../scripts/next/watch.mjs";

function folder(t) {
  const made = mkdtempSync(join(tmpdir(), "dev-plugins-"));
  t.after(() => rmSync(made, { recursive: true, force: true }));
  return made;
}

test("the plugins that are on in the development build are followed, the ones turned off are left alone", (t) => {
  const base = folder(t);
  const [data, sources] = [join(base, "data"), join(base, "plugins")];
  for (const name of ["agents", "notes", "todos"]) {
    mkdirSync(join(sources, name), { recursive: true });
    writeFileSync(join(sources, name, "Cargo.toml"), "");
  }
  const follow = followInstalled(data, sources);
  assert.deepEqual([...follow()], []);
  mkdirSync(join(data, "engine"), { recursive: true });
  const roster = join(data, "engine", "roster.json");
  writeFileSync(roster, JSON.stringify({ plugins: {
    "@fuyu/agents": { developer: "/dev/agents" }, "@fuyu/todos": { market: true },
    "@fuyu/notes": { off: "user" }, "@fuyu/gone": {}, "@someone/agents": {}, "@fuyu/../agents": {},
  } }));
  assert.deepEqual([...follow()], [["agents", "/dev/agents"], ["todos", null]]);
  const say = console.error;
  console.error = () => {};
  t.after(() => { console.error = say; });
  writeFileSync(roster, "{ half");
  assert.deepEqual([...follow().keys()], ["agents", "todos"]);
});

test("the development data is found where the program keeps it", () => {
  assert.equal(dataFolder({ HOME: "/Users/me" }, "darwin"), join("/Users/me", "Library", "Application Support", "com.tixxin.fuyu-next.dev"));
  assert.equal(dataFolder({ APPDATA: "/roaming", HOME: "/me" }, "win32"), join("/roaming", "com.tixxin.fuyu-next.dev"));
  assert.equal(dataFolder({ HOME: "/me", FUYU_NEXT_HOME: "/apart" }, "darwin"), "/apart");
  assert.equal(dataFolder({}, "darwin"), null);
});

test("only the plugins that failed to load are built again", () => {
  assert.deepEqual([...brokenIn("", ["a", "b"])], []);
  assert.deepEqual([...brokenIn("a: no such service\nmore", ["a", "b"])], ["a"]);
  assert.deepEqual([...brokenIn("Runtime has stopped", ["a", "b"])], ["a", "b"]);
});

test("a plugin pass loads what is new and passes over what failed or is already there", (t) => {
  const dev = folder(t);
  const stage = join(dev, "stage");
  for (const [dir, name] of [[dev, "same"], [dev, "lost"], [stage, "fresh"]]) mkdirSync(join(dir, "develop", name), { recursive: true });
  writeFileSync(join(stage, "packages.json"), JSON.stringify({ names: [], develop: ["same", "lost", "fresh", "failed"], stamps: [["develop", "fresh", "1"]] }));
  assert.deepEqual(publish(stage, false, dev, (name) => name === "same"), { bundled: [], develop: ["lost", "fresh"] });
  assert.equal(readFileSync(join(dev, "stamps", "develop", "fresh"), "utf8"), "1");
  assert.ok(!existsSync(stage));
});

test("a plugin build keeps the log of the program", (t) => {
  const dev = folder(t);
  writeBuildLog(dev, { status: "failed", part: "host", startedAt: "1" });
  writeBuildLog(dev, { status: "ok", part: "plugins", startedAt: "2" });
  assert.match(readFileSync(join(dev, BUILD_LOG), "utf8"), /status: failed/);
  assert.match(readFileSync(join(dev, PLUGIN_LOG), "utf8"), /status: ok/);
});

test("a file that was only read or copied is not taken for a change", (t) => {
  const file = join(folder(t), "icon.png");
  writeFileSync(file, "one");
  const isChanged = realChanges(statSync(file).ctimeMs);
  assert.equal(isChanged(file), false);
  const before = statSync(file).ctimeMs;
  while (statSync(file).ctimeMs === before) writeFileSync(file, "two");
  assert.deepEqual([isChanged(file), isChanged(file)], [true, false]);
  rmSync(file);
  assert.deepEqual([isChanged(file), isChanged(file)], [true, false]);
  writeFileSync(file, "three");
  assert.equal(isChanged(file), true);
});

test("a new watcher takes over the island that is open, and only one that is there", async (t) => {
  const dev = folder(t);
  const dir = join(dev, "watch-1");
  mkdirSync(dir);
  assert.equal(takeOver(dev), null);
  const island = spawn(process.execPath, ["-e", "setInterval(() => {}, 1000)"], { stdio: "ignore" });
  t.after(() => island.kill());
  handOver(dev, island.pid, dir);
  assert.equal(takeOver(dev), null);
  writeFileSync(join(dir, "ready"), "");
  handOver(dev, island.pid, dir);
  const taken = takeOver(dev);
  assert.equal(taken.dir, dir);
  assert.equal(takeOver(dev), null);
  taken.app.child.kill();
  assert.equal(await taken.app.done, 0);
  handOver(dev, island.pid, dir);
  assert.equal(takeOver(dev), null);
});

test("only the scripts of the watcher itself make it start over", () => {
  assert.equal(classify("scripts/next/watch.mjs", new Set()), "scripts");
  assert.equal(classify("scripts/next/market.mjs", new Set()), null);
});
