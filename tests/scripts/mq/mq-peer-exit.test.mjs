import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { claimsHere, peerTasks, savePeerClaims } from "../../../scripts/tasks/taskPeers.mjs";
import { usedIds } from "../../../scripts/tasks/taskIds.mjs";
import { commit, git, head, status, twoMachines, write } from "./twoMachines.mjs";

const REPO = fileURLToPath(new URL("../../../", import.meta.url));
const run = (dir, script, ...args) => spawnSync(process.execPath, [path.join(REPO, script), ...args], { cwd: dir, encoding: "utf8" });
const tryIn = (dir, ...args) => spawnSync("git", args, { cwd: dir, encoding: "utf8" });
const task = (id, extra = "") => `---\nid: ${id}\ntitle: t\nstatus: 待做\n${extra}---\n`;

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
      assert.match(tried.stderr, /FUYU_REWRITE_SHARED=1/);
      assert.equal(head(dir), shared);
      assert.equal(status(dir), "");
    }
  }
  write(mac, "next.txt", "next\n");
  git(["add", "next.txt"], mac);
  git(["commit", "-q", skipPreCommit, "-m", "next"], mac);
  assert.equal(tryIn(mac, "commit", "-q", skipPreCommit, "--amend", "-m", "next, amended").status, 0);
}));

test("each machine sees what the other has claimed and which ids it took, committed or not", async () => {
  let remoteIds;
  await twoMachines(({ mac, win, sync }) => {
    git(["config", "fuyu.machine", "mac-pc"], mac);
    git(["config", "fuyu.machine", "win-pc"], win);
    commit(mac, "docs/tasks/F/F1.md", task("F1"));
    commit(mac, "docs/tasks/F/F2.md", task("F2"));
    sync();
    write(win, "docs/tasks/F/F1.md", task("F1", "owner: 甲\nhost: win-pc\nclaimed: 2026-12-22 05:00\nscope: src/a/\n").replace("待做", "进行中"));
    write(win, "docs/tasks/F/F9.md", task("F9"));
    write(mac, "docs/tasks/F/F2.md", task("F2", "owner: 乙\nhost: mac-pc\nclaimed: 2026-12-22 05:00\nscope: src/b/\n").replace("待做", "进行中"));
    assert.equal(sync().state, "same", "claims cross over even when no commit does");
    assert.deepEqual(peerTasks(mac).map(({ fields }) => fields.id), ["F1", "F9"]);
    assert.deepEqual(peerTasks(win).map(({ fields }) => [fields.id, fields.owner]), [["F2", "乙"]]);
    const taken = run(mac, "scripts/tasks/tasks.mjs", "claim", "F1", "--as", "丙", "--scope", "src/c/");
    assert.notEqual(taken.status, 0);
    assert.match(taken.stderr, /F1 正由 甲 · win-pc 进行中/);
    commit(mac, "docs/tasks/F/F3.md", task("F3"));
    const overlapping = run(mac, "scripts/tasks/tasks.mjs", "claim", "F3", "--as", "丙", "--scope", "src/a/x.ts");
    assert.match(overlapping.stderr, /F1（甲）也在改/);
    remoteIds = usedIds(mac, { gh: async () => [], warn: () => {}, git: async () => "" });
  });
  assert.equal((await remoteIds).get("F9"), "另一台机器");
});

test("claims from the other machine are stored as plain fields only", () => twoMachines(({ mac }) => {
  savePeerClaims(mac, [{ id: "../../x" }, { id: "F1", owner: { a: 1 }, scope: ["src/", 3] }, null]);
  assert.deepEqual(peerTasks(mac).map(({ fields }) => fields), [{ id: "F1", status: "", owner: "", host: "", claimed: "", scope: ["src/"] }]);
  assert.deepEqual(claimsHere(mac), []);
}));
