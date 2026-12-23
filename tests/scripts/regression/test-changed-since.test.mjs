import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import test from "node:test";
import { fileURLToPath } from "node:url";
import * as testChanged from "../../../scripts/regression/test-changed.mjs";
import { RUST, world } from "../mq/changeBaseRepo.mjs";

const REPO = fileURLToPath(new URL("../../..", import.meta.url));

test("--since with a commit git cannot find, or with nothing after it, is an error instead of no changes", () => world(({ repo, git, commit }) => {
  const dir = repo("checkout");
  const base = git(dir, "rev-parse", "HEAD");
  const sha = commit(dir, RUST, "fn changed() {}\n");
  assert.deepEqual(testChanged.changedFiles(base, dir), [RUST]);
  assert.deepEqual(testChanged.changedFiles(null, dir), []);
  for (const since of ["no-such-commit", sha, ""]) assert.throws(() => testChanged.changedFiles(since, dir), /--since/, since);
}));

test("in a runner's checkout it does not pick files itself: what was uncommitted is a commit there and would count as nothing", () => {
  const result = spawnSync(process.execPath, ["scripts/regression/test-changed.mjs", "--dry-run"], { cwd: REPO, encoding: "utf8", env: { ...process.env, FUYU_HEAVY: "1", FUYU_CHANGE_BASE: "a".repeat(40) } });
  assert.equal(result.status, 1, result.stdout);
  assert.match(result.stderr, /pnpm test:changed/);
});
