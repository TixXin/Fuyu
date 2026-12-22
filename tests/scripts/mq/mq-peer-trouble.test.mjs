import assert from "node:assert/strict";
import { existsSync, mkdirSync, renameSync, writeFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { commit, git, head, ids, lines, status, text, twoMachines, write } from "./twoMachines.mjs";

test("a conflict leaves both machines alone, names the files, commits and claims, and wakes the lander once", () => twoMachines(({ mac, win, dispatch, sync, woken }) => {
  commit(win, "docs/tasks/F/F1.md", "---\nid: F1\ntitle: t\nstatus: 进行中\nowner: 某会话\nhost: win-pc\nscope: f.txt\n---\n", "claim F1");
  commit(mac, "f.txt", lines({ 3: "mac" }), "mac edits line 3");
  commit(win, "f.txt", lines({ 3: "win" }), "win edits line 3");
  const before = [head(mac), head(win)];
  assert.deepEqual(sync().files, ["f.txt"]);
  assert.deepEqual([head(mac), head(win)], before);
  assert.equal(status(mac) + status(win), "");
  assert.equal(woken.length, 1);
  for (const part of ["f.txt", "mac edits line 3", "win edits line 3", "F1（某会话 · win-pc）"]) assert.ok(woken[0].includes(part), part);
  sync();
  assert.equal(woken.length, 1, "the same conflict is not announced every ten minutes");

  git(["fetch", "-q", mac, "refs/remotes/peer/main"], mac);
  assert.throws(() => git(["merge", "-q", "FETCH_HEAD"], mac));
  write(mac, "f.txt", lines({ 3: "both" }));
  git(["commit", "-q", "-a", "-m", "resolve"], mac);
  assert.equal(sync().state, "synced");
  assert.equal(head(win), head(mac));
  assert.equal(text(win, "f.txt"), lines({ 3: "both" }));
  assert.equal(existsSync(path.join(dispatch, "peer-trouble.json")), false);
}));

test("uncommitted work in the way holds only that machine back, and it catches up once the file is committed", () => twoMachines(({ mac, win, sync, said, woken }) => {
  const shared = commit(mac, "f.txt", lines({ 3: "mac" }));
  write(win, "f.txt", lines({ 3: "editing the same line" }));
  const before = head(win);
  assert.equal(sync().state, "blocked");
  assert.match(said.join("\n"), /对方没提交的改动挡着：f\.txt/);
  assert.equal(head(win), before);
  assert.equal(text(win, "f.txt"), lines({ 3: "editing the same line" }));
  assert.equal(woken.length, 0, "nobody is woken while a session is simply still editing");
  commit(mac, "mac.txt", "mac\n");
  assert.equal(sync().state, "blocked");
  git(["checkout", "-q", "--", "f.txt"], win);
  assert.equal(sync().state, "synced");
  assert.equal(head(win), head(mac));
  assert.ok(ids(win).includes(shared));
}));

test("both machines blocked for several rounds still converge later without forcing a ref", () => twoMachines(({ mac, win, sync }) => {
  commit(mac, "f.txt", lines({ 1: "mac" }));
  commit(win, "f.txt", lines({ 10: "win" }));
  write(mac, "f.txt", lines({ 1: "mac", 10: "editing on the mac" }));
  write(win, "f.txt", lines({ 1: "editing on windows", 10: "win" }));
  assert.equal(sync().state, "blocked");
  commit(mac, "later.txt", "later\n");
  assert.equal(sync().state, "blocked");
  for (const dir of [mac, win]) git(["checkout", "-q", "--", "f.txt"], dir);
  assert.equal(sync().state, "synced");
  assert.equal(head(mac), head(win));
  assert.equal(text(mac, "f.txt"), lines({ 1: "mac", 10: "win" }));
}));

test("an unreachable machine is skipped, and everything goes over once it is back", () => twoMachines(({ mac, win, sync, woken }) => {
  const mine = commit(mac, "mac.txt", "mac\n");
  renameSync(win, `${win}-off`);
  assert.equal(sync().state, "offline");
  assert.equal(head(mac), mine);
  assert.equal(woken.length, 0);
  renameSync(`${win}-off`, win);
  assert.equal(sync().state, "synced");
  assert.equal(head(win), mine);
}));

test("a commit made on the other machine in the middle of a round is picked up by the next try, not lost", () => twoMachines(({ mac, win, sync }) => {
  commit(mac, "mac.txt", "mac\n");
  const hooks = path.join(win, ".git", "hooks");
  mkdirSync(hooks, { recursive: true });
  const hook = path.join(hooks, "post-receive");
  writeFileSync(hook, `#!/bin/sh\nunset GIT_DIR GIT_QUARANTINE_PATH\nrm -f .git/hooks/post-receive hooks/post-receive\ncd "$(git rev-parse --show-toplevel 2>/dev/null || echo ..)"\necho late > late.txt\ngit add late.txt\ngit commit -q -m "late commit" -- late.txt\n`, { mode: 0o755 });
  assert.equal(sync().state, "synced");
  assert.equal(head(mac), head(win));
  assert.equal(text(mac, "late.txt"), "late\n");
  assert.equal(status(mac) + status(win), "");
}));
