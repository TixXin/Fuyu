import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { bring } from "../../../scripts/mq/bring.mjs";
import { sync as mqSync } from "../../../scripts/mq/sync.mjs";
import { quietly } from "./syncRepos.mjs";
import { commit, git, head, lines, status, text, twoMachines, write } from "./twoMachines.mjs";

const MQ = fileURLToPath(new URL("../../../scripts/mq/mq.mjs", import.meta.url));
const attempt = (args, dir) => spawnSync("git", args, { cwd: dir, encoding: "utf8" });

const HALFWAY = {
  "a rebase that stopped at a conflict": {
    start: (dir) => attempt(["rebase", "side"], dir),
    says: /rebase/,
    end: ["rebase", "--abort"],
  },
  "a merge that is resolved but not committed": {
    start: (dir) => attempt(["merge", "--no-commit", "--no-ff", "clean"], dir),
    says: /merge|合并/,
    end: ["merge", "--abort"],
  },
  "a detached HEAD": {
    start: (dir) => attempt(["checkout", "-q", "--detach"], dir),
    says: /HEAD/,
    end: ["checkout", "-q", "main"],
  },
};

function prepare(dir) {
  git(["branch", "side"], dir);
  git(["branch", "clean"], dir);
  commit(dir, "clash.txt", "main\n");
  const main = head(dir);
  for (const [branch, file] of [["side", "clash.txt"], ["clean", "extra.txt"]]) {
    git(["checkout", "-q", branch], dir);
    commit(dir, file, `${branch}\n`);
  }
  git(["checkout", "-q", "main"], dir);
  assert.equal(head(dir), main);
}

const look = (dir) => ({ head: head(dir), main: git(["rev-parse", "refs/heads/main"], dir), status: status(dir), f: text(dir, "f.txt") });

for (const [what, { start, says, end }] of Object.entries(HALFWAY)) {
  test(`${what} stops every sync with an error and nothing moves`, () => twoMachines(async ({ mac, win, sync, said }) => {
    prepare(mac);
    git(["push", "-q", "origin", "main"], mac);
    git(["pull", "-q", "--ff-only", "origin", "main"], win);
    commit(win, "f.txt", lines({ 1: "incoming" }));
    git(["push", "-q", "origin", "main"], win);
    const target = head(win);
    start(mac);
    write(mac, "f.txt", lines({ 9: "someone is editing" }));
    const before = [look(mac), look(win)];

    let code;
    const out = await quietly(() => {
      code = mqSync(mac);
    });
    assert.deepEqual([look(mac), look(win)], before);
    assert.equal(code, 1, out);
    assert.match(out, says);

    assert.equal(sync().state, "failed");
    assert.match(said.join("\n"), says);
    assert.deepEqual([look(mac), look(win)], before);
    const byHand = spawnSync(process.execPath, [MQ, "peer"], { cwd: mac, encoding: "utf8", env: { ...process.env, FUYU_DISPATCH_DIR: path.join(path.dirname(mac), "dispatch") } });
    assert.equal(byHand.status, 1, byHand.stdout);

    const clone = path.join(path.dirname(mac), "clone");
    git(["clone", "-q", "-b", "main", "-c", "user.email=t@t", "-c", "user.name=t", mac, clone], path.dirname(mac));
    commit(clone, "brought.txt", "x\n");
    await quietly(() => assert.equal(bring([], { cwd: clone, wait: { tries: 0, ms: 0 } }), 2));
    assert.deepEqual([look(mac), look(win)], before);

    write(mac, "f.txt", lines());
    git(end, mac);
    write(mac, "f.txt", lines({ 9: "someone is editing" }));
    assert.equal(sync().state, "synced");
    assert.equal(head(mac), target);
    assert.equal(text(mac, "f.txt"), lines({ 1: "incoming", 9: "someone is editing" }));
  }));

  test(`${what} on the other machine is reported, and that machine is left alone`, () => twoMachines(({ mac, win, sync, said }) => {
    prepare(win);
    sync();
    commit(mac, "f.txt", lines({ 1: "incoming" }));
    start(win);
    write(win, "f.txt", lines({ 9: "someone is editing" }));
    const before = look(win);
    assert.equal(sync().state, "failed");
    assert.match(said.join("\n"), says);
    assert.deepEqual(look(win), before);
    write(win, "f.txt", lines());
    git(end, win);
    assert.ok(["same", "synced"].includes(sync().state));
    assert.equal(head(win), head(mac));
  }));
}
