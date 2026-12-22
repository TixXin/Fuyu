import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { createErrorReports } from "../../../src/desktop/ui/features/updater/host/errorReports.mjs";
import { readSources, writeSources } from "../../../src/desktop/ui/features/updater/host/marketSourceConfig.mjs";
import { readState, writeState } from "../../../src/desktop/ui/features/updater/host/marketState.mjs";
import { createHostFocusTracker } from "../../../src/desktop/ui/features/todos/host/focusTimer.mjs";
import { DAY, createMarketWorld, makeKey } from "./market-v3-fixtures.mjs";
import { makeTeam } from "./market-v3-team-fixtures.mjs";

const cleanup = [];
after(() => cleanup.forEach((dir) => rmSync(dir, { recursive: true, force: true })));

function space() {
  const dir = mkdtempSync(join(tmpdir(), "host-damaged-"));
  cleanup.push(dir);
  return { dir, damage: (name) => writeFileSync(join(dir, name), "{ half"), kept: () => readdirSync(dir).filter((name) => name.includes(".bad-")).map((name) => readFileSync(join(dir, name), "utf8")) };
}

test("a damaged market state keeps the trusted authors and the choices of the last good copy", () => {
  const { dir, damage, kept } = space();
  writeState(dir, { ...readState(dir), manualAllowed: true, lastIndexSerial: 9, trustedAuthors: { "@a/b": { keyId: "k", repository: "a/b" } } });
  damage("market-state.json");
  writeState(dir, { ...readState(dir), updatedAt: 5 });
  const state = readState(dir);
  assert.deepEqual([state.manualAllowed, state.lastIndexSerial, state.updatedAt], [true, 9, 5]);
  assert.equal(state.trustedAuthors["@a/b"].repository, "a/b");
  assert.deepEqual(kept(), ["{ half"]);
});

test("damaged team sources come back when another one is added", () => {
  const { dir, damage, kept } = space();
  const file = join(dir, "market-sources.json");
  const key = makeKey("team").entry;
  const source = { id: `team-${key.keyId}`, name: "Acme", indexUrl: "https://acme.example/index.v3.json", revokedUrl: null, trust: { index: [key], revocation: [] }, addedAt: 1 };
  writeSources(file, [source]);
  damage("market-sources.json");
  assert.deepEqual(readSources(file).map((item) => item.name), ["Acme"]);
  writeSources(file, readSources(file));
  assert.equal(readSources(file).length, 1);
  assert.deepEqual(kept(), ["{ half"]);
});

test("damaged error report settings keep the user's choice", () => {
  const { dir, damage, kept } = space();
  const reports = createErrorReports({ dataDir: dir, hostVersion: "1.0.0", platform: "test" });
  reports.configure({ enabled: true, endpoint: "https://acme.example/errors" });
  damage("error-reports.json");
  assert.equal(reports.status().endpoint, "https://acme.example/errors");
  assert.deepEqual(kept(), ["{ half"]);
});

test("a running focus session survives a damaged file", async () => {
  const { dir, damage, kept } = space();
  const credited = [];
  const open = () =>
    createHostFocusTracker({
      dataDir: dir,
      timers: { on: () => () => {}, start: () => ({ timer: { id: "t1" } }), remove: () => {}, list: () => ({ at: 0, timers: [{ id: "t1", kind: "countdown", durationMs: 1_500_000, elapsedMs: 1_500_000, runningSince: null, alerted: true }] }) },
      creditFocus: (...args) => credited.push(args),
    });
  const tracker = open();
  await tracker.startFocus("todo-1", 25);
  tracker.dispose();
  damage("focus-sessions.json");
  const again = open();
  await again.reconcile();
  again.dispose();
  assert.deepEqual(credited, [["todo-1", 25, "due"]]);
  assert.deepEqual(kept(), ["{ half"]);
});

test("focus sessions that could not be read at the start are kept and join in later", async () => {
  const { dir, kept } = space();
  const file = join(dir, "focus-sessions.json");
  const old = JSON.stringify({ t0: { todoId: "todo-0", minutes: 10 } });
  mkdirSync(file);
  const credited = [];
  const listeners = [];
  const tracker = createHostFocusTracker({
    dataDir: dir,
    timers: { on: (_event, run) => (listeners.push(run), () => {}), start: () => ({ timer: { id: "t1" } }), remove: () => {}, list: () => ({ at: 0, timers: [] }) },
    creditFocus: (...args) => credited.push(args),
  });
  await tracker.startFocus("todo-1", 25);
  assert.deepEqual([readdirSync(dir), kept()], [["focus-sessions.json"], []]);
  renameSync(file, `${file}.elsewhere`);
  writeFileSync(file, old);
  listeners.forEach((run) => run({ timer: { id: "t0" } }));
  assert.deepEqual(credited, [["todo-0", 10, "due"]]);
  assert.deepEqual(JSON.parse(readFileSync(file, "utf8")), { t1: { todoId: "todo-1", minutes: 25 } });
});

test("a market state that cannot be read is not replaced, not even once it can be read again", () => {
  const { dir } = space();
  const file = join(dir, "market-state.json");
  mkdirSync(file);
  const read = readState(dir);
  assert.throws(() => writeState(dir, read), { code: "file-unreadable" });
  renameSync(file, `${file}.elsewhere`);
  writeFileSync(file, JSON.stringify({ manualAllowed: true }));
  assert.throws(() => writeState(dir, read), { code: "file-unreadable" });
  writeState(dir, { ...readState(dir), updatedAt: 5 });
  assert.deepEqual([readState(dir).manualAllowed, readState(dir).updatedAt], [true, 5]);
});

test("refresh, autoUpdate and team refresh do not overwrite a market state that became readable mid-flight", async () => {
  const world = createMarketWorld("fuyu-market-unread-race-");
  cleanup.push(world.root);
  const team = makeTeam(world);
  const clockName = "@someone/clock";
  const teamPlugin = "@acme/tool";
  world.putIndex(1, [{ name: clockName, versions: [world.version({ name: clockName, version: "1.0.0" })] }]);
  world.putRevoked(1, []);
  await world.market.refresh();
  await world.market.installMarket({ name: clockName });
  team.publish(1, [{ name: teamPlugin, versions: [world.version({ name: teamPlugin, version: "1.0.0", packageBase: "https://acme.example/" })] }]);
  team.revoke(1, []);
  await team.add();
  await world.market.installMarket({ name: teamPlugin, source: team.id });

  const stateFile = join(world.dataDir, "market-state.json");
  const bakFile = `${stateFile}.bak`;
  const staleBackup = readFileSync(stateFile, "utf8");
  writeState(world.dataDir, {
    ...readState(world.dataDir),
    manualAllowed: true,
    trustedAuthors: { ...readState(world.dataDir).trustedAuthors, "@other/keep": { keyId: "keep-key", repository: "https://github.com/other/keep" } },
    manualSignatures: { "@manual/pkg": { version: "1.0.0", status: "unverified", role: null, keyId: null, reason: "missing" } },
    beta: { "@beta/pkg": true },
    pluginSources: { ...readState(world.dataDir).pluginSources, "@other/pin": { id: team.id, name: team.name } },
  });
  const assertKept = () => {
    const current = readState(world.dataDir);
    assert.equal(current.manualAllowed, true);
    assert.equal(current.trustedAuthors["@other/keep"]?.repository, "https://github.com/other/keep");
    assert.equal(current.manualSignatures["@manual/pkg"]?.version, "1.0.0");
    assert.equal(current.beta["@beta/pkg"], true);
    assert.equal(current.pluginSources["@other/pin"]?.id, team.id);
  };
  let lockSeq = 0;
  const lockUntilFetch = (url, withStaleBak = false) => {
    const savedText = readFileSync(stateFile, "utf8");
    const heldDir = `${stateFile}.held-${++lockSeq}`;
    rmSync(stateFile, { force: true });
    if (withStaleBak) writeFileSync(bakFile, staleBackup);
    else rmSync(bakFile, { force: true });
    mkdirSync(stateFile);
    const prev = world.routes.get(url);
    let unlocked = false;
    world.routes.set(url, async () => {
      if (!unlocked) {
        unlocked = true;
        renameSync(stateFile, heldDir);
        writeFileSync(stateFile, savedText);
      }
      return prev();
    });
  };

  world.clock.now += DAY;
  const v11 = world.version({ name: clockName, version: "1.1.0" });
  world.putIndex(2, [{ name: clockName, versions: [world.version({ name: clockName, version: "1.0.0" }), v11] }]);
  lockUntilFetch(world.options.indexUrl, false);
  await assert.rejects(() => world.market.refresh(), { code: "file-unreadable" });
  assertKept();

  world.clock.now += DAY;
  const v12 = world.version({ name: clockName, version: "1.2.0" });
  world.putIndex(3, [{ name: clockName, versions: [world.version({ name: clockName, version: "1.0.0" }), v12] }]);
  await world.market.refresh({ autoUpdate: false });
  lockUntilFetch(v12.url, false);
  await assert.rejects(() => world.market.autoUpdate(), { code: "file-unreadable" });
  assertKept();

  world.clock.now += DAY;
  const teamV11 = world.version({ name: teamPlugin, version: "1.1.0", packageBase: "https://acme.example/" });
  team.publish(2, [{ name: teamPlugin, versions: [world.version({ name: teamPlugin, version: "1.0.0", packageBase: "https://acme.example/" }), teamV11] }]);
  lockUntilFetch(teamV11.url, true);
  await assert.rejects(() => world.market.refreshSource({ id: team.id }), { code: "file-unreadable" });
  assertKept();
});

test("stopping while focus time is being credited keeps the sessions that are still open and credits each one once", async () => {
  const { dir } = space();
  const file = join(dir, "focus-sessions.json");
  const onDisk = () => Object.keys(JSON.parse(readFileSync(file, "utf8")));
  writeFileSync(file, JSON.stringify({ t1: { todoId: "first", minutes: 10 }, t2: { todoId: "running", minutes: 20 }, t3: { todoId: "third", minutes: 30 } }));
  const listed = ["t1", "t2", "t3"].map((id) => ({ id, alerted: id !== "t2" }));
  const credited = [];
  const answers = [];
  const open = () =>
    createHostFocusTracker({
      dataDir: dir,
      timers: { on: () => () => {}, remove: () => {}, list: () => ({ at: 0, timers: listed }) },
      creditFocus: (todoId) => (credited.push(todoId), new Promise((resolve) => answers.push(resolve))),
    });
  const settle = () => new Promise((resolve) => setTimeout(resolve, 20));
  const first = open();
  const reconciling = first.reconcile();
  await settle();
  first.dispose();
  assert.deepEqual([credited, onDisk()], [["first"], ["t2", "t3"]]);
  answers.shift()();
  await reconciling;
  assert.deepEqual([credited, onDisk()], [["first"], ["t2", "t3"]]);

  const second = open();
  const again = second.reconcile();
  await settle();
  answers.shift()();
  await again;
  second.dispose();
  assert.deepEqual([credited, onDisk()], [["first", "third"], ["t2"]]);
});

test("a finished focus session that could not be taken off the file is taken off a minute later", async () => {
  const { dir } = space();
  const file = join(dir, "focus-sessions.json");
  writeFileSync(file, JSON.stringify({ t1: { todoId: "first", minutes: 25 }, t2: { todoId: "second", minutes: 25 } }));
  let due;
  const retries = [];
  const credited = [];
  const tracker = createHostFocusTracker({
    dataDir: dir,
    timers: { on: (_name, listener) => ((due = listener), () => {}), remove: () => {}, list: () => ({ at: 0, timers: [] }) },
    creditFocus: (todoId) => void credited.push(todoId),
    setTimer: (run) => (retries.push(run), run),
    clearTimer: () => {},
  });
  const inTheWay = Array.from({ length: 200 }, (_, at) => join(dir, `focus-sessions.json.${process.pid}.${at + 1}.tmp`));
  inTheWay.forEach((path) => mkdirSync(path));
  due({ timer: { id: "t1" } });
  assert.equal(retries.length, 1);
  retries.shift()();
  assert.equal(retries.length, 1);
  inTheWay.forEach((path) => rmSync(path, { recursive: true }));
  retries.shift()();
  assert.deepEqual([credited, Object.keys(JSON.parse(readFileSync(file, "utf8"))), retries.length], [["first"], ["t2"], 0]);
  tracker.dispose();
});
