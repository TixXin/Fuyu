import assert from "node:assert/strict";
import { rmSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { commit, git, head, ids, lines, raw, status, text, twoMachines, write } from "./twoMachines.mjs";

test("without a peer address nothing happens, and two paired machines that are equal stay silent", () => twoMachines(({ mac, win, sync, said }) => {
  sync();
  assert.equal(head(mac), head(win));
  assert.equal(sync().state, "same");
  assert.deepEqual(said, []);
  git(["config", "--unset", "fuyu.peer"], mac);
  assert.equal(sync().state, "off");
  assert.deepEqual(said, []);
}));

test("whichever machine is ahead, the other one fast-forwards to the same commit", () => twoMachines(({ mac, win, sync }) => {
  const fromWin = commit(win, "win.txt", "win\n");
  assert.equal(sync().state, "synced");
  assert.equal(head(mac), fromWin);
  const fromMac = commit(mac, "mac.txt", "mac\n");
  assert.equal(sync().state, "synced");
  assert.equal(head(win), fromMac);
  assert.equal(text(win, "mac.txt"), "mac\n");
  assert.equal(status(mac) + status(win), "");
}));

test("new commits on both machines end in one merge, every commit keeps its id and uncommitted work stays put", () => twoMachines(({ mac, win, sync }) => {
  const mine = commit(mac, "mac.txt", "mac\n");
  const theirs = commit(win, "f.txt", lines({ 1: "win changed line 1" }));
  write(mac, "f.txt", lines({ 10: "someone on the mac is editing" }));
  write(win, "f.txt", lines({ 1: "win changed line 1", 6: "someone on windows is editing" }));
  write(win, "new.txt", "untracked\n");
  assert.equal(sync().state, "synced");
  assert.equal(head(mac), head(win));
  for (const sha of [mine, theirs]) assert.ok(ids(mac).includes(sha), "the original commit is in the shared history");
  assert.equal(text(mac, "f.txt"), lines({ 1: "win changed line 1", 10: "someone on the mac is editing" }));
  assert.equal(text(win, "f.txt"), lines({ 1: "win changed line 1", 6: "someone on windows is editing" }));
  assert.equal(status(mac), "M f.txt");
  assert.equal(status(win), "M f.txt\n?? new.txt");
}));

test("after a batch lands, the other machine shows nothing ahead or behind without fetching from GitHub itself", () => twoMachines(({ origin, mac, win, sync }) => {
  commit(win, "win.txt", "win\n");
  sync();
  git(["push", "-q", "origin", "main"], mac);
  git(["remote", "set-url", "origin", `${origin}-unreachable`], win);
  sync();
  assert.equal(git(["rev-list", "--left-right", "--count", "origin/main...HEAD"], win), "0\t0");
}));

test("a checkout with CRLF line endings follows without showing any change", () => twoMachines(({ mac, win, sync }) => {
  git(["config", "core.autocrlf", "true"], win);
  rmSync(path.join(win, "f.txt"));
  git(["checkout", "-q", "--", "f.txt"], win);
  commit(mac, "f.txt", lines({ 2: "mac" }));
  write(win, "f.txt", lines({ 9: "editing on windows" }).replace(/\n/g, "\r\n"));
  assert.equal(sync().state, "synced");
  assert.equal(raw(win, "f.txt"), lines({ 2: "mac", 9: "editing on windows" }).replace(/\n/g, "\r\n"));
  assert.equal(git(["diff", "--numstat"], win).split("\t").slice(0, 2).join(" "), "1 1");
}));
