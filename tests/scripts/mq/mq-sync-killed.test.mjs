import assert from "node:assert/strict";
import childProcess, { spawnSync } from "node:child_process";
import { existsSync, rmSync, writeFileSync } from "node:fs";
import { syncBuiltinESMExports } from "node:module";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { applyRewrite } from "../../../scripts/mq/peerRewrite.mjs";
import { addHook, dieBeforeReplacing, killBeforeMainMoves, killWhileWriting, runFollow, runPeer } from "./killedRound.mjs";
import { commit, git, head, lines, status, text, twoMachines, write } from "./twoMachines.mjs";

const MQ = fileURLToPath(new URL("../../../scripts/mq/mq.mjs", import.meta.url)).replaceAll("\\", "/");
const short = (sha) => sha.slice(0, 7);
const tryIn = (dir, command, ...args) => spawnSync(command, args, { cwd: dir, encoding: "utf8" });
const checked = (dir) => addHook(dir, "pre-commit", `exec node "${MQ}" check-commit`);

test("a commit that lands while shared commits are being replaced is kept and named", () => twoMachines(({ mac, sync }) => {
  commit(mac, "secret.txt", "do not publish\n", "oops");
  sync();
  const [from, origin] = ["HEAD", "HEAD~1"].map((rev) => git(["rev-parse", rev], mac));
  const to = git(["commit-tree", "-p", origin, "-m", "without the secret", `${origin}^{tree}`], mac);
  const original = childProcess.execFileSync;
  let late;
  childProcess.execFileSync = (command, args, ...rest) => {
    if (!late && args[0] === "symbolic-ref") {
      late = "being made";
      late = commit(mac, "late.txt", "late\n");
    }
    return original(command, args, ...rest);
  };
  syncBuiltinESMExports();
  let result;
  try {
    result = applyRewrite(mac, { from, to, origin });
  } finally {
    childProcess.execFileSync = original;
    syncBuiltinESMExports();
  }
  assert.ok(late);
  assert.equal(head(mac), late);
  assert.equal(text(mac, "late.txt"), "late\n");
  assert.equal(result.ok, false);
  assert.match(result.extra.join("\n"), /edit late\.txt/);
}));

function halfWritten(work) {
  return twoMachines(async (both) => {
    const { win, sync } = both;
    commit(win, "g.txt", lines());
    commit(win, "own.txt", "own\n");
    sync();
    commit(win, "f.txt", lines({ 1: "incoming" }));
    const theirs = commit(win, "g.txt", lines({ 1: "incoming" }), "their work on g");
    await work({ ...both, theirs });
  });
}

test("after a kill, a file that still lacks the incoming change cannot be committed until the sync is finished", () => halfWritten(async ({ mac, dispatch, sync }) => {
  write(mac, "f.txt", lines({ 9: "someone is editing" }));
  await killWhileWriting(mac, runPeer(mac, dispatch));
  checked(mac);
  const moved = head(mac);
  write(mac, "g.txt", lines({ 10: "written on the old content" }));
  for (const attempt of [["git", "commit", "-q", "-m", "g", "--", "g.txt"], [process.execPath, MQ, "commit-part", "-m", "g", "--", "g.txt"]]) {
    const refused = tryIn(mac, ...attempt);
    assert.notEqual(refused.status, 0, attempt.join(" "));
    assert.match(refused.stderr, /g\.txt[\s\S]*pnpm mq:sync/);
    assert.equal(head(mac), moved);
  }
  write(mac, "own.txt", "not part of the round\n");
  assert.equal(tryIn(mac, "git", "commit", "-q", "-m", "own", "--", "own.txt").status, 0);
  sync();
  assert.equal(text(mac, "g.txt"), lines({ 1: "incoming", 10: "written on the old content" }));
  assert.equal(tryIn(mac, "git", "commit", "-q", "-m", "g", "--", "g.txt").status, 0);
}));

for (const side of ["mac", "win"]) {
  test(`a commit that undid an incoming change after a kill wakes someone once, with the file and both commits (${side === "mac" ? "this" : "the other"} machine)`, () => twoMachines(async (both) => {
    const { mac, win, dispatch, sync, woken } = both;
    const [killed, sender] = side === "mac" ? [mac, win] : [win, mac];
    commit(sender, "g.txt", lines());
    sync();
    commit(sender, "f.txt", lines({ 1: "incoming" }));
    const theirs = commit(sender, "g.txt", lines({ 1: "incoming" }), "their work on g");
    write(killed, "f.txt", lines({ 9: "someone is editing" }));
    if (side === "win") git(["fetch", "-q", mac, "main:refs/remotes/peer/main"], win);
    await killWhileWriting(killed, side === "mac" ? runPeer(mac, dispatch) : runFollow(win, theirs));
    const undoing = commit(killed, "g.txt", lines({ 10: "written on the old content" }));
    sync();
    assert.equal(woken.length, 1);
    assert.match(woken[0], new RegExp(`g\\.txt[\\s\\S]*${short(theirs)}[\\s\\S]*${short(undoing)}`));
    assert.doesNotMatch(woken[0], /f\.txt/);
    sync();
    assert.equal(woken.length, 1);
  }));
}

test("a commit made on top of the incoming content while a round is unfinished is let through and wakes nobody", () => halfWritten(async ({ mac, win, dispatch, sync, woken }) => {
  write(mac, "f.txt", lines({ 9: "someone is editing" }));
  await dieBeforeReplacing(mac, "f.txt", runPeer(mac, dispatch));
  checked(mac);
  assert.equal(text(mac, "g.txt"), lines({ 1: "incoming" }), "g.txt was already written");
  write(mac, "g.txt", lines({ 1: "incoming", 10: "more" }));
  const allowed = tryIn(mac, "git", "commit", "-q", "-m", "more", "--", "g.txt");
  assert.equal(allowed.status, 0, allowed.stderr);
  assert.equal(tryIn(mac, "git", "commit", "-q", "-m", "f", "--", "f.txt").status, 1, "f.txt still lacks the incoming change");
  assert.equal(sync().state, "synced");
  assert.equal(text(win, "g.txt"), lines({ 1: "incoming", 10: "more" }));
  assert.deepEqual(woken, []);
}));

for (const [when, file] of [["before", "f.txt"], ["after", "g.txt"]]) {
  test(`an uncommitted file edited again after a kill just ${when} it was replaced has the incoming change once`, () => halfWritten(async ({ mac, dispatch, sync }) => {
    write(mac, "f.txt", lines({ 9: "someone is editing" }));
    write(mac, "g.txt", lines({ 9: "replaced last" }));
    await dieBeforeReplacing(mac, file, runPeer(mac, dispatch));
    write(mac, "f.txt", text(mac, "f.txt").replace("line 11", "and goes on"));
    sync();
    assert.equal(text(mac, "f.txt"), lines({ 1: "incoming", 9: "someone is editing", 11: "and goes on" }));
    assert.equal(text(mac, "g.txt"), lines({ 1: "incoming", 9: "replaced last" }));
    assert.equal(status(mac), "M f.txt\n M g.txt");
  }));
}

for (const meanwhile of [false, true]) {
  test(`a round killed after the files and the index were written but before main moved is cleaned up${meanwhile ? ", also when someone committed and edited since" : ""}`, () => twoMachines(async ({ mac, win, dispatch, sync }) => {
    commit(win, "g.txt", lines());
    commit(win, "gone.txt", "will be deleted\n");
    sync();
    commit(win, "g.txt", lines({ 1: "incoming" }));
    commit(win, "sub/new.txt", "new\n");
    git(["rm", "-q", "gone.txt"], win);
    git(["commit", "-q", "-m", "delete gone.txt"], win);
    await killBeforeMainMoves(mac, runPeer(mac, dispatch));
    assert.match(status(mac), /^M {2}g\.txt/m, "the index was already written");
    if (meanwhile) {
      commit(mac, "own.txt", "own\n");
      write(mac, "g.txt", lines({ 1: "incoming", 10: "edited after the kill" }));
    }
    assert.equal(sync().state, "synced");
    assert.equal(head(mac), head(win));
    assert.equal(text(mac, "g.txt"), lines({ 1: "incoming", ...(meanwhile ? { 10: "edited after the kill" } : {}) }));
    assert.equal(text(mac, "sub/new.txt"), "new\n");
    assert.equal(existsSync(path.join(mac, "gone.txt")), false);
    assert.equal(status(mac), meanwhile ? "M g.txt" : "");
  }));
}

test("a commit that lands while git is writing the files leaves nothing staged behind", () => twoMachines(({ mac, win, sync }) => {
  commit(mac, "mine.txt", "one\n");
  sync();
  commit(win, "f.txt", lines({ 1: "incoming" }));
  commit(win, "new.txt", "new\n");
  const [monitor, armed] = ["monitor.sh", "armed"].map((name) => path.join(path.dirname(mac), name).replaceAll("\\", "/"));
  writeFileSync(monitor, `#!/bin/sh\nif [ -n "$GIT_REFLOG_ACTION" ] && [ -f "${armed}" ]; then\n  rm -f "${armed}"\n  cd "${mac.replaceAll("\\", "/")}"\n  unset GIT_REFLOG_ACTION GIT_INDEX_FILE GIT_DIR\n  echo two > mine.txt\n  git -c core.fsmonitor=false commit -q -m "another session" -- mine.txt\nfi >&2\nprintf /\nexit 1\n`, { mode: 0o755 });
  writeFileSync(armed, "");
  git(["config", "core.fsmonitorHookVersion", "1"], mac);
  git(["config", "core.fsmonitor", monitor], mac);
  sync();
  git(["config", "--unset", "core.fsmonitor"], mac);
  assert.equal(existsSync(armed), false, "the other session committed in the middle of the merge");
  assert.match(git(["log", "--format=%s"], mac), /another session/);
  assert.equal(status(mac), "");
  assert.equal(sync().state, "same");
  assert.equal(text(win, "mine.txt"), "two\n");
  assert.equal(text(mac, "f.txt"), lines({ 1: "incoming" }));
}));

for (const dirty of [false, true]) {
  const around = dirty ? ", also around an uncommitted file" : "";
  const prepare = ({ mac, win, sync }) => {
    sync();
    commit(win, "f.txt", lines({ 1: "incoming" }));
    commit(win, "new.txt", "new\n");
    if (dirty) write(mac, "f.txt", lines({ 9: "someone is editing" }));
    return [head(mac), status(mac)];
  };
  const synced = ({ mac, win, sync }) => {
    assert.equal(sync().state, "synced");
    assert.equal(head(mac), head(win));
    assert.equal(text(mac, "f.txt"), lines({ 1: "incoming", ...(dirty ? { 9: "someone is editing" } : {}) }));
    assert.equal(status(mac), dirty ? "M f.txt" : "");
  };

  test(`a lock left on main is named as the reason and nothing is written${around}`, () => twoMachines((both) => {
    const { mac, sync, said } = both;
    const before = prepare(both);
    const lock = path.join(mac, ".git", "refs", "heads", "main.lock");
    writeFileSync(lock, "");
    assert.equal(sync().state, "failed");
    assert.match(said.join("\n"), /main\.lock/);
    assert.doesNotMatch(said.join("\n"), /index\.lock/);
    assert.deepEqual([head(mac), status(mac)], before);
    rmSync(lock);
    synced(both);
  }));

  test(`when git refuses to move main, the files and the index are put back and the reason is given${around}`, () => twoMachines((both) => {
    const { mac, sync, said } = both;
    const before = prepare(both);
    const unhook = addHook(mac, "reference-transaction", "[ \"$1\" = prepared ] && grep -q \" refs/heads/main$\" || exit 0\nexit 1");
    assert.equal(sync().state, "failed");
    unhook();
    assert.match(said.join("\n"), /写文件时出错：.*hook/);
    assert.deepEqual([head(mac), status(mac)], before);
    synced(both);
  }));
}
