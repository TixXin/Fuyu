import assert from "node:assert/strict";
import { test } from "node:test";
import { channelOf, PER_CHANNEL, sshOptions } from "../../../scripts/heavy/ssh-options.mjs";
import { connection, isTransient, retrySync } from "../../../scripts/heavy/ssh-retry.mjs";

const socketOf = (options) => options.find((option) => option.startsWith("ControlPath="));
const mac = (pid, more = {}) => sshOptions({ pid, platform: "darwin", home: "/Users/me", makeDir: () => {}, list: () => [], ...more });

test("jobs are spread over several shared connections, and one process keeps to one", () => {
  const sockets = new Set(Array.from({ length: 24 }, (_, index) => socketOf(mac(7000 + index))));
  assert.equal(sockets.size, 8);
  assert.equal(socketOf(mac(7000)), socketOf(mac(7000)));
  assert.ok(mac(1).includes("ControlMaster=auto"));
});

test("once enough connections are open, new jobs join one of them instead of logging in again", () => {
  const list = () => ["0-winrel", "2-winrel", "3-winrel", "4-winrel", "5-winrel", "7-winrel", "1-winrel.x7Gq", "notes.txt"];
  const used = new Set(Array.from({ length: 12 }, (_, index) => socketOf(mac(index, { list })).match(/ssh\/(\d)-/)[1]));
  assert.deepEqual([...used].sort(), ["0", "2", "3", "4", "5", "7"]);
  const few = new Set(Array.from({ length: 12 }, (_, index) => socketOf(mac(index, { list: () => ["0-winrel"] }))));
  assert.equal(few.size, 7);
});

test("without usable socket paths every command opens its own connection as before", () => {
  const plain = sshOptions({ platform: "win32" });
  assert.equal(socketOf(plain), undefined);
  assert.ok(plain.includes("BatchMode=yes"));
  assert.deepEqual(mac(1, { home: "/Users/first last" }), plain);
  assert.deepEqual(mac(1, { home: `/Users/${"x".repeat(80)}` }), plain);
  assert.deepEqual(mac(1, { makeDir: () => { throw new Error("read-only"); } }), plain);
});

const holding = (channels) => {
  const sockets = Array.from({ length: 6 }, (_, index) => `${index}-winrel`);
  const holders = channels.flatMap((channel, index) => Array.from({ length: channel }, () => ({ index })));
  return { list: () => [...sockets, ...holders.map((_, at) => `lease-${at + 1}`)], read: (file) => String(holders[Number(file.split("lease-")[1]) - 1].index), isAlive: () => true };
};

test("a shared connection with no room left is passed over", () => {
  const full = PER_CHANNEL;
  const used = new Set(Array.from({ length: 24 }, (_, pid) => channelOf(mac(pid, holding([full, full, 3, full, full, full])))));
  assert.deepEqual([...used], [2]);
  const allFull = new Set(Array.from({ length: 24 }, (_, pid) => channelOf(mac(pid, holding(new Array(6).fill(full))))));
  assert.deepEqual([...allFull].sort(), [6, 7], "another connection is opened when every open one is full");
  const gone = { ...holding([full, full, 3, full, full, full]), isAlive: () => false };
  assert.ok(new Set(Array.from({ length: 24 }, (_, pid) => channelOf(mac(pid, gone)))).size > 1, "leases of dead processes count for nothing");
  assert.ok(PER_CHANNEL * 6 >= 40);
});

test("a refused or reset connection is retried on another one, and anything else is not", () => {
  assert.equal(isTransient("mux_client_request_session: session request failed: Session open refused by peer"), true);
  assert.equal(isTransient("Connection reset by 100.84.232.19 port 22"), true);
  assert.equal(isTransient("ssh: connect to host winrel port 22: Operation timed out"), false);
  const tried = [];
  const slept = [];
  let t = 0;
  const run = (results, patience) => retrySync((options) => {
    tried.push(channelOf(options));
    return results.shift() ?? { status: 255, stderr: "Connection reset by peer" };
  }, { link: connection({ pick: (more) => mac(0, { ...more, ...holding([0, 1, 1, 1, 1, 1]) }) }), log: () => {}, sleep: (ms) => { slept.push(ms); t += ms; }, now: () => t, patience });
  assert.equal(run([{ status: 255, stderr: "Session open refused by peer" }, { status: 0, stderr: "" }]).status, 0);
  assert.equal(new Set(tried).size, 2);
  tried.length = 0;
  slept.length = 0;
  assert.equal(run([], 60_000).transient, true);
  assert.equal(slept.reduce((sum, ms) => sum + ms, 0), 60_000);
  assert.ok(new Set(tried).size >= 4);
  tried.length = 0;
  assert.equal(run([{ status: 1, stderr: "Permission denied" }]).status, 1);
  assert.equal(tried.length, 1);
});

test("after a refusal an open connection with room is tried before a new login", () => {
  const list = () => ["0-winrel", "1-winrel"];
  const link = connection({ pick: (more) => mac(0, { ...more, list }) });
  assert.ok(channelOf(link.options) > 1, "while nothing has failed, more connections are opened");
  assert.ok([0, 1].includes(channelOf(link.rotate())));
});

test("leases of dead processes are removed, and an unreadable one holds no connection", () => {
  const removed = [];
  const list = () => [...Array.from({ length: 6 }, (_, index) => `${index}-winrel`), "lease-11", ...Array.from({ length: PER_CHANNEL }, (_, index) => `lease-${100 + index}`)];
  const picked = new Set(Array.from({ length: 24 }, (_, pid) => channelOf(mac(pid, { list, read: () => "", isAlive: (holder) => holder !== 11, remove: (file) => removed.push(file) }))));
  assert.ok(picked.has(0));
  assert.deepEqual([...new Set(removed)], ["/Users/me/.cache/fuyu-heavy/ssh/lease-11"]);
});

test("a long wait says how it is going every 30 seconds and shares one allowance between steps", () => {
  let t = 0;
  const lines = [];
  const budget = { left: 120_000 };
  const options = { link: connection({ pick: () => [] }), log: (line) => lines.push([t, line]), sleep: (ms) => (t += ms), now: () => t, budget };
  const refused = () => ({ status: 255, stderr: "Connection reset by peer" });
  assert.equal(retrySync(refused, options).transient, true);
  assert.deepEqual(lines.map(([at]) => at), [0, 30_000, 60_000, 90_000, 120_000]);
  assert.equal(budget.left, 0);
  assert.equal(retrySync(refused, options).transient, true);
  assert.equal(t, 120_000, "nothing is left to wait with");
});
