import assert from "node:assert/strict";
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { peerRewrite } from "../../../scripts/mq/peerRewrite.mjs";
import { commit, git, head, ids, lines, status, text, twoMachines, write } from "./twoMachines.mjs";

const HOOKS = fileURLToPath(new URL("../../../scripts/githooks", import.meta.url));

function rewritable(work) {
  return twoMachines((both) => {
    const { mac, win, sync } = both;
    commit(mac, "secret.txt", "do not publish\n", "oops");
    const old = commit(mac, "after.txt", "after\n", "later work");
    sync();
    for (const dir of [mac, win]) git(["config", "core.hooksPath", HOOKS], dir);
    const without = git(["commit-tree", "-p", "origin/main", "-m", "later work", git(["merge-tree", "--write-tree", "--merge-base", "HEAD~1", "HEAD", "origin/main"], mac)], mac);
    const said = [];
    const rewrite = (...args) => {
      said.length = 0;
      return peerRewrite(args, { cwd: mac, log: (line) => said.push(line) });
    };
    const clean = (dir) => {
      assert.equal(head(dir), without);
      assert.equal(existsSync(path.join(dir, "secret.txt")), false);
      assert.equal(text(dir, "after.txt"), "after\n");
      assert.ok(!ids(dir, "--all").includes(old));
    };
    return work({ ...both, old, without, rewrite, clean, said });
  });
}

test("a rewrite of shared commits moves both machines, keeps uncommitted edits, and the old commits do not come back", () => rewritable(({ mac, win, sync, without, rewrite, clean, said }) => {
  write(win, "f.txt", lines({ 4: "editing on windows" }));
  const before = [head(mac), head(win)];
  assert.equal(rewrite(without), 1);
  assert.match(said.join("\n"), /oops[\s\S]*--yes/);
  assert.deepEqual([head(mac), head(win)], before, "nothing moves without --yes");
  assert.equal(rewrite(without, "--yes"), 0, said.join("\n"));
  [mac, win].forEach(clean);
  assert.equal(text(win, "f.txt"), lines({ 4: "editing on windows" }));
  assert.equal(sync().state, "same");
  git(["config", "core.hooksPath", path.join(win, ".git", "hooks")], win);
  const next = commit(win, "next.txt", "next\n");
  assert.equal(sync().state, "synced");
  assert.equal(head(mac), next);
  assert.equal(status(mac), "");
}));

test("a rewrite that stops says where, keeps the rounds paused, and goes on from there", () => rewritable(({ mac, win, old, sync, without, rewrite, clean, said }) => {
  write(win, "after.txt", "someone is editing this\n");
  write(mac, "secret.txt", "someone is editing this too\n");
  assert.equal(rewrite(without, "--yes"), 1);
  assert.match(said.join("\n"), /停在第 3 步.*secret\.txt/);
  assert.deepEqual([head(mac), head(win)], [old, without]);
  assert.equal(sync().state, "blocked");
  assert.deepEqual([head(mac), head(win)], [old, without], "a paused round does not bring the old commits back");
  assert.equal(rewrite("--abort"), 1);
  git(["checkout", "-q", "--", "secret.txt"], mac);
  assert.equal(rewrite("--continue"), 0, said.join("\n"));
  clean(mac);
  assert.equal(text(win, "after.txt"), "someone is editing this\n");
  assert.equal(sync().state, "same");
}));

test("a commit made on the other machine meanwhile stops the rewrite before anything moved, and it can be given up", () => rewritable(({ mac, win, old, sync, without, rewrite, said }) => {
  write(win, "secret.txt", "blocks the move\n");
  assert.equal(rewrite(without, "--yes"), 1);
  assert.match(said.join("\n"), /停在第 2 步/);
  git(["checkout", "-q", "--", "secret.txt"], win);
  git(["config", "core.hooksPath", path.join(win, ".git", "hooks")], win);
  const late = commit(win, "late.txt", "late\n");
  assert.equal(rewrite("--continue"), 1);
  assert.match(said.join("\n"), /停在第 2 步.*新提交[\s\S]*edit late\.txt/);
  assert.deepEqual([head(mac), head(win)], [old, late]);
  assert.equal(rewrite("--abort"), 0, said.join("\n"));
  assert.equal(sync().state, "synced");
  assert.equal(head(mac), late);
}));

test("a rewrite that origin would undo, or that is no rewrite, is refused", () => rewritable(({ mac, win, rewrite, said }) => {
  git(["push", "-q", "--no-verify", "origin", "main"], mac);
  const stale = git(["commit-tree", "-p", "origin/main~1", "-m", "without the last", "origin/main~1^{tree}"], mac);
  const onTop = git(["commit-tree", "-p", "HEAD", "-m", "on top", "HEAD^{tree}"], mac);
  const before = [head(mac), head(win)];
  assert.equal(rewrite(stale, "--yes"), 1);
  assert.match(said.join("\n"), /不包含 origin\/main/);
  assert.equal(rewrite(onTop, "--yes"), 1);
  assert.deepEqual([head(mac), head(win)], before);
}));

test("a round gives up when its time is over instead of holding up the push", () => twoMachines(({ mac, win, sync }) => {
  commit(mac, "mac.txt", "mac\n");
  const hook = path.join(win, ".git", "hooks", "pre-receive");
  mkdirSync(path.dirname(hook), { recursive: true });
  writeFileSync(hook, "#!/bin/sh\nsleep 12\n", { mode: 0o755 });
  const started = Date.now();
  const result = sync({ budgetMs: 4000 });
  assert.equal(result.state, "failed");
  assert.match(result.why, /秒没做完/);
  assert.ok(Date.now() - started < 11_000, `took ${Date.now() - started} ms`);
}));
