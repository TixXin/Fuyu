import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { createNotifier } from "../../../scripts/release/notify.mjs";
import { barkLander, liveSession, readPusher, sendPrompt, wakeById, wakeLander, wakeNote, wakePrompt } from "../../../scripts/mq/autolandWake.mjs";

const ID = "local_78be4be1-134b-4e48-be10-805bf5ee4b0a";

function setup(t) {
  const base = mkdtempSync(path.join(tmpdir(), "autoland-wake-"));
  t.after(() => rmSync(base, { recursive: true, force: true }));
  const dir = path.join(base, "dispatch");
  const sessions = path.join(base, "sessions");
  mkdirSync(dir, { recursive: true });
  mkdirSync(sessions, { recursive: true });
  const register = (pid, entry) => writeFileSync(path.join(sessions, `${pid}.json`), JSON.stringify({ pid, ...entry }));
  return { dir, sessions, register, env: { FUYU_CLAUDE_SESSIONS_DIR: sessions } };
}

function fakeSpawn(stdout = "SENT\n") {
  const calls = [];
  const spawn = (command, args) => {
    calls.push([command, ...args]);
    return { status: 0, stdout: command === "claude" ? stdout : "" };
  };
  return { calls, spawn };
}

test("the pusher id and its live process are read from pusher.json and the Claude session registry", (t) => {
  const { dir, sessions, register } = setup(t);
  assert.equal(readPusher(dir), null);
  writeFileSync(path.join(dir, "pusher.json"), JSON.stringify({ sessionId: "推手" }));
  assert.equal(readPusher(dir), null);
  writeFileSync(path.join(dir, "pusher.json"), JSON.stringify({ sessionId: ID, title: "[推手] 推 PR 与发版" }));
  assert.equal(readPusher(dir).sessionId, ID);
  register(11, { hostSessionId: ID, name: "[推手] 推 PR 与发版" });
  register(12, { hostSessionId: "local_other", name: "[总管] 调度" });
  writeFileSync(path.join(sessions, "13.json"), "{broken");
  assert.equal(liveSession(ID, { dir: sessions, isAlive: (pid) => pid === 11 }).pid, 11);
  assert.equal(liveSession(ID, { dir: sessions, isAlive: () => false }), null);
  assert.equal(liveSession(ID, { dir: path.join(sessions, "missing"), isAlive: () => true }), null);
});

test("a released pusher is opened by its claude:// link, then messaged by the exact name its new process registers", (t) => {
  const { dir, register, env } = setup(t);
  writeFileSync(path.join(dir, "pusher.json"), JSON.stringify({ sessionId: ID }));
  const { calls, spawn } = fakeSpawn();
  let naps = 0;
  const sleep = () => {
    naps += 1;
    if (naps === 2) register(52119, { hostSessionId: ID, name: "[推手] 推 PR 与发版" });
  };
  const woke = wakeById("报警全文", { dir, env, spawn, platform: "darwin", isAlive: () => true, sleep, waitMs: 30_000 });
  assert.deepEqual(woke, { ok: true, via: `按 ID ${ID}（[推手] 推 PR 与发版）` });
  assert.deepEqual(calls[0], ["open", `claude://claude.ai/epitaxy/${ID}`]);
  assert.equal(calls[1][0], "claude");
  assert.ok(calls[1].includes("SendMessage") && !calls[1].includes("ListAgents,SendMessage"));
  assert.equal(calls[1].at(-1), sendPrompt("[推手] 推 PR 与发版", "报警全文"));
  assert.match(calls[1].at(-1), /"to" set to "\[推手\] 推 PR 与发版"[\s\S]*<<<\n报警全文\n>>>/);
});

test("waking by id gives up without pusher.json, when the process never shows up, or off macOS", (t) => {
  const { dir, env, register } = setup(t);
  const { calls, spawn } = fakeSpawn();
  assert.match(wakeById("m", { dir, env, spawn, platform: "darwin", sleep: () => {} }).why, /pusher\.json 没有推手会话 ID/);
  assert.deepEqual(calls, []);
  writeFileSync(path.join(dir, "pusher.json"), JSON.stringify({ sessionId: ID }));
  assert.match(wakeById("m", { dir, env, spawn, platform: "darwin", isAlive: () => true, sleep: () => {}, waitMs: 9_000 }).why, /9 秒没等到它的进程/);
  assert.deepEqual(calls.map((call) => call[0]), ["open"]);
  assert.match(wakeById("m", { dir, env, spawn, platform: "win32", sleep: () => {} }).why, /win32 上不会拉起/);
  assert.equal(calls.length, 1);
  const failed = fakeSpawn("FAILED: No agent named x is reachable\n");
  register(7, { hostSessionId: ID, name: "[推手] 推 PR 与发版" });
  assert.match(wakeById("m", { dir, env, spawn: failed.spawn, isAlive: () => true }).why, /按名字「\[推手\] 推 PR 与发版」发送没成功/);
});

test("the chain tries the id, then the name, and keeps the phone quiet the first time both fail", (t) => {
  const { dir } = setup(t);
  const ref = { file: "land-alert.json" };
  const order = [];
  const step = (name, ok) => () => {
    order.push(name);
    return ok ? { ok: true, via: name } : { ok: false, why: `${name} 不行` };
  };
  const bark = (summary) => {
    order.push(`bark:${summary}`);
    return true;
  };
  assert.deepEqual(wakeLander(dir, "m", "s", { ref, env: {}, byId: step("id", true), byName: step("name", true), bark }), { ok: true, via: "id", tried: [] });
  assert.deepEqual(order.splice(0), ["id"]);
  assert.equal(wakeLander(dir, "m", "s", { ref, env: {}, byId: step("id", false), byName: step("name", true), bark }).via, "name");
  assert.deepEqual(order.splice(0), ["id", "name"]);
  const missed = wakeLander(dir, "m", "CI 没过", { ref, env: {}, byId: step("id", false), byName: step("name", false), bark });
  assert.deepEqual([missed.ok, missed.tried, missed.barked], [false, ["id 不行", "name 不行"], false]);
  assert.deepEqual(order.splice(0), ["id", "name"]);
  assert.equal(wakeNote(missed), "没叫醒推手会话（id 不行；name 不行），第 1 次没送到，先不推手机，下一轮再试");
  assert.deepEqual(wakeLander(dir, "m", "s", { ref, env: { FUYU_AUTOLAND_NO_WAKE: "1" }, byId: step("id", true), byName: step("name", true), bark }).tried, ["FUYU_AUTOLAND_NO_WAKE=1"]);
  assert.deepEqual(order.splice(0), ["bark:s"]);
  assert.match(wakePrompt("[推手]", "hello"), /starts with "\[推手\]"[\s\S]*<<<\nhello\n>>>/);
});

test("the Bark push tells the user which session to open and carries the summary", (t) => {
  const { dir } = setup(t);
  const posts = [];
  const notifier = createNotifier({ config: { endpoint: "https://bark.example", deviceKeys: ["k1"] }, post: (url, json) => posts.push([url, JSON.parse(json)]) > 0, prefix: "浮屿 autoland " });
  assert.equal(barkLander("PR 的 CI 没过", { dir, notifier }), true);
  assert.equal(posts[0][0], "https://bark.example/push");
  assert.equal(posts[0][1].title, "浮屿 autoland 叫不醒推手");
  assert.equal(posts[0][1].body, "打开「[推手] 推 PR 与发版」处理：PR 的 CI 没过");
  assert.equal(posts[0][1].level, "timeSensitive");
  writeFileSync(path.join(dir, "pusher.json"), JSON.stringify({ sessionId: ID, title: "[推手] Win 推 PR" }));
  barkLander("s", { dir, notifier });
  assert.match(posts[1][1].body, /^打开「\[推手\] Win 推 PR」处理/);
  assert.equal(barkLander("s", { dir, env: { FUYU_BARK: "0" } }), false);
});
