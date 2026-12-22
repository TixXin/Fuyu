import assert from "node:assert/strict";
import { test } from "node:test";
import { checkView } from "../../../packages/plugin-base/src/host/command-view-check.mjs";
import { apply as applyHistory } from "../../../plugins/v3/official/agent-history/src/host.ts";
import { METHODS, cutoffDay } from "../../../plugins/v3/official/agent-history/src/model.ts";
import { listView, parseBookmarks } from "../../../plugins/v3/official/bookmarks/src/model.ts";
import { apply as applyImageHost } from "../../../plugins/v3/official/image-host/src/host.ts";
import { normalizeConfig } from "../../../plugins/v3/official/image-host/src/model.ts";
import { textFor, failureText } from "../../../plugins/v3/official/image-host/src/text.ts";
import { errorInfo, putObject } from "../../../plugins/v3/official/image-host/src/upload.ts";
import { runOfficialHost, settled } from "./officialHostHarness.mjs";

const bookmarkFile = (children) => JSON.stringify({ roots: { bookmark_bar: { type: "folder", name: "Bar", children } } });
const read = (children) => parseBookmarks(bookmarkFile(children), { browser: "edge", profile: "Default" });

test("bookmarks: a malformed address does not take the whole list down", () => {
  const bookmarks = read([
    { type: "url", guid: "a", name: "Good", url: "https://example.com/" },
    { type: "url", guid: "b", name: "Broken", url: "https://" },
    { type: "url", guid: "c", name: "Broken port", url: "http://example.com:99999/" },
  ]);
  const view = checkView(listView(bookmarks, "", "en", 1));
  assert.deepEqual(view.sections.flatMap((section) => section.items.map((item) => item.title)), ["Good"]);
});

test("bookmarks: extremely long addresses are left out and the rest still show", () => {
  const long = Array.from({ length: 4 }, (_, i) => ({ type: "url", guid: `l${i}`, name: `Long ${i}`, url: `https://example.com/?q=${"x".repeat(150_000)}` }));
  const bookmarks = read([...long, { type: "url", guid: "s", name: "Short", url: "https://example.com/" }]);
  const view = checkView(listView(bookmarks, "", "en", 1));
  assert.ok(view.sections[0].items.some((item) => item.title === "Short"));
});

const NOON = new Date(2026, 11, 17, 12).getTime();
const DAY = 86_400_000;
const session = (updatedAt) => ({ key: `claudeCode:${updatedAt}`, provider: "claudeCode", sessionId: String(updatedAt), title: "T", cwd: "app", phase: "done", light: "green", updatedAt, remoteHost: null });

test("agent history: expired records go away without any agent activity", async (t) => {
  let sessions = [session(NOON - 1000)];
  const host = runOfficialHost(t, applyHistory, { now: NOON, services: { "agents/v1": { sessions: async () => ({ sessions, others: [] }) } } });
  await host.call(METHODS.setSettings, { retentionDays: 7 });
  await host.advance(4000);
  assert.equal((await host.call(METHODS.getState)).records.length, 1);
  sessions = [];
  host.sleep(10 * DAY);
  assert.equal((await host.call(METHODS.getState)).records.length, 0);
});

test("agent history: a change that arrives while a sync is running is picked up", async (t) => {
  let sessions = [];
  let release = null;
  let hold = true;
  const host = runOfficialHost(t, applyHistory, {
    now: NOON,
    services: {
      "agents/v1": {
        sessions: async () => {
          const answer = { sessions, others: [] };
          if (hold) await new Promise((resolve) => (release = resolve));
          return answer;
        },
      },
    },
  });
  host.emit("agents/v1", "changed", {});
  await host.advance(3500);
  assert.ok(release, "the first sync is waiting for its answer");
  sessions = [session(NOON)];
  hold = false;
  host.emit("agents/v1", "changed", {});
  await host.advance(3500);
  release();
  await settled();
  await host.advance(3500);
  assert.equal((await host.call(METHODS.getState)).records.length, 1);
});

test("agent history: the day limit counts calendar days across a clock change", () => {
  const before = process.env.TZ;
  process.env.TZ = "America/New_York";
  try {
    assert.equal(cutoffDay(new Date(2026, 2, 9, 0, 30).getTime(), 2), "2026-03-08");
    assert.equal(cutoffDay(new Date(2026, 10, 1, 23, 30).getTime(), 2), "2026-10-31");
  } finally {
    if (before === undefined) delete process.env.TZ;
    else process.env.TZ = before;
  }
});

const config = normalizeConfig({ endpoint: "https://s3.example.com", bucket: "shots", region: "auto" });
const put = (response, keys = { accessKeyId: "AK", secretAccessKey: "SK" }) =>
  putObject(async () => response, { config, keys, key: "a.png", body: new Uint8Array([1]), now: new Date(NOON) }).then(() => null, errorInfo);

test("image host: a clock that is off is named as the reason", async () => {
  const info = await put({ ok: false, status: 403, text: async () => "<Error><Code>RequestTimeTooSkewed</Code></Error>" });
  assert.equal(info.reason, "clock");
  assert.match(failureText(info, textFor("zh-CN")), /时间/);
  assert.match(failureText(info, textFor("en")), /clock/);
});

test("image host: a key ID that cannot be sent is a key problem, not a network one", async () => {
  const info = await put({ ok: true, status: 200, text: async () => "" }, { accessKeyId: "AK密钥", secretAccessKey: "SK" });
  assert.equal(info.reason, "auth");
});

test("image host: invisible characters pasted with a key are dropped", async (t) => {
  const saved = {};
  const secrets = { list: async () => ({ names: Object.keys(saved) }), set: async ({ name, value }) => void (saved[name] = value), get: async ({ name }) => ({ value: saved[name] ?? null }), remove: async () => {} };
  const host = runOfficialHost(t, applyImageHost, { extras: { screenshotActions: { register: () => {} } }, services: { "secrets/v1": secrets, "clipboard/v1": {}, "screenshots/v1": {} } });
  await host.call("saveKeys", { accessKeyId: "\u200bAKID \ufeff", secretAccessKey: " sec\u200bret\n" });
  assert.deepEqual(saved, { "access-key-id": "AKID", "secret-access-key": "secret" });
});
