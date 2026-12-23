import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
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

test("commits the other machine has cannot be amended or reset away; new ones still can", () => twoMachines(({ mac, win, sync }) => {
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

test("a rebase of main is refused before it starts, so it is never left halfway", () => twoMachines(({ origin, mac, win, sync }) => {
  for (const file of ["a.txt", "b.txt", "c.txt"]) commit(mac, file, `${file}\n`);
  const elsewhere = path.join(path.dirname(mac), "elsewhere");
  git(["clone", "-q", "-c", "user.name=o", "-c", "user.email=o@o", origin, elsewhere], path.dirname(mac));
  commit(elsewhere, "o.txt", "o\n");
  git(["push", "-q", "origin", "main"], elsewhere);
  sync();
  for (const dir of [mac, win]) {
    git(["config", "core.hooksPath", path.join(REPO, "scripts/githooks")], dir);
    const shared = head(dir);
    for (const rebase of [["rebase", "--onto", "HEAD~2", "HEAD~1"], ["pull", "-q", "--rebase", "origin", "main"]]) {
      const tried = tryIn(dir, ...rebase);
      assert.notEqual(tried.status, 0, rebase.join(" "));
      assert.match(tried.stderr, /pnpm mq:sync/);
      assert.equal(git(["symbolic-ref", "HEAD"], dir), "refs/heads/main");
      assert.deepEqual([head(dir), status(dir)], [shared, ""]);
      assert.equal(["rebase-merge", "rebase-apply"].some((name) => existsSync(path.join(dir, ".git", name))), false);
    }
  }
}));

test("a refused reset says that the files may be old by now, and the command it gives puts them back", () => twoMachines(({ mac, sync }) => {
  commit(mac, "own.txt", "one\n");
  commit(mac, "own.txt", "two\n");
  sync();
  git(["config", "core.hooksPath", path.join(REPO, "scripts/githooks")], mac);
  const shared = head(mac);
  for (const [mode, restore] of [["--hard", ["restore", "--staged", "--worktree", "--"]], ["--mixed", ["restore", "--staged", "--"]]]) {
    const tried = tryIn(mac, "reset", "-q", mode, "HEAD~1");
    assert.notEqual(tried.status, 0, mode);
    assert.equal(head(mac), shared);
    assert.match(status(mac), /own\.txt/, "git had already changed the index");
    assert.ok(tried.stderr.includes(`git ${restore.join(" ")}`), tried.stderr);
    git([...restore, "own.txt"], mac);
    assert.equal(status(mac), "");
  }
}));
