import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, rmSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { usedIds } from "../../../scripts/tasks/taskIds.mjs";
import { claimsHere, peerTasks, savePeerClaims } from "../../../scripts/tasks/taskPeers.mjs";
import { commit, git, lines, twoMachines, write } from "./twoMachines.mjs";

const REPO = fileURLToPath(new URL("../../../", import.meta.url));
const signedOut = (dir) => ({ ...process.env, GH_CONFIG_DIR: path.join(dir, ".git", "no-gh"), GH_TOKEN: "", GITHUB_TOKEN: "" });
const run = (dir, script, ...args) => spawnSync(process.execPath, [path.join(REPO, script), ...args], { cwd: dir, encoding: "utf8", env: signedOut(dir) });
const task = (id, extra = "") => `---\nid: ${id}\ntitle: t\nstatus: 待做\n${extra}---\n`;
const takenBy = (id, owner, host) => task(id, `owner: ${owner}\nhost: ${host}\nclaimed: 2026-12-22 05:00\nscope: src/a/\n`).replace("待做", "进行中");
const name = (mac, win) => [[mac, "mac-pc"], [win, "win-pc"]].forEach(([dir, host]) => git(["config", "fuyu.machine", host], dir));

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

test("a claim reaches the other machine at once, and one made there in between is reported on both sides of a claim", () => twoMachines(({ mac, win, sync, said, woken }) => {
  name(mac, win);
  for (const id of ["F1", "F2"]) commit(mac, `docs/tasks/F/${id}.md`, task(id));
  sync();
  const mine = run(mac, "scripts/tasks/tasks.mjs", "claim", "F1", "--as", "甲", "--scope", "src/a/");
  assert.equal(mine.status, 0, mine.stderr);
  const late = run(win, "scripts/tasks/tasks.mjs", "claim", "F1", "--as", "乙", "--scope", "src/b/");
  assert.notEqual(late.status, 0);
  assert.match(late.stderr, /F1 正由 甲 · mac-pc 进行中/);
  write(win, "docs/tasks/F/F1.md", takenBy("F1", "乙", "win-pc"));
  assert.match(run(mac, "scripts/tasks/tasks.mjs", "claim", "F1", "--as", "甲").stderr, /两台机器都认领了 F1.*甲.*乙/);
  sync();
  sync();
  assert.match(said.join("\n"), /两台认领了同一个任务：F1/);
  assert.equal(woken.length, 1);
}));

test("claims still cross over while the commits of the two machines conflict", () => twoMachines(({ mac, win, sync }) => {
  name(mac, win);
  commit(mac, "docs/tasks/F/F1.md", task("F1"));
  sync();
  commit(mac, "f.txt", lines({ 3: "mac" }));
  commit(win, "f.txt", lines({ 3: "win" }));
  write(win, "docs/tasks/F/F1.md", takenBy("F1", "乙", "win-pc"));
  assert.equal(sync().state, "conflict");
  assert.deepEqual(peerTasks(mac).map(({ fields }) => [fields.id, fields.owner]), [["F1", "乙"]]);
}));

test("a new id skips the ones the other machine has just taken; with that machine off it still works and says so", () => twoMachines(({ mac, win, sync }) => {
  name(mac, win);
  commit(mac, "docs/tasks/README.md", "# t\n\n## 分组\n\n| F | 工具 |\n");
  commit(mac, "docs/tasks/F/F1.md", task("F1"));
  sync();
  write(win, "docs/tasks/F/F2.md", task("F2"));
  const picked = run(mac, "scripts/tasks/tasks.mjs", "id", "F");
  assert.equal(picked.stdout.trim(), "F3", picked.stderr);
  assert.deepEqual(peerTasks(win).map(({ fields }) => fields.id), ["F3"]);
  git(["config", "fuyu.peer", "no-such-machine.invalid:/work/app"], mac);
  const alone = run(mac, "scripts/tasks/tasks.mjs", "claim", "F1", "--as", "甲", "--scope", "src/a/");
  assert.equal(alone.status, 0, alone.stderr);
  assert.match(alone.stderr, /连不上另一台机器/);
}));

test("a round that throws is announced after its grace period instead of only being logged", () => twoMachines(({ mac, sync, woken }) => {
  sync();
  const file = path.join(mac, ".git", "fuyu-peer-claims.json");
  if (existsSync(file)) rmSync(file);
  mkdirSync(file);
  assert.equal(sync({ now: 1 }).state, "failed");
  assert.equal(woken.length, 0);
  sync({ now: 31 * 60_000 });
  assert.equal(woken.length, 1);
}));
