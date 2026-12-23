import assert from "node:assert/strict";
import test from "node:test";
import { RUST, world } from "./changeBaseRepo.mjs";

const LAND_CHECK = "mq/land-check.mjs";

function landing(work) {
  return world((w) => {
    w.tool("pnpm", 'note(`pnpm ${args.join(" ")}`);');
    w.tool("cargo", 'note(`cargo ${args[0]}`);\nprocess.exit(7);');
    const dir = w.repo("checkout");
    const base = w.git(dir, "rev-parse", "HEAD");
    const share = (sha) => w.git(dir, "update-ref", "refs/remotes/origin/main", sha);
    const check = (args, given) => w.run(dir, LAND_CHECK, args, given === undefined ? {} : { FUYU_CHANGE_BASE: given });
    return work({ ...w, dir, base, share, check });
  });
}

test("the Rust tests still run after another job moved the shared origin/main onto the commit being verified", () => landing(({ dir, base, commit, share, check, calls }) => {
  share(commit(dir, RUST, "fn changed() {}\n"));
  const { code, output } = check([], base);
  assert.deepEqual(calls(), ["pnpm check", "cargo test"], output);
  assert.equal(code, 1, "a failing cargo test fails the check");
}));

test("a base that is the verified commit itself is an error, not a landing without Rust changes", () => landing(({ dir, commit, share, check, calls }) => {
  const sha = commit(dir, RUST, "fn changed() {}\n");
  share(sha);
  for (const given of [undefined, sha]) {
    const { code, output } = check([], given);
    assert.equal(code, 1, output);
    assert.match(output, new RegExp(sha.slice(0, 9)));
    assert.doesNotMatch(output, /skipping cargo test/);
  }
  assert.deepEqual(calls(), []);
}));

test("commits that cancel out, and a base nobody can find, are errors too", () => landing(({ dir, base, commit, git, share, check, calls }) => {
  share(base);
  commit(dir, RUST, "fn changed() {}\n");
  for (const missing of ["unknown", "f".repeat(40)]) assert.equal(check([], missing).code, 1, missing);
  git(dir, "revert", "--no-edit", "HEAD");
  const { code, output } = check([], base);
  assert.equal(code, 1, output);
  assert.deepEqual(calls(), []);
}));

test("the light check before a push still passes when nothing is ahead of main", () => landing(({ base, share, check }) => {
  share(base);
  const { code, output } = check(["--light"]);
  assert.equal(code, 0, output);
}));
