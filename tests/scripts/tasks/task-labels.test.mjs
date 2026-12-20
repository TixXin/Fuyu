import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { formatTask } from "../../../scripts/tasks/taskFile.mjs";
import {
  DEFAULT_LABEL_SYNC_COOLDOWN_MS,
  labelSyncCachePath,
  readLabelSyncCache,
  syncLabelsForTaskAction,
} from "../../../scripts/tasks/taskLabels.mjs";

const ORIGIN = "https://github.com/TixXin/fuyu.git";
const task = (id, fields = {}) => ({ fields: { id, title: `任务 ${id}`, status: "待做", scope: [], depends: [], ...fields }, body: "" });

function initRepo(tasks) {
  const root = mkdtempSync(path.join(tmpdir(), "task-labels-"));
  execFileSync("git", ["init", "-q", "-b", "main"], { cwd: root, stdio: "pipe" });
  mkdirSync(path.join(root, "docs/tasks/E"), { recursive: true });
  for (const item of tasks) writeFileSync(path.join(root, `docs/tasks/E/${item.fields.id}.md`), formatTask(item));
  return root;
}

test("tasks add skips label sync when --no-labels is set", (t) => {
  const root = initRepo([task("E1", { issue: "2117" })]);
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const synced = [];
  const result = syncLabelsForTaskAction(root, "add", { _: ["E1"], "no-labels": true }, {
    originUrl: ORIGIN,
    sync: (numbers) => synced.push(numbers),
    log: () => {},
  });
  assert.deepEqual(result, { synced: [], skipped: [], reason: "no-labels" });
  assert.deepEqual(synced, []);
  assert.equal(existsSync(labelSyncCachePath(root)), false);
});

test("repeated tasks add on the same issue skips duplicate sync within cooldown and resumes after expiry", (t) => {
  const root = initRepo([
    task("E1", { issue: "2117" }),
    task("E1.1", { parent: "E1", issue: "2117" }),
    task("E1.2", { parent: "E1", issue: "2117" }),
    task("E1.3", { parent: "E1", issue: "2200" }),
  ]);
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const synced = [];
  const logs = [];
  let clock = 1_700_000_000_000;
  const run = (action, options) => syncLabelsForTaskAction(root, action, options, {
    originUrl: ORIGIN,
    now: () => clock,
    sync: (numbers) => synced.push(numbers),
    log: (line) => logs.push(line),
  });

  const first = run("add", { _: ["E1.1"] });
  assert.deepEqual(first, { synced: [2117], skipped: [], reason: "synced" });
  assert.deepEqual(synced, [[2117]]);
  assert.equal(readLabelSyncCache(labelSyncCachePath(root))["2117"], clock);

  clock += 10_000;
  const second = run("add", { _: ["E1.2"] });
  assert.deepEqual(second, { synced: [], skipped: [2117], reason: "cooldown" });
  assert.deepEqual(synced, [[2117]]);
  assert.match(logs.at(-1), /#2117.*跳过重复同步/);

  clock += 10_000;
  const mixed = run("add", { _: ["E1.3"] });
  assert.deepEqual(mixed, { synced: [2200], skipped: [2117], reason: "synced" });
  assert.deepEqual(synced, [[2117], [2200]]);

  clock += DEFAULT_LABEL_SYNC_COOLDOWN_MS;
  const expired = run("add", { _: ["E1.2"] });
  assert.deepEqual(expired, { synced: [2117], skipped: [], reason: "synced" });
  assert.deepEqual(synced, [[2117], [2200], [2117]]);
});

test("state-changing commands (claim, add --claim, done) bypass cooldown and failed syncs do not poison the cache", (t) => {
  const root = initRepo([task("E1", { issue: "2117" })]);
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const synced = [];
  const warnings = [];
  let clock = 1_700_000_000_000;

  const failed = syncLabelsForTaskAction(root, "add", { _: ["E1"] }, {
    originUrl: ORIGIN,
    now: () => clock,
    sync: () => { throw new Error("network down"); },
    log: () => {},
    warn: (line) => warnings.push(line),
  });
  assert.equal(failed.reason, "error");
  assert.match(warnings[0], /#2117.*network down/);
  assert.deepEqual(readLabelSyncCache(labelSyncCachePath(root)), {});

  const ok = syncLabelsForTaskAction(root, "add", { _: ["E1"] }, {
    originUrl: ORIGIN,
    now: () => clock,
    sync: (numbers) => synced.push(numbers),
    log: () => {},
  });
  assert.deepEqual(ok.synced, [2117]);

  clock += 1_000;
  for (const [action, opts] of [["claim", { _: ["E1"] }], ["add", { _: ["E1"], claim: true }], ["done", { _: ["E1"] }]]) {
    const res = syncLabelsForTaskAction(root, action, opts, {
      originUrl: ORIGIN,
      now: () => clock,
      sync: (numbers) => synced.push(numbers),
      log: () => {},
    });
    assert.deepEqual(res.synced, [2117], `${action} must not skip label sync`);
    clock += 1_000;
  }
  assert.equal(synced.length, 4);
});

test("label sync respects FUYU_ISSUE_LABELS=0 and non-fuyu origins", (t) => {
  const root = initRepo([task("E1", { issue: "2117" })]);
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const synced = [];
  assert.equal(syncLabelsForTaskAction(root, "add", { _: ["E1"] }, { originUrl: ORIGIN, env: { FUYU_ISSUE_LABELS: "0" }, sync: (n) => synced.push(n) }).reason, "env-disabled");
  assert.equal(syncLabelsForTaskAction(root, "add", { _: ["E1"] }, { originUrl: "https://github.com/other/repo.git", sync: (n) => synced.push(n) }).reason, "other-repo");
  assert.deepEqual(synced, []);
});
