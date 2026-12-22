import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { createErrorReports } from "../../../src/desktop/ui/features/updater/host/errorReports.mjs";
import { readSources, writeSources } from "../../../src/desktop/ui/features/updater/host/marketSourceConfig.mjs";
import { readState, writeState } from "../../../src/desktop/ui/features/updater/host/marketState.mjs";
import { createHostFocusTracker } from "../../../src/desktop/ui/features/todos/host/focusTimer.mjs";
import { makeKey } from "./market-v3-fixtures.mjs";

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
