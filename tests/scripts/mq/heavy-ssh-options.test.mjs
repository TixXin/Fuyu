import assert from "node:assert/strict";
import { test } from "node:test";
import { sshOptions } from "../../../scripts/heavy/ssh-options.mjs";

const socketOf = (options) => options.find((option) => option.startsWith("ControlPath="));
const mac = (pid, more = {}) => sshOptions({ pid, platform: "darwin", home: "/Users/me", makeDir: () => {}, list: () => [], ...more });

test("jobs are spread over several shared connections, and one process keeps to one", () => {
  const sockets = new Set(Array.from({ length: 24 }, (_, index) => socketOf(mac(7000 + index))));
  assert.equal(sockets.size, 6);
  assert.equal(socketOf(mac(7000)), socketOf(mac(7000)));
  assert.ok(mac(1).includes("ControlMaster=auto"));
});

test("once enough connections are open, new jobs join one of them instead of logging in again", () => {
  const list = () => ["0-winrel", "2-winrel", "3-winrel", "5-winrel", "1-winrel.x7Gq", "notes.txt"];
  const used = new Set(Array.from({ length: 12 }, (_, index) => socketOf(mac(index, { list })).match(/ssh\/(\d)-/)[1]));
  assert.deepEqual([...used].sort(), ["0", "2", "3", "5"]);
  const few = new Set(Array.from({ length: 12 }, (_, index) => socketOf(mac(index, { list: () => ["0-winrel"] }))));
  assert.equal(few.size, 6);
});

test("without usable socket paths every command opens its own connection as before", () => {
  const plain = sshOptions({ platform: "win32" });
  assert.equal(socketOf(plain), undefined);
  assert.ok(plain.includes("BatchMode=yes"));
  assert.deepEqual(mac(1, { home: "/Users/first last" }), plain);
  assert.deepEqual(mac(1, { home: `/Users/${"x".repeat(80)}` }), plain);
  assert.deepEqual(mac(1, { makeDir: () => { throw new Error("read-only"); } }), plain);
});
