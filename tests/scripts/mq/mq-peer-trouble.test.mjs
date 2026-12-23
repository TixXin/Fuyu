import assert from "node:assert/strict";
import { existsSync, mkdirSync, renameSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { retryAlerts } from "../../../scripts/mq/autolandAlert.mjs";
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

test("a conflict nobody could be woken for is sent again by later rounds, once, and dropped when it is solved", () => twoMachines(({ mac, win, dispatch, sync, woken, lander, wakeWith }) => {
  const clash = (line) => {
    commit(mac, "f.txt", lines({ [line]: "mac" }));
    commit(win, "f.txt", lines({ [line]: "win" }));
  };
  const retry = () => retryAlerts(dispatch, { env: {}, log: () => {}, ...wakeWith });
  const solve = () => {
    git(["fetch", "-q", mac, "refs/remotes/peer/main"], mac);
    git(["merge", "-q", "-X", "ours", "FETCH_HEAD"], mac);
    assert.equal(sync().state, "synced");
  };
  clash(3);
  lander.asleep = true;
  for (let round = 0; round < 3; round += 1) {
    assert.equal(sync().state, "conflict");
    retry();
  }
  assert.equal(woken.length, 0);
  lander.asleep = false;
  sync();
  retry();
  sync();
  retry();
  assert.equal(woken.length, 1);
  assert.match(woken[0], /f\.txt/);
  solve();

  clash(5);
  lander.asleep = true;
  sync();
  solve();
  lander.asleep = false;
  retry();
  assert.equal(woken.length, 1, "a solved conflict wakes nobody");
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

test("an unreachable machine is skipped, and everything goes over once it is back", () => twoMachines(({ mac, win, sync, said, woken }) => {
  const mine = commit(mac, "mac.txt", "mac\n");
  const hour = 60 * 60_000;
  git(["config", "fuyu.peer", "no-such-machine.invalid:/work/app"], mac);
  assert.equal(sync({ now: 1 }).state, "offline", said.join("\n"));
  assert.equal(head(mac), mine);
  assert.equal(woken.length, 0, "a machine that is off overnight is normal");
  for (const at of [25, 90]) sync({ now: at * hour + 1 });
  assert.equal(woken.length, 1, "more than a day is worth one message");
  git(["config", "fuyu.peer", win], mac);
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

test("a wrong folder is a failure to report, not a machine that is switched off", () => twoMachines(({ mac, win, sync, said, woken }) => {
  commit(mac, "mac.txt", "mac\n");
  renameSync(win, `${win}-moved`);
  assert.equal(sync({ now: 1 }).state, "failed");
  assert.match(said.join("\n"), /does not appear to be a git repository|does not exist/);
  sync({ now: 31 * 60_000 });
  assert.equal(woken.length, 1);
  renameSync(`${win}-moved`, win);
  assert.equal(sync().state, "synced");
}));

test("a lock left behind by a process id that is in use again is reported after a day", () => twoMachines(({ mac, sync, woken }) => {
  const day = 24 * 60 * 60_000;
  writeFileSync(path.join(mac, ".git", "fuyu-peer.lock"), JSON.stringify({ pid: process.pid, host: "h", since: 0 }));
  assert.equal(sync({ now: 1 }).state, "busy");
  assert.equal(woken.length, 0);
  sync({ now: day + 2 });
  assert.equal(woken.length, 1);
  assert.match(woken[0], /fuyu-peer\.lock/);
}));

test("commits that reached the other machine in a push reported as failed do not block later rounds", () => {
  const refuseOrigin = (win) => {
    const hook = path.join(win, ".git", "hooks", "update");
    mkdirSync(path.dirname(hook), { recursive: true });
    writeFileSync(hook, `#!/bin/sh\n[ "$1" = refs/remotes/origin/main ] && exit 1\nexit 0\n`, { mode: 0o755 });
    return () => rmSync(hook);
  };
  return Promise.all([false, true].map((unrecorded) => twoMachines(({ mac, win, sync }) => {
    sync();
    commit(mac, "landed.txt", "landed\n");
    git(["push", "-q", "origin", "main"], mac);
    commit(mac, "mac.txt", "mac\n");
    commit(win, "win.txt", "win\n");
    const allow = refuseOrigin(win);
    assert.equal(sync().state, "failed");
    const reached = git(["rev-parse", "refs/remotes/peer/main"], win);
    assert.notEqual(reached, head(win));
    allow();
    if (unrecorded) git(["update-ref", "-d", "refs/remotes/peer/sent"], mac);
    commit(mac, "later.txt", "later\n");
    assert.equal(sync().state, "synced");
    assert.equal(head(mac), head(win));
    assert.ok(ids(win).includes(reached));
    assert.equal(status(mac) + status(win), "");
  })));
});
