import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { commit, git, head, status, twoMachines, write } from "./twoMachines.mjs";

const REPO = fileURLToPath(new URL("../../../", import.meta.url));
const run = (dir, script, ...args) => spawnSync(process.execPath, [path.join(REPO, script), ...args], { cwd: dir, encoding: "utf8" });
const tryIn = (dir, ...args) => spawnSync("git", args, { cwd: dir, encoding: "utf8" });

test("only the machine that starts the rounds pushes PRs; the other one is told why and how to override", () => twoMachines(({ mac, win, sync }) => {
  commit(win, "win.txt", "win\n");
  const before = run(win, "scripts/mq/mq.mjs", "land", "--yes", "--unverified", "--upto", "nope");
  assert.doesNotMatch(before.stderr, /--peer-offline/, "a machine nobody syncs with lands as before");
  sync();
  const refused = run(win, "scripts/mq/mq.mjs", "land", "--yes", "--unverified", "--upto", "nope");
  assert.equal(refused.status, 1);
  assert.match(refused.stderr, /PR 只从另一台机器推[\s\S]*--peer-offline/);
  for (const [dir, ...flags] of [[win, "--peer-offline"], [mac]]) {
    const allowed = run(dir, "scripts/mq/mq.mjs", "land", "--yes", "--unverified", "--upto", "nope", ...flags);
    assert.match(allowed.stderr, /找不到提交 nope/);
  }
  git(["config", "--unset", "fuyu.peer"], mac);
  assert.match(run(mac, "scripts/mq/mq.mjs", "land", "--yes", "--unverified", "--upto", "nope").stderr, /找不到提交 nope/, "pausing the rounds does not turn the pushing machine into the other one");
}));

test("commits the other machine has cannot be amended, reset or rebased away; new ones still can", () => twoMachines(({ mac, win, sync }) => {
  for (const dir of [mac, win]) git(["config", "core.hooksPath", path.join(REPO, "scripts/githooks")], dir);
  const skipPreCommit = "--no-verify";
  write(win, "own.txt", "one\n");
  git(["add", "own.txt"], win);
  git(["commit", "-q", skipPreCommit, "-m", "own"], win);
  write(win, "own.txt", "two\n");
  git(["commit", "-q", skipPreCommit, "--amend", "-m", "own, amended before anyone saw it", "--", "own.txt"], win);
  const shared = head(win);
  assert.equal(sync().state, "synced");
  assert.equal(head(mac), shared);
  for (const dir of [mac, win]) {
    for (const rewrite of [["commit", "-q", skipPreCommit, "--amend", "-m", "rewritten"], ["reset", "-q", "--soft", "HEAD~1"]]) {
      const tried = tryIn(dir, ...rewrite);
      assert.notEqual(tried.status, 0, rewrite.join(" "));
      assert.match(tried.stderr, /pnpm mq:peer-rewrite/);
      assert.equal(head(dir), shared);
      assert.equal(status(dir), "");
    }
  }
  write(mac, "next.txt", "next\n");
  git(["add", "next.txt"], mac);
  git(["commit", "-q", skipPreCommit, "-m", "next"], mac);
  assert.equal(tryIn(mac, "commit", "-q", skipPreCommit, "--amend", "-m", "next, amended").status, 0);
}));
