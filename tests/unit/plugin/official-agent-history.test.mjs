import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { check } from "../../../packages/plugin-cli/src/index.mjs";
import { apply } from "../../../plugins/v3/official/agent-history/src/host.ts";
import {
  DEFAULT_SETTINGS,
  METHODS,
  cutoffDay,
  dayKey,
  groupByDay,
  matchesQuery,
  normalizeSettings,
} from "../../../plugins/v3/official/agent-history/src/model.ts";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/agent-history", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "fuyu-agent-history-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

let counter = 0;
const NOON = new Date(2026, 11, 17, 12, 0, 0).getTime();

function setup({ sessions, settings, now = NOON } = {}) {
  const dataDir = join(scratch, `case-${counter++}`);
  mkdirSync(dataDir, { recursive: true });
  if (settings) writeFileSync(join(dataDir, "config.json"), JSON.stringify(settings), "utf8");
  let clock = now;
  const handlers = new Map();
  const timers = [];
  const listeners = [];
  const state = { sessions: sessions ?? [], hidden: null, focused: [], subscribed: 0, unsubscribed: 0 };
  const agents = {
    on: (event, fn) => {
      assert.equal(event, "changed");
      listeners.push(fn);
      state.subscribed += 1;
      return () => {
        state.unsubscribed += 1;
        listeners.splice(listeners.indexOf(fn), 1);
      };
    },
    sessions: async () => ({ sessions: state.sessions, others: [], ...(state.hidden ? { hiddenProviders: state.hidden } : {}) }),
    focus: async (params) => {
      state.focused.push(params);
      return { found: true };
    },
  };
  const ctx = {
    dataDir,
    clients: { handle: (method, fn) => handlers.set(method, fn), publish: () => {} },
    services: { get: () => agents },
    setTimeout: (fn) => {
      timers.push(fn);
      return () => {};
    },
    setInterval: () => async () => {},
  };
  apply(ctx, { now: () => clock });
  const runTimers = async () => {
    while (timers.length) {
      timers.shift()();
      await new Promise((resolve) => setImmediate(resolve));
    }
  };
  return {
    dataDir,
    state,
    listeners,
    timers,
    runTimers,
    now: () => clock,
    setNow: (ms) => {
      clock = ms;
    },
    call: (method, params) => handlers.get(method)(params),
  };
}

const entry = (id, extra = {}) => ({
  key: `claudeCode:${id}`,
  provider: "claudeCode",
  sessionId: id,
  title: `Title ${id}`,
  cwd: "work/app",
  phase: "done",
  light: "green",
  updatedAt: NOON - 60_000,
  remoteHost: null,
  listed: true,
  unseen: false,
  ...extra,
});

const files = (dataDir) => (existsSync(join(dataDir, "history")) ? readdirSync(join(dataDir, "history")).sort() : []);
const readAllLines = (dataDir) =>
  files(dataDir).flatMap((file) =>
    readFileSync(join(dataDir, "history", file), "utf8")
      .trim()
      .split("\n")
      .filter(Boolean)
      .map((line) => ({ file, ...JSON.parse(line) })),
  );

test("settings normalize: retention must be one of the options, extra keys dropped", () => {
  assert.equal(DEFAULT_SETTINGS.retentionDays, 7);
  assert.equal(normalizeSettings({ retentionDays: 30 }).retentionDays, 30);
  assert.equal(normalizeSettings({ retentionDays: 5 }).retentionDays, 7);
  assert.equal(normalizeSettings({ retentionDays: 0 }).retentionDays, 0);
  assert.deepEqual(normalizeSettings({ excludedProviders: ["codex", "codex", 3] }).excludedProviders, ["codex"]);
  assert.equal(normalizeSettings({ recordTitle: "no" }).recordTitle, true);
});

test("day helpers group newest day first and search title, folder and host", () => {
  const now = Date.parse("2026-12-17T10:00:00");
  assert.equal(dayKey(now), "2026-12-17");
  assert.equal(cutoffDay(now, 3), "2026-12-15");
  const rec = (day, updatedAt, title) => ({ day, key: title, provider: "codex", sessionId: title, title, cwd: "work/Alpha", phase: "", remoteHost: "box", firstSeen: 0, updatedAt });
  const groups = groupByDay([rec("2026-12-15", 1, "a"), rec("2026-12-17", 2, "b"), rec("2026-12-17", 3, "c")]);
  assert.deepEqual(groups.map((g) => g.day), ["2026-12-17", "2026-12-15"]);
  assert.deepEqual(groups[0].records.map((r) => r.title), ["c", "b"]);
  assert.equal(matchesQuery(rec("d", 1, "Fix"), "alpha"), true);
  assert.equal(matchesQuery(rec("d", 1, "Fix"), "box"), true);
  assert.equal(matchesQuery(rec("d", 1, "Fix"), "zzz"), false);
});

test("host: change push is coalesced, records are written once per day and deduplicated", async () => {
  const h = setup({ sessions: [entry("a"), entry("b")] });
  await h.runTimers();
  assert.equal(h.state.subscribed, 1);
  h.listeners[0]();
  h.listeners[0]();
  assert.equal(h.timers.length, 1);
  await h.runTimers();
  const [file] = files(h.dataDir);
  assert.equal(files(h.dataDir).length, 1);
  assert.match(file, /^\d{4}-\d{2}-\d{2}\.jsonl$/);
  const lines = readFileSync(join(h.dataDir, "history", file), "utf8").trim().split("\n");
  assert.equal(lines.length, 2);
  h.state.sessions = [entry("a", { phase: "running", updatedAt: h.now() }), entry("b")];
  h.listeners[0]();
  await h.runTimers();
  const after = readFileSync(join(h.dataDir, "history", file), "utf8").trim().split("\n").map((line) => JSON.parse(line));
  assert.equal(after.length, 2);
  assert.equal(after.find((r) => r.sessionId === "a").phase, "running");
  const state = await h.call(METHODS.getState);
  assert.equal(state.records.length, 2);
});

test("host: records around 23:59:30 and 00:00:30 land in separate day files without failing across midnight", async () => {
  const beforeMidnight = new Date(2026, 11, 17, 23, 59, 30).getTime();
  const afterMidnight = beforeMidnight + 60_000;
  const h = setup({
    now: beforeMidnight,
    sessions: [entry("a", { updatedAt: beforeMidnight })],
  });
  await h.runTimers();
  assert.deepEqual(files(h.dataDir), ["2026-12-17.jsonl"]);
  h.setNow(afterMidnight);
  h.state.sessions = [
    entry("a", { phase: "running", updatedAt: afterMidnight }),
    entry("b", { updatedAt: afterMidnight }),
  ];
  h.listeners[0]();
  await h.runTimers();
  assert.deepEqual(files(h.dataDir), ["2026-12-17.jsonl", "2026-12-18.jsonl"]);
  const stored = readAllLines(h.dataDir);
  assert.equal(stored.length, 3);
  assert.equal(stored.find((r) => r.file === "2026-12-17.jsonl" && r.sessionId === "a").phase, "done");
  assert.equal(stored.find((r) => r.file === "2026-12-18.jsonl" && r.sessionId === "a").phase, "running");
  assert.equal(stored.find((r) => r.file === "2026-12-18.jsonl" && r.sessionId === "b").phase, "done");
  const state = await h.call(METHODS.getState);
  assert.equal(state.records.length, 3);
  assert.deepEqual(groupByDay(state.records).map((g) => g.day), ["2026-12-18", "2026-12-17"]);

  const sameBatch = setup({
    now: afterMidnight,
    sessions: [entry("prev", { updatedAt: afterMidnight - 60_000 }), entry("curr", { updatedAt: afterMidnight })],
  });
  await sameBatch.runTimers();
  assert.deepEqual(files(sameBatch.dataDir), ["2026-12-17.jsonl", "2026-12-18.jsonl"]);
  const batchState = await sameBatch.call(METHODS.getState);
  assert.deepEqual(
    batchState.records.map((r) => `${r.day}:${r.sessionId}`),
    ["2026-12-18:curr", "2026-12-17:prev"],
  );
});

test("host: scope settings skip excluded agents and remote sessions", async () => {
  const h = setup({
    sessions: [entry("a"), entry("b", { provider: "codex", key: "codex:b" }), entry("c", { remoteHost: "box" })],
    settings: { excludedProviders: ["codex"], includeRemote: false },
  });
  await h.runTimers();
  const state = await h.call(METHODS.getState);
  assert.deepEqual(state.records.map((r) => r.sessionId), ["a"]);
});

test("host: with recording title off no title is written, and turning it off scrubs old titles", async () => {
  const h = setup({ sessions: [entry("a")] });
  await h.runTimers();
  const [file] = files(h.dataDir);
  assert.match(readFileSync(join(h.dataDir, "history", file), "utf8"), /Title a/);
  await h.call(METHODS.setSettings, { recordTitle: false });
  assert.doesNotMatch(readFileSync(join(h.dataDir, "history", file), "utf8"), /Title a/);
  h.state.sessions = [entry("z", { title: "Secret z" })];
  h.listeners[0]();
  await h.runTimers();
  assert.doesNotMatch(readFileSync(join(h.dataDir, "history", file), "utf8"), /Secret z/);
});

test("host: expired day files are removed, retention off clears everything and unsubscribes", async () => {
  const h = setup({ sessions: [entry("a")] });
  mkdirSync(join(h.dataDir, "history"), { recursive: true });
  writeFileSync(join(h.dataDir, "history", "2020-01-01.jsonl"), "", "utf8");
  await h.runTimers();
  await h.call(METHODS.setSettings, { retentionDays: 3 });
  assert.equal(files(h.dataDir).includes("2020-01-01.jsonl"), false);
  assert.equal(files(h.dataDir).length, 1);
  await h.call(METHODS.setSettings, { retentionDays: 0 });
  assert.equal(files(h.dataDir).length, 0);
  assert.equal(h.state.unsubscribed, 1);
  assert.equal(h.listeners.length, 0);
  await h.call(METHODS.setSettings, { retentionDays: 7 });
  assert.equal(h.state.subscribed, 2);
});

test("host: focus forwards the session to agents.focus", async () => {
  const h = setup();
  const answer = await h.call(METHODS.focus, { provider: "codex", sessionId: "s1", cwd: "work/app", title: "T" });
  assert.deepEqual(answer, { found: true });
  assert.deepEqual(h.state.focused[0], { provider: "codex", sessionId: "s1", cwd: "work/app", title: "T" });
  assert.deepEqual(await h.call(METHODS.focus, {}), { found: false });
});

test("package passes the official check", async () => {
  const result = await check(PLUGIN_DIR, { official: true, allowExperimental: false });
  assert.equal(result.ok, true, JSON.stringify(result.errors));
});

test("host: the model is recorded, kept when a later push has none, and old files without it still load", async () => {
  const h = setup({ sessions: [entry("a", { model: "Opus 5" }), entry("b")] });
  const day = dayKey(NOON);
  mkdirSync(join(h.dataDir, "history"), { recursive: true });
  writeFileSync(
    join(h.dataDir, "history", `${day}.jsonl`),
    `${JSON.stringify({ key: "codex:old", provider: "codex", sessionId: "old", title: "Old", cwd: null, phase: "done", remoteHost: null, firstSeen: 1, updatedAt: 2 })}\n`,
    "utf8",
  );
  await h.runTimers();
  let state = await h.call(METHODS.getState);
  const byId = (id) => state.records.find((record) => record.sessionId === id);
  assert.equal(byId("a").model, "Opus 5");
  assert.equal(byId("b").model, null);
  assert.equal(byId("old").model, null);
  h.state.sessions = [entry("a", { updatedAt: h.now() }), entry("b", { model: "GPT-6" })];
  h.listeners[0]();
  await h.runTimers();
  state = await h.call(METHODS.getState);
  assert.equal(byId("a").model, "Opus 5");
  assert.equal(byId("b").model, "GPT-6");
  const lines = readFileSync(join(h.dataDir, "history", `${day}.jsonl`), "utf8").trim().split("\n").map((line) => JSON.parse(line));
  assert.equal(lines.find((line) => line.sessionId === "a").model, "Opus 5");
  assert.equal(matchesQuery(byId("b"), "gpt-6"), true);
});

test("host: hidden agents are neither recorded nor shown by default, and follow-hidden off records everything", async () => {
  const h = setup({ sessions: [entry("a"), entry("b", { provider: "codex", key: "codex:b" })] });
  h.state.hidden = ["codex"];
  await h.runTimers();
  let state = await h.call(METHODS.getState);
  assert.equal(state.settings.followHidden, true);
  assert.deepEqual(state.records.map((record) => record.provider), ["claudeCode"]);
  const [file] = files(h.dataDir);
  const stored = readFileSync(join(h.dataDir, "history", file), "utf8").trim().split("\n").map((line) => JSON.parse(line));
  assert.deepEqual(stored.map((record) => record.provider), ["claudeCode"]);
  state = await h.call(METHODS.setSettings, { followHidden: false });
  await h.runTimers();
  state = await h.call(METHODS.getState);
  assert.deepEqual(state.records.map((record) => record.provider).sort(), ["claudeCode", "codex"]);
  state = await h.call(METHODS.setSettings, { followHidden: true });
  assert.deepEqual(state.records.map((record) => record.provider), ["claudeCode"]);
  h.state.hidden = [];
  h.listeners[0]();
  await h.runTimers();
  state = await h.call(METHODS.getState);
  assert.deepEqual(state.records.map((record) => record.provider).sort(), ["claudeCode", "codex"]);
});

test("host: an island that does not report hidden agents keeps everything visible", async () => {
  const h = setup({ sessions: [entry("a"), entry("b", { provider: "codex", key: "codex:b" })] });
  await h.runTimers();
  const state = await h.call(METHODS.getState);
  assert.equal(state.records.length, 2);
});

test("host: titles and folders already recorded survive a list that no longer carries them", async () => {
  const h = setup({ sessions: [entry("a")] });
  await h.runTimers();
  h.state.sessions = [entry("a", { title: null, cwd: null, updatedAt: NOON - 1_000 })];
  h.listeners[0]();
  await h.runTimers();
  const [record] = readAllLines(h.dataDir);
  assert.deepEqual([record.title, record.cwd, record.updatedAt], ["Title a", "work/app", NOON - 1_000]);
});

test("the plugin asks for the conversation permission that session titles and folders need", () => {
  const manifest = JSON.parse(readFileSync(join(PLUGIN_DIR, "package.json"), "utf8"));
  assert.deepEqual(manifest.fuyu.permissions, ["agents:transcript"]);
});
