import assert from "node:assert/strict";
import fs, { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { syncBuiltinESMExports } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { apply } from "../../../plugins/v3/official/agent-history/src/host.ts";
import { METHODS } from "../../../plugins/v3/official/agent-history/src/model.ts";
import { runOfficialHost } from "./officialHostHarness.mjs";

const NOON = new Date(2026, 11, 17, 12, 0, 0).getTime();
const TODAY = "2026-12-17";
const scratch = mkdtempSync(join(tmpdir(), "fuyu-history-files-"));
const warn = console.warn;
before(() => {
  console.warn = () => {};
});
after(() => {
  console.warn = warn;
  rmSync(scratch, { recursive: true, force: true });
});

const line = (id, title = `Title ${id}`) => JSON.stringify({ key: `codex:${id}`, provider: "codex", sessionId: id, title, cwd: "work/app", phase: "done", model: null, remoteHost: null, firstSeen: 1, updatedAt: NOON - 3_600_000 });
const entry = (id) => ({ key: `codex:${id}`, provider: "codex", sessionId: id, title: `Title ${id}`, cwd: "work/app", phase: "done", updatedAt: NOON - 60_000, remoteHost: null });

function place(config, days) {
  const dataDir = mkdtempSync(join(scratch, "case-"));
  mkdirSync(join(dataDir, "history"));
  if (config !== null) writeFileSync(join(dataDir, "config.json"), config);
  for (const [day, content] of Object.entries(days)) writeFileSync(join(dataDir, "history", `${day}.jsonl`), `${content}\n`);
  return dataDir;
}

function start(t, dataDir, sessions = []) {
  const host = runOfficialHost(t, apply, { now: NOON, dataDir, services: { "agents/v1": { sessions: async () => ({ sessions, others: [] }) } } });
  const has = (day) => existsSync(join(dataDir, "history", `${day}.jsonl`));
  const ids = (day) => readFileSync(join(dataDir, "history", `${day}.jsonl`), "utf8").trim().split("\n").map((row) => JSON.parse(row).sessionId).sort();
  return { ...host, has, ids };
}

function holdFile(t, name) {
  const real = fs.readFileSync;
  const release = () => {
    fs.readFileSync = real;
    syncBuiltinESMExports();
  };
  fs.readFileSync = (path, ...rest) => {
    if (String(path).endsWith(name)) throw Object.assign(new Error("held"), { code: "EBUSY" });
    return real(path, ...rest);
  };
  syncBuiltinESMExports();
  t.after(release);
  return release;
}

test("damaged settings without a backup clean nothing up and pause until the retention is chosen again", async (t) => {
  const dataDir = place('{ "retentionDays": 30', { "2026-11-27": line("old"), "2026-10-01": line("older") });
  const host = start(t, dataDir, [entry("new")]);
  await host.advance(60_000);
  const lost = await host.call(METHODS.getState);
  assert.equal(lost.settingsLost, true);
  assert.deepEqual([host.has("2026-11-27"), host.has("2026-10-01"), host.has(TODAY)], [true, true, false]);
  for (const other of [{ includeRemote: false }, { recordTitle: false }, { excludedProviders: ["codex"] }, { retentionDays: 365 }]) {
    await assert.rejects(host.call(METHODS.setSettings, other), /how long to keep/);
  }
  await host.advance(60_000);
  assert.equal((await host.call(METHODS.getState)).settingsLost, true);
  assert.deepEqual([host.has("2026-11-27"), host.has(TODAY)], [true, false]);
  const chosen = await host.call(METHODS.setSettings, { retentionDays: 30 });
  assert.deepEqual([chosen.settingsLost, chosen.settings.retentionDays], [false, 30]);
  await host.advance(60_000);
  assert.deepEqual([host.has("2026-11-27"), host.has("2026-10-01"), host.has(TODAY)], [true, false, true]);
});

test("an unknown retention counts as damaged, not as seven days", async (t) => {
  const host = start(t, place('{ "retentionDays": 365 }', { "2026-11-27": line("old") }));
  assert.equal((await host.call(METHODS.getState)).settingsLost, true);
  assert.equal(host.has("2026-11-27"), true);
});

test("damaged settings come back from the backup with the old retention", async (t) => {
  const dataDir = place('{ "retentionDays": 90, "recordTitle": false }', { "2026-11-27": line("old") });
  await start(t, dataDir).call(METHODS.getState);
  writeFileSync(join(dataDir, "config.json"), "");
  const state = await start(t, dataDir).call(METHODS.getState);
  assert.deepEqual([state.settingsLost, state.settings.retentionDays, state.settings.recordTitle], [false, 90, false]);
  assert.equal(state.records.length, 1);
});

test("settings that can't be read for a moment are read again and never written over", async (t) => {
  const config = '{ "retentionDays": 30 }';
  const dataDir = place(config, { "2026-11-27": line("old") });
  const release = holdFile(t, "config.json");
  const host = start(t, dataDir, [entry("new")]);
  assert.equal((await host.call(METHODS.getState)).settingsLost, true);
  await assert.rejects(host.call(METHODS.setSettings, { includeRemote: false }), { code: "file-unreadable" });
  release();
  assert.equal(readFileSync(join(dataDir, "config.json"), "utf8"), config);
  await host.advance(20_000);
  const state = await host.call(METHODS.getState);
  assert.deepEqual([state.settingsLost, state.settings.retentionDays], [false, 30]);
  assert.deepEqual([host.has("2026-11-27"), host.has(TODAY)], [true, true]);
});

test("a day that can't be read for a moment keeps its sessions and gets the new ones later", async (t) => {
  const host = start(t, place('{ "retentionDays": 7 }', { [TODAY]: `${line("a")}\n${line("b")}` }), [entry("c")]);
  const release = holdFile(t, `${TODAY}.jsonl`);
  await host.advance(4_000);
  release();
  assert.deepEqual(host.ids(TODAY), ["a", "b"]);
  await host.advance(20_000);
  assert.deepEqual(host.ids(TODAY), ["a", "b", "c"]);
});

test("a day that can't be written keeps its new sessions for later, and a settings change still goes through", async (t) => {
  const dataDir = place('{ "retentionDays": 90 }', { "2026-10-20": line("old"), [TODAY]: line("a", "Secret plan") });
  const host = start(t, dataDir, [entry("b")]);
  const real = fs.renameSync;
  const release = () => {
    fs.renameSync = real;
    syncBuiltinESMExports();
  };
  t.after(release);
  fs.renameSync = (from, to) => {
    if (String(to).endsWith(`${TODAY}.jsonl`)) throw Object.assign(new Error("full"), { code: "ENOSPC" });
    return real(from, to);
  };
  syncBuiltinESMExports();
  await host.advance(4_000);
  assert.deepEqual(host.ids(TODAY), ["a"]);
  const state = await host.call(METHODS.setSettings, { recordTitle: false, retentionDays: 30 });
  assert.equal(state.settings.retentionDays, 30);
  assert.equal(host.has("2026-10-20"), false);
  release();
  await host.advance(20_000);
  assert.deepEqual(host.ids(TODAY), ["a", "b"]);
  assert.doesNotMatch(readFileSync(join(dataDir, "history", `${TODAY}.jsonl`), "utf8"), /Secret plan/);
});

test("titles in a day that can't be read are removed once it can", async (t) => {
  const dataDir = place('{ "retentionDays": 7 }', { [TODAY]: line("a", "Secret plan") });
  const host = start(t, dataDir);
  const release = holdFile(t, `${TODAY}.jsonl`);
  await host.call(METHODS.setSettings, { recordTitle: false });
  release();
  await host.advance(20_000);
  assert.doesNotMatch(readFileSync(join(dataDir, "history", `${TODAY}.jsonl`), "utf8"), /Secret plan/);
});
