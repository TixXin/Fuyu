import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, linkSync, mkdirSync, mkdtempSync, readdirSync, rmSync, statSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { RUST_WORKSPACES } from "../../../scripts/check/rust-roots.mjs";
import { groupUnits, mainTargets, parseArgs, plan, prune, pruneMainTarget, readFingerprint, scannedLately, staleUnits, summary, USAGE } from "../../../scripts/build/prune-build-cache.mjs";

const DAY = 24 * 60 * 60 * 1000;
const NOW = Date.UTC(2026, 10, 12);

test("per crate the newest few stay, and of the rest only the unused ones go", () => {
  const units = [
    { unit: "fuyu_lib-a", crate: "fuyu_lib", mtimeMs: NOW - 10 * DAY },
    { unit: "fuyu_lib-b", crate: "fuyu_lib", mtimeMs: NOW - 9 * DAY },
    { unit: "fuyu_lib-c", crate: "fuyu_lib", mtimeMs: NOW - 1 * DAY },
    { unit: "fuyu_lib-d", crate: "fuyu_lib", mtimeMs: NOW - 2 * DAY },
    { unit: "fuyu-e", crate: "fuyu", mtimeMs: NOW - 30 * DAY },
  ];
  const cutoff = NOW - 3 * DAY;
  assert.deepEqual(staleUnits(units, cutoff, 2), ["fuyu_lib-a", "fuyu_lib-b"]);
  assert.deepEqual(staleUnits(units, cutoff, 3), ["fuyu_lib-a"]);
  assert.deepEqual(staleUnits(units, NOW - 1.5 * DAY, 1), ["fuyu_lib-a", "fuyu_lib-b", "fuyu_lib-d"], "a recent one stays even past keep");
});

test("an artifact's files count as one unit, as recent as its newest file", () => {
  const times = { "fuyu_lib-0a1b.rlib": 1, "fuyu_lib-0a1b.rmeta": 5, "fuyu_lib-0a1b.d": 2, "serde-99.rlib": 9 };
  const { units, entriesOf } = groupUnits(Object.keys(times), /^(fuyu|fuyu_lib)-([0-9a-z]+)(?:\.|$)/, (name) => times[name]);
  assert.deepEqual(units, [{ unit: "fuyu_lib-0a1b", crate: "fuyu_lib", mtimeMs: 5 }]);
  assert.deepEqual(entriesOf.get("fuyu_lib-0a1b").sort(), ["fuyu_lib-0a1b.d", "fuyu_lib-0a1b.rlib", "fuyu_lib-0a1b.rmeta"]);
});

function touch(file, daysAgo, content = "x") {
  mkdirSync(path.dirname(file), { recursive: true });
  writeFileSync(file, content);
  const time = new Date(NOW - daysAgo * DAY);
  utimesSync(file, time, time);
}

function age(dir, daysAgo) {
  const time = new Date(NOW - daysAgo * DAY);
  utimesSync(dir, time, time);
}

test("a target folder loses old caches, old builds of the app and leftover lane previews, and keeps the rest", () => {
  const target = mkdtempSync(path.join(tmpdir(), "prune-target-"));
  const at = (...parts) => path.join(target, ...parts);
  try {
    for (const [hash, days] of [["aaa", 20], ["bbb", 10], ["ccc", 2], ["ddd", 1], ["eee", 0]]) {
      touch(at("debug", "incremental", `fuyu_lib-${hash}`, "s-1", "dep-graph.bin"), days);
      age(at("debug", "incremental", `fuyu_lib-${hash}`), days);
    }
    for (const [hash, days] of [["0001", 30], ["0002", 2], ["0003", 1], ["0004", 0]]) {
      touch(at("debug", "deps", `fuyu_lib-${hash}.rlib`), days);
      touch(at("debug", "deps", `fuyu_lib-${hash}.d`), days);
      touch(at("debug", "deps", `libfuyu_lib-${hash}.rlib`), days);
    }
    for (const [hash, days] of [["0101", 30], ["0102", 20], ["0103", 10], ["0104", 5]]) {
      touch(at("agents", "x86_64-pc-windows-gnu", "debug", "deps", `libfuyu_lib-${hash}.rmeta`), days);
      touch(at("agents", "x86_64-pc-windows-gnu", "debug", "deps", `fuyu_cli-${hash}`), days);
    }
    touch(at("debug", "deps", "fuyu-0009.d"), 40);
    touch(at("debug", "deps", "serde-0010.rlib"), 90, "a dependency");
    touch(at("debug", "deps", ".tmpAbC.temp-archive"), 5);
    touch(at("agents", "debug", "deps", "fuyu_lib-0005.rlib"), 1);
    touch(at("lane-7", "debug", "fuyu.exe"), 8);
    touch(at("lane-build", "debug", "fuyu.exe"), 8);
    touch(at("agents-d16", "debug", "deps", "x.rlib"), 6);
    age(at("agents-d16"), 6);

    const options = { now: NOW, pressure: false };
    const planned = plan(target, options).items.map((item) => path.relative(target, item.path)).sort();
    assert.deepEqual(planned, [
      path.join("agents", "x86_64-pc-windows-gnu", "debug", "deps", "fuyu_cli-0101"),
      path.join("agents", "x86_64-pc-windows-gnu", "debug", "deps", "libfuyu_lib-0101.rmeta"),
      path.join("debug", "deps", ".tmpAbC.temp-archive"),
      path.join("debug", "deps", "fuyu_lib-0001.d"),
      path.join("debug", "deps", "fuyu_lib-0001.rlib"),
      path.join("debug", "deps", "libfuyu_lib-0001.rlib"),
      path.join("debug", "incremental", "fuyu_lib-aaa"),
      path.join("debug", "incremental", "fuyu_lib-bbb"),
      "lane-7",
      "lane-build",
    ]);
    assert.ok(planned.every((item) => !item.includes("fuyu-0009")), "a crate's only build is its newest, so it stays");

    const dry = prune(target, { ...options, dryRun: true });
    assert.equal(dry.bytes, 10, "one byte in each of the ten planned files");
    assert.ok(existsSync(at("lane-7")), "a dry run deletes nothing");

    const result = prune(target, options);
    assert.deepEqual(result.counts, { incremental: 2, own: 5, temp: 1, lane: 2 });
    assert.equal(existsSync(at("lane-7")), false);
    assert.equal(existsSync(at("lane-build")), false);
    assert.equal(existsSync(at("debug", "incremental", "fuyu_lib-aaa")), false);
    for (const kept of [
      at("debug", "incremental", "fuyu_lib-ccc"), at("debug", "deps", "serde-0010.rlib"),
      at("agents", "debug", "deps", "fuyu_lib-0005.rlib"), at("agents-d16"),
      at("debug", "deps", "libfuyu_lib-0002.rlib"), at("agents", "x86_64-pc-windows-gnu", "debug", "deps", "libfuyu_lib-0102.rmeta"),
    ]) assert.ok(existsSync(kept), kept);
    assert.deepEqual(result.unknown, [{ name: "agents-d16", days: 6 }]);
    assert.match(summary(result), /^freed 0\.0 GB: .*not managed here: agents-d16 \(unused 6 d\)$/);
    assert.equal(summary(prune(target, options)).startsWith("nothing to delete"), true);
  } finally {
    rmSync(target, { recursive: true, force: true });
  }
});

function buildUnit(target, crate, hash, kind, daysAgo) {
  const dir = path.join(target, "debug", "build", crate, hash);
  touch(path.join(dir, "fingerprint", kind), daysAgo);
  touch(path.join(dir, "fingerprint", "invoked.timestamp"), daysAgo);
  touch(path.join(dir, "out", "obj.o"), daysAgo);
  for (const sub of ["fingerprint", "out", "", ".."]) age(path.join(dir, sub), daysAgo);
  return path.join("debug", "build", crate, hash);
}

test("in the per-crate build folders old builds of each workspace unit go, and whole crate folders and libraries without a readable record stay", () => {
  const target = mkdtempSync(path.join(tmpdir(), "prune-build-"));
  try {
    touch(path.join(target, "debug", "deps", "serde-0010.rlib"), 1);
    const libs = [30, 20, 10, 5, 2].map((days, index) => buildUnit(target, "fuyu", `00${index}a`, "lib-fuyu_lib", days));
    buildUnit(target, "fuyu", "0b01", "run-build-script-build-script-build", 30);
    buildUnit(target, "fuyu", "0b02", "bin-fuyu", 30);
    buildUnit(target, "fuyu-kernel", "0c01", "lib-fuyu_kernel", 40);
    buildUnit(target, "fuyu-kernel", "0c02", "lib-fuyu_kernel", 1);
    for (const crate of ["fuyu-base", "fuyu-cli", "fuyu-platform", "plugin-base"]) buildUnit(target, crate, "0d01", `lib-${crate}`, 30);
    for (const days of [30, 20, 10, 5]) buildUnit(target, "serde", `0e${days}`, "lib-serde", days);

    for (const pressure of [false, true]) {
      const planned = plan(target, { now: NOW, pressure }).items.map((item) => path.relative(target, item.path)).sort();
      assert.deepEqual(planned, [libs[0], libs[1]], `pressure ${pressure}`);
    }
  } finally {
    rmSync(target, { recursive: true, force: true });
  }
});

const hexOf = (number) => {
  const bytes = Buffer.alloc(8);
  bytes.writeBigUInt64LE(number);
  return bytes.toString("hex");
};

function libraryWorld(target) {
  let last = 9_007_199_254_740_993n;
  return (crate, daysAgo, { kind = `lib-${crate}`, features = "[]", profile = 1, source = 1, uses = [] } = {}) => {
    last += 1n;
    const id = last;
    const hash = hexOf(id);
    const dir = path.join(target, "agents", "debug", "build", crate, hash);
    const deps = uses.map((used) => `[1,"dep",false,${used.id}]`).join();
    touch(path.join(dir, "fingerprint", kind), daysAgo, hash);
    touch(path.join(dir, "fingerprint", `${kind}.json`), daysAgo, `{"features":${JSON.stringify(features)},"profile":${profile},"path":${source},"deps":[${deps}]}`);
    touch(path.join(dir, "out", "library.rlib"), daysAgo);
    for (const sub of ["fingerprint", "out", ""]) age(path.join(dir, sub), daysAgo);
    return { id, hash, dir };
  };
}

test("a library loses the builds nothing uses beyond the newest two of the same kind, version, features and profile", () => {
  const target = mkdtempSync(path.join(tmpdir(), "prune-libraries-"));
  const planned = (options) => plan(target, { now: NOW, pressure: false, crates: ["fuyu"], ...options }).items.map((item) => item.path).sort();
  try {
    const library = libraryWorld(target);
    const deep = library("deep", 2.9);
    const inUse = library("serde", 2.8, { uses: [deep] });
    library("fuyu", 1, { uses: [inUse] });
    for (const days of [2.7, 2.6]) library("deep", days);
    const surplus = library("serde", 2.5);
    for (const days of [2, 1]) library("serde", days);
    library("serde", 2.5, { features: '["std"]' });
    library("serde", 2.5, { profile: 2 });
    library("serde", 2.5, { source: 2 });
    library("serde", 2.5, { kind: "build-script-build-script-build" });
    assert.deepEqual(planned(), [surplus.dir], "what a kept build uses stays, directly or through another library, and so does every other variant");

    const later = NOW + 1.5 * DAY;
    const left = planned({ now: later });
    assert.ok(left.length > 1 && !left.includes(inUse.dir) && !left.includes(deep.dir), "after three days whatever nothing uses goes, even the newest of its variant");
    assert.equal(prune(target, { now: NOW, pressure: false, crates: ["fuyu"] }).counts.library, 1);
    assert.deepEqual([existsSync(surplus.dir), existsSync(inUse.dir)], [false, true]);
  } finally {
    rmSync(target, { recursive: true, force: true });
  }
});

test("a library built within the hour stays, and so does each result of a different build script", () => {
  const target = mkdtempSync(path.join(tmpdir(), "prune-libraries-recent-"));
  const planned = (options) => plan(target, { now: NOW, pressure: true, crates: ["fuyu"], ...options }).items.map((item) => item.path);
  try {
    const library = libraryWorld(target);
    library("fuyu", 1, { uses: [library("serde", 1)] });
    for (const minutes of [50, 40, 30, 20]) library("libc", minutes / 60 / 24);
    for (const days of [2, 1.5, 1]) {
      const script = library("ring", days, { kind: "build-script-build-script-build", features: `["${days}"]` });
      library("ring", days, { kind: "run-build-script-build-script-build", features: "", profile: 0, source: 0, uses: [script] });
    }
    assert.deepEqual(planned(), []);
    assert.ok(!planned({ maxAgeDays: 0 }).some((dir) => dir.includes("libc")), "not even when every age is allowed to go");
  } finally {
    rmSync(target, { recursive: true, force: true });
  }
});

test("when cargo's records can't be read or lead nowhere, no library is deleted", () => {
  const target = mkdtempSync(path.join(tmpdir(), "prune-libraries-unknown-"));
  const planned = () => plan(target, { now: NOW, pressure: true, crates: ["fuyu"] }).items;
  try {
    const library = libraryWorld(target);
    const builds = [40, 30, 20, 10].map((days) => library("serde", days));
    library("fuyu", 1, { uses: [{ id: 5n }] });
    assert.deepEqual(planned(), [], "none of the kept builds' references resolve, so the format may have changed");
    const [first] = builds;
    assert.deepEqual(readFingerprint(first.dir, "lib-serde"), { hash: first.hash, uses: [], variant: "[]|1|1" });
    writeFileSync(path.join(first.dir, "fingerprint", "lib-serde.json"), "not json");
    assert.equal(readFingerprint(first.dir, "lib-serde"), null);
  } finally {
    rmSync(target, { recursive: true, force: true });
  }
});

const HOUR = 60 * 60 * 1000;
const pause = () => new Promise((resolve) => setTimeout(resolve, 50));

test("object files an earlier build left in a kept unit go, and the last build's own ones stay", async () => {
  const target = mkdtempSync(path.join(tmpdir(), "prune-objects-"));
  const unit = (crate) => path.join(target, "publish", "build", crate, "0a01");
  const object = (crate, name) => path.join(unit(crate), "out", `${crate}-0a01.${name}.rcgu.o`);
  const write = (file) => {
    mkdirSync(path.dirname(file), { recursive: true });
    writeFileSync(file, "x");
  };
  try {
    for (const crate of ["fuyu", "serde"]) {
      write(object(crate, "cgu1.first"));
      write(object(crate, "cgu2.first"));
      write(path.join(unit(crate), "out", "libfuyu.rlib"));
    }
    write(object("fuyu-base", "cgu1.only"));
    await pause();
    for (const crate of ["fuyu", "serde"]) {
      write(path.join(unit(crate), "fingerprint", "invoked.timestamp"));
      write(path.join(unit(crate), "fingerprint", `lib-${crate}`));
    }
    await pause();
    write(object("fuyu", "cgu1.second"));
    linkSync(object("fuyu", "cgu2.first"), object("fuyu", "cgu2.second"));

    const planned = (now) => plan(target, { now, pressure: false }).items.map((item) => path.basename(item.path)).sort();
    assert.deepEqual(planned(Date.now()), [], "a unit built within the hour may still be building");
    const later = { now: Date.now() + 2 * HOUR, pressure: false };
    assert.deepEqual(planned(later.now), ["fuyu-0a01.cgu1.first.rcgu.o"], "an unchanged object the last build linked again keeps its old date and stays");
    const result = prune(target, later);
    assert.deepEqual(result.counts, { object: 1 });
    assert.match(summary(result), /1 object files left by earlier builds/);
    assert.deepEqual(readdirSync(path.join(unit("fuyu"), "out")).sort(), ["fuyu-0a01.cgu1.second.rcgu.o", "fuyu-0a01.cgu2.first.rcgu.o", "fuyu-0a01.cgu2.second.rcgu.o", "libfuyu.rlib"]);
    assert.ok(existsSync(object("serde", "cgu1.first")), "a library's own object files are left alone");
    assert.ok(existsSync(object("fuyu-base", "cgu1.only")), "without a record of the last build nothing is judged");
  } finally {
    rmSync(target, { recursive: true, force: true });
  }
});

test("a job in a linked worktree also cleans the new app's build folders of that worktree, and the main checkout is listed once", () => {
  const root = mkdtempSync(path.join(tmpdir(), "prune-checkouts-"));
  const main = path.join(root, "repo");
  const linked = path.join(root, "wt", "1");
  try {
    for (const dir of [main, linked]) mkdirSync(dir, { recursive: true });
    const inside = (dir, targets) => targets.map(({ target }) => target).filter((target) => target.startsWith(dir + path.sep)).map((target) => path.relative(dir, target).replaceAll("\\", "/"));
    const next = ["src/fuyu/target", "src/fuyu/app/target"];
    const targets = mainTargets(main, linked);
    for (const dir of [main, linked]) assert.deepEqual(inside(dir, targets).filter((name) => name.startsWith("src/fuyu/")), next);
    assert.deepEqual(inside(main, mainTargets(main, main)).filter((name) => name.startsWith("src/fuyu/")), next);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("after a queued job a folder is scanned once an hour, and every time when the disk is low", () => {
  const target = mkdtempSync(path.join(tmpdir(), "prune-due-"));
  const mark = path.join(target, ".fuyu-pruned");
  const lane = path.join(target, "lane-7");
  const plenty = 100 * 1024 ** 3;
  const clean = (options) => {
    mkdirSync(lane, { recursive: true });
    pruneMainTarget({ quiet: true, targets: () => [{ workspace: RUST_WORKSPACES[2], name: "app", target }], ...options });
    return !existsSync(lane);
  };
  try {
    assert.equal(scannedLately(target, { free: plenty }), false, "never scanned");
    assert.equal(clean({ dryRun: true }), false);
    assert.equal(existsSync(mark), false, "looking doesn't count as cleaning");
    assert.equal(clean({ onlyWhenDue: true }), true);
    const scanned = statSync(mark).mtimeMs;
    const lately = (minutes, free = plenty) => scannedLately(target, { now: scanned + minutes * 60_000, free });
    assert.deepEqual([lately(1), lately(59), lately(61)], [true, true, false]);
    assert.equal(lately(1, 39 * 1024 ** 3), false, "low disk");
    assert.equal(clean({}), true, "asked for by hand it always scans");
  } finally {
    rmSync(target, { recursive: true, force: true });
  }
});

test("asking for help only prints the usage, and an unknown option prunes nothing", () => {
  const script = fileURLToPath(new URL("../../../scripts/build/prune-build-cache.mjs", import.meta.url));
  const help = spawnSync(process.execPath, [script, "--dry-run", "--help"], { encoding: "utf8" });
  assert.deepEqual([help.status, help.stdout.trim(), help.stderr], [0, USAGE, ""]);
  const typo = spawnSync(process.execPath, [script, "--dry-run", "--dryrun"], { encoding: "utf8" });
  assert.deepEqual([typo.status, typo.stdout, typo.stderr.trim()], [1, "", USAGE]);

  assert.deepEqual(parseArgs(["-h"]), { help: true });
  assert.deepEqual(parseArgs([]), { dryRun: false, maxAgeDays: 3 });
  assert.deepEqual(parseArgs(["--", "--days", "0", "--dry-run"]), { dryRun: true, maxAgeDays: 0 });
  assert.deepEqual(parseArgs(["--days"]), { unknown: "--days" });
  assert.deepEqual(parseArgs(["--days", "-1"]), { unknown: "--days" });
});

function busyTarget() {
  const target = mkdtempSync(path.join(tmpdir(), "prune-busy-"));
  const deps = path.join(target, "agents", "debug", "deps");
  const hoursAgo = [0.2, 0.5, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
  hoursAgo.forEach((hours, index) => {
    const file = path.join(deps, `fuyu_lib-${String(index).padStart(4, "0")}.rlib`);
    mkdirSync(deps, { recursive: true });
    writeFileSync(file, "x");
    const time = new Date(NOW - hours * HOUR);
    utimesSync(file, time, time);
  });
  for (const [name, days] of [["plugin_base-00aa.rlib", 0], ["plugin_base-00bb.rlib", 10], ["plugin_base-00bc.rlib", 11], ["plugin_base-00bd.rlib", 12], ["plugin_base-00be.rlib", 13], ["serde-00cc.rlib", 10], ["serde-00dd.rlib", 20], ["serde-00de.rlib", 21], ["serde-00df.rlib", 22]]) {
    const time = new Date(NOW - days * DAY);
    writeFileSync(path.join(deps, name), "x");
    utimesSync(path.join(deps, name), time, time);
  }
  const planned = (pressure) => plan(target, { now: NOW, pressure }).items.map((item) => path.basename(item.path)).sort();
  return { target, planned };
}

test("builds that pile up within a day are cut to the newest eight, and to three when the disk is low", () => {
  const { target, planned } = busyTarget();
  try {
    assert.deepEqual(planned(false), ["fuyu_lib-0008.rlib", "fuyu_lib-0009.rlib", "fuyu_lib-0010.rlib", "fuyu_lib-0011.rlib", "plugin_base-00bd.rlib", "plugin_base-00be.rlib"]);
    const low = planned(true);
    assert.deepEqual(low.filter((name) => name.startsWith("fuyu_lib")), ["fuyu_lib-0003", "fuyu_lib-0004", "fuyu_lib-0005", "fuyu_lib-0006", "fuyu_lib-0007", "fuyu_lib-0008", "fuyu_lib-0009", "fuyu_lib-0010", "fuyu_lib-0011"].map((name) => `${name}.rlib`));
    assert.ok(!low.some((name) => name.startsWith("serde")), "libraries in the old flat layout are never touched");
  } finally {
    rmSync(target, { recursive: true, force: true });
  }
});

test("anything built in the last hour stays, however many newer builds there are", () => {
  const { target } = busyTarget();
  const deps = path.join(target, "agents", "debug", "deps");
  try {
    for (let index = 20; index < 30; index += 1) {
      const file = path.join(deps, `fuyu_lib-${String(index).padStart(4, "0")}.rlib`);
      writeFileSync(file, "x");
      const time = new Date(NOW - 0.1 * HOUR);
      utimesSync(file, time, time);
    }
    const planned = plan(target, { now: NOW, pressure: true }).items.map((item) => path.basename(item.path));
    assert.ok(!planned.includes("fuyu_lib-0000.rlib") && !planned.includes("fuyu_lib-0001.rlib"), "12 and 30 minutes old stay");
    assert.ok(planned.includes("fuyu_lib-0002.rlib"), "two hours old goes once newer builds outnumber it");
  } finally {
    rmSync(target, { recursive: true, force: true });
  }
});
