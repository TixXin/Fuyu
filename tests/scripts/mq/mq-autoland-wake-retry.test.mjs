import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { raiseContributorsAlert } from "../../../scripts/build/contributorsGuard.mjs";
import { ALERT_FILE, raiseAlert, requestReview, retryAlerts } from "../../../scripts/mq/autolandAlert.mjs";
import { barkLogin, wakeById, wakeByName, wakeLander } from "../../../scripts/mq/autolandWake.mjs";
import { WAKE_STATE_FILE, readWakeState } from "../../../scripts/mq/autolandPending.mjs";
import { createNotifier } from "../../../scripts/release/notify.mjs";

const ID = "local_78be4be1-134b-4e48-be10-805bf5ee4b0a";
const START = Date.UTC(2026, 11, 22, 10, 0, 0);
const BATCH = "a".repeat(40);
const LOGIN_LOST = "Failed to authenticate: this login reached its time limit and cannot be renewed. Run `claude auth login` to sign in again, or use `claude setup-token` for scripts.";
const CLAUDE = {
  sent: { status: 0, stdout: "SENT\n", stderr: "" },
  loginLost: { status: 1, stdout: `${LOGIN_LOST}\n`, stderr: "" },
  limit: { status: 1, stdout: "", stderr: "You've hit your limit, resets 9pm (someone@example.com)\n" },
  notFound: { status: 0, stdout: "NOT_FOUND\n", stderr: "" },
};

function world(t, { live = true, platform = "darwin" } = {}) {
  const base = mkdtempSync(path.join(tmpdir(), "autoland-retry-"));
  t.after(() => rmSync(base, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  const dir = path.join(base, "dispatch");
  const sessions = path.join(base, "sessions");
  mkdirSync(dir, { recursive: true });
  mkdirSync(sessions, { recursive: true });
  writeFileSync(path.join(dir, "pusher.json"), JSON.stringify({ sessionId: ID, title: "[推手] 推 PR" }));
  if (live) writeFileSync(path.join(sessions, "7.json"), JSON.stringify({ pid: 7, hostSessionId: ID, name: "[推手] 推 PR" }));
  const env = { FUYU_CLAUDE_SESSIONS_DIR: sessions, FUYU_BARK: "0" };
  const w = { dir, env, reply: CLAUDE.sent, prompts: [], opened: 0, pushes: [], barkWorks: true, minute: 0 };
  const spawn = (command, args) => {
    if (command === "open") {
      w.opened += 1;
      return { status: 0 };
    }
    assert.equal(command, "claude");
    w.prompts.push(args.at(-1));
    return w.reply;
  };
  const push = (kind) => (summary, extra) => {
    if (w.barkWorks) w.pushes.push([kind, summary, extra?.reason]);
    return w.barkWorks;
  };
  const steps = {
    env,
    byId: (message, options) => wakeById(message, { ...options, spawn, platform, isAlive: () => true, sleep: () => {}, waitMs: 3_000 }),
    byName: (message, options) => wakeByName(message, { ...options, spawn }),
    bark: push("lander"),
    login: push("login"),
  };
  const now = () => new Date(START + w.minute * 60_000);
  const quiet = { notifyUser: () => true, log: () => {} };
  const wake = (message, summary, ref) => wakeLander(dir, message, summary, { ...steps, ref, now: now() });
  w.alert = (fields = {}) => raiseAlert(dir, { kind: "failed", summary: "mq:verify 没过", batch: BATCH, commits: 1, ...fields }, { now: now(), wake, ...quiet });
  w.review = (fields = {}) => requestReview(dir, { summary: "请先审 diff", batch: BATCH, base: "origin/main", commits: 1, files: ["scripts/mq/a.mjs"], startedAt: "T", waitMinutes: 1, log: "l", ...fields }, { now: now(), wake, log: () => {} });
  w.contributors = () => raiseContributorsAlert(dir, { summary: "贡献者任务失败" }, { now: now(), wake, ...quiet });
  w.round = (minute, landed = () => false) => {
    w.minute = minute;
    retryAlerts(dir, { ...steps, landed, now: now(), log: () => {} });
  };
  w.handle = () => rmSync(path.join(dir, ALERT_FILE), { force: true });
  w.selfcheck = () => readFileSync(path.join(dir, "selfcheck.log"), "utf8");
  return w;
}

test("an expired claude login is pushed once with the command to run, whatever alerts follow, and again only after it recovered", (t) => {
  const w = world(t);
  w.reply = CLAUDE.loginLost;
  w.alert({ summary: "开始验证" });
  assert.equal(w.prompts.length, 1, "asking by name would fail on the same login");
  w.alert({ summary: "验完" });
  for (const minute of [10, 20, 30, 40, 50]) w.round(minute);
  w.alert({ summary: "下一批没过", batch: "b".repeat(40) });
  assert.deepEqual(w.pushes.map(([kind]) => kind), ["login"]);
  assert.match(w.selfcheck(), /Failed to authenticate: this login reached its time limit/);

  w.reply = CLAUDE.sent;
  w.round(60);
  assert.match(w.prompts.at(-1), /下一批没过/);
  assert.deepEqual(readWakeState(w.dir), { login: null, pending: [] });

  w.reply = CLAUDE.loginLost;
  w.alert({ summary: "又一批", batch: "c".repeat(40) });
  assert.deepEqual(w.pushes.map(([kind]) => kind), ["login", "login"]);
});

test("a lost login push is tried again next round", (t) => {
  const w = world(t);
  w.reply = CLAUDE.loginLost;
  w.barkWorks = false;
  w.alert();
  w.barkWorks = true;
  w.round(10);
  w.round(20);
  assert.equal(w.pushes.length, 1);
});

test("any other failure stays off the phone until about 30 minutes of rounds failed, then pushes once per batch", (t) => {
  const w = world(t);
  w.reply = CLAUDE.limit;
  w.alert({ summary: "正在验证" });
  w.round(10);
  w.round(20);
  assert.deepEqual(w.pushes, []);
  w.round(30);
  assert.deepEqual(w.pushes.map(([kind, summary]) => [kind, summary]), [["lander", "正在验证"]]);
  assert.match(w.pushes[0][2], /hit your limit/);
  w.round(40);
  w.minute = 45;
  w.alert({ summary: "没过" });
  for (const minute of [50, 60, 70, 80, 90]) w.round(minute);
  assert.equal(w.pushes.length, 1);
  assert.doesNotMatch(w.selfcheck(), /someone@example\.com/);
  w.reply = CLAUDE.sent;
  w.round(100);
  assert.match(w.prompts.at(-1), /没过/);
  assert.equal(readWakeState(w.dir).pending.length, 0);
});

test("a retry that gets through never reaches the phone and is not sent twice", (t) => {
  const w = world(t);
  w.reply = CLAUDE.limit;
  w.alert();
  w.reply = CLAUDE.sent;
  w.round(10);
  const sent = w.prompts.length;
  for (const minute of [20, 30, 40, 50]) w.round(minute);
  assert.equal(w.prompts.length, sent);
  assert.deepEqual(w.pushes, []);
});

test("an alert that was handled, landed or replaced by hand drops its unsent message", (t) => {
  const handlers = [
    (w) => w.handle(),
    (w) => writeFileSync(path.join(w.dir, ALERT_FILE), JSON.stringify({ at: "2026-12-22T11:46:23.000Z", kind: "manual", summary: "推手按住", batch: BATCH })),
  ];
  for (const handle of handlers) {
    const w = world(t);
    w.reply = CLAUDE.limit;
    w.alert();
    handle(w);
    const before = w.prompts.length;
    for (const minute of [10, 20, 30, 40]) w.round(minute);
    assert.equal(w.prompts.length, before);
    assert.deepEqual(w.pushes, []);
  }
  const landed = world(t);
  landed.reply = CLAUDE.limit;
  landed.review();
  const before = landed.prompts.length;
  landed.round(10, (batch) => batch === BATCH);
  assert.equal(landed.prompts.length, before);
  assert.equal(readWakeState(landed.dir).pending.length, 0);
});

test("a hand-written manual alert, or a broken state file, wakes nobody", (t) => {
  const w = world(t);
  writeFileSync(path.join(w.dir, ALERT_FILE), JSON.stringify({ at: "2026-12-22T11:46:23.000Z", kind: "manual", summary: "推手按住", batch: BATCH }));
  w.round(10);
  for (const text of ["{broken", "null", "[]", JSON.stringify({ login: 3, pending: [null, { file: 4 }] })]) {
    writeFileSync(path.join(w.dir, WAKE_STATE_FILE), text);
    w.round(20);
  }
  assert.deepEqual([w.prompts, w.pushes, w.opened], [[], [], 0]);
  w.reply = CLAUDE.limit;
  w.alert();
  assert.equal(readWakeState(w.dir).pending.length, 1);
});

test("a review request and a contributors alert retry through the same path as a land alert", (t) => {
  const w = world(t);
  w.reply = CLAUDE.limit;
  w.alert({ summary: "等总管审" });
  w.review();
  w.contributors();
  w.reply = CLAUDE.sent;
  const failed = w.prompts.length;
  w.round(10);
  const sent = w.prompts.slice(failed);
  assert.equal(sent.length, 2);
  assert.match(sent[0], /等总管审[\s\S]*git diff origin\/main/);
  assert.match(sent[1], /贡献者任务失败/);
  assert.equal(readWakeState(w.dir).pending.length, 0);
});

test("a review request sent after its alert got through is still retried", (t) => {
  const w = world(t);
  w.alert({ summary: "等总管审" });
  w.reply = CLAUDE.limit;
  w.review();
  w.reply = CLAUDE.sent;
  const failed = w.prompts.length;
  w.round(10);
  assert.equal(w.prompts.length, failed + 1);
  assert.match(w.prompts.at(-1), /git diff origin\/main/);
});

test("retries stop opening the Claude window while the login is lost or once the phone was told", (t) => {
  const lost = world(t, { live: false });
  lost.reply = CLAUDE.loginLost;
  lost.alert();
  for (const minute of [10, 20, 30, 40]) lost.round(minute);
  assert.equal(lost.opened, 1);
  lost.reply = CLAUDE.notFound;
  lost.round(50);
  assert.equal(readWakeState(lost.dir).login, null, "claude answered, so the login works again");
  lost.round(60);
  assert.equal(lost.opened, 2);

  const closed = world(t, { live: false });
  closed.reply = CLAUDE.notFound;
  closed.alert();
  for (const minute of [10, 20, 30]) closed.round(minute);
  assert.equal(closed.pushes.length, 1);
  const opened = closed.opened;
  for (const minute of [40, 50, 60]) closed.round(minute);
  assert.equal(closed.opened, opened);
});

test("FUYU_AUTOLAND_NO_WAKE skips claude and pushes each alert once right away", (t) => {
  const w = world(t);
  w.env.FUYU_AUTOLAND_NO_WAKE = "1";
  w.alert();
  for (const minute of [10, 20, 30, 40]) w.round(minute);
  assert.deepEqual(w.prompts, []);
  assert.equal(w.pushes.length, 1);
});

test("the reason keeps the useful line and hides mail addresses and keys", () => {
  const why = (stdout, stderr = "", status = 1) => wakeByName("m", { env: {}, spawn: () => ({ status, stdout, stderr }) }).why;
  assert.match(why("Starting\n\u001b[31mError: model overloaded\u001b[0m\nbye\n"), /退出码 1：Error: model overloaded/);
  const hidden = why("", "Error: bad key sk-ant-api03-abcdefghij for me.too@example.com, Bearer abc.def-123456, token=s3cr3tvalue\n");
  assert.match(hidden, /Error: bad key/);
  assert.doesNotMatch(hidden, /abcdefghij|example\.com|abc\.def|s3cr3tvalue/);
  assert.ok(why(`Error: ${"很长 ".repeat(400)}`).length < 260);
  assert.match(why("", "", 1), /退出码 1/);
});

test("the login push names the command and the machine's terminal", () => {
  const posts = [];
  const notifier = createNotifier({ config: { endpoint: "https://bark.example", deviceKeys: ["k"] }, post: (_url, json) => posts.push(JSON.parse(json)) > 0 });
  barkLogin("mq:verify 没过", { notifier, platform: "darwin" });
  assert.match(posts[0].body, /Mac[\s\S]*claude auth login[\s\S]*mq:verify 没过/);
  barkLogin("s", { notifier, platform: "win32" });
  assert.doesNotMatch(posts[1].body, /Mac/);
});
