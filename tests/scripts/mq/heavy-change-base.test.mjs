import assert from "node:assert/strict";
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { RUST, world } from "./changeBaseRepo.mjs";

const skip = process.platform === "win32" && "the Windows runner never sends jobs on";

const SSH = `
const command = args.at(-1);
if (/receive-pack/.test(command)) process.exit(require("node:child_process").spawnSync("git", ["receive-pack", process.env.FAKE_RUNNER], { stdio: "inherit" }).status ?? 1);
`;
const SCP = `
const [from] = args.slice(-2);
fs.copyFileSync(from, require("node:path").join(process.env.FAKE_JOBS, require("node:path").basename(from)));
process.exit(1);
`;

function runner(work) {
  return world((w) => {
    const jobs = path.join(w.root, "jobs");
    const shared = path.join(w.root, "runner.git");
    const config = path.join(w.root, "remote.json");
    mkdirSync(jobs);
    w.git(w.root, "init", "-q", "--bare", shared);
    writeFileSync(config, JSON.stringify({ host: "box" }));
    w.tool("ssh", SSH);
    w.tool("scp", SCP);
    w.tool("pnpm", 'note(`pnpm ${args.join(" ")} base=${process.env.FUYU_CHANGE_BASE}`);');
    const env = { FAKE_RUNNER: shared, FAKE_JOBS: jobs, FUYU_HEAVY_REMOTE_CONFIG: config, FUYU_HEAVY_DIR: path.join(w.root, "heavy") };
    const main = w.repo("main");
    const base = w.git(main, "rev-parse", "HEAD");
    w.git(main, "update-ref", "refs/remotes/origin/main", base);
    w.git(main, "remote", "add", "origin", "https://example.invalid/x.git");
    let seen = 0;
    const send = (dir, extra = {}) => {
      const { output } = w.run(dir, "heavy/heavy.mjs", ["--", "node", "scripts/mq/land-check.mjs"], { ...env, ...extra });
      const files = readdirSync(jobs).sort();
      assert.equal(files.length, seen + 1, output);
      seen += 1;
      const texts = files.map((name) => readFileSync(path.join(jobs, name), "utf8").split("\n")[0]);
      return texts.map((line) => JSON.parse(line.slice(line.indexOf("'") + 1, -1).replace(/''/g, "'"))).find(({ sha }) => sha === w.git(dir, "rev-parse", "HEAD"));
    };
    return work({ ...w, main, base, shared, send, env });
  });
}

test("a job carries the base its sender worked out, whatever a later job does to the runner's origin/main", { skip }, () => runner(({ root, main, base, shared, git, commit, send }) => {
  const sha = commit(main, RUST, "fn changed() {}\n");
  const verify = send(main);
  assert.equal(verify.sha, sha);

  const clone = path.join(root, "clone");
  git(root, "clone", "-q", main, clone);
  commit(clone, "other.txt", "other\n");
  const other = send(clone);
  assert.equal(git(shared, "rev-parse", "refs/remotes/origin/main"), sha, "the clone's origin is the main checkout, so it moves the shared branch onto the commit being verified");

  assert.equal(verify.env.FUYU_CHANGE_BASE, base);
  assert.equal(git(shared, "diff", "--name-only", `${verify.env.FUYU_CHANGE_BASE}...${sha}`), RUST);
  assert.equal(other.env.FUYU_CHANGE_BASE, sha, "the clone's own base is what it was cloned from");
}));

test("a base newer than the job's commit still reaches the runner, and a sender without one says so", { skip }, () => runner(({ main, base, shared, git, commit, send }) => {
  const landed = commit(main, "landed.txt", "landed\n");
  git(main, "update-ref", "refs/remotes/origin/main", landed);
  git(main, "checkout", "-q", "-b", "behind", base);
  commit(main, RUST, "fn changed() {}\n");
  const job = send(main);
  assert.equal(job.env.FUYU_CHANGE_BASE, landed);
  assert.equal(git(shared, "cat-file", "-t", landed), "commit");

  git(main, "update-ref", "-d", "refs/remotes/origin/main");
  commit(main, "more.txt", "more\n");
  assert.equal(send(main).env.FUYU_CHANGE_BASE, "unknown", "the runner must not fall back to its shared branch");
}));

test("mq:verify fixes the base before its steps start and hands it to them", { skip }, () => runner(({ main, base, commit, run, env, calls }) => {
  const sha = commit(main, RUST, "fn changed() {}\n");
  const { code, output } = run(main, "mq/mq.mjs", ["verify", sha, "--only", "verify"], env);
  assert.deepEqual(calls(), [`pnpm verify base=${base}`], output);
  assert.equal(code, 1, "the other steps are still missing");
}));

test("mq:verify refuses a commit that is already on origin/main instead of passing it", { skip }, () => runner(({ main, base, run, env, calls }) => {
  const { code, output } = run(main, "mq/mq.mjs", ["verify", base, "--only", "verify"], env);
  assert.equal(code, 1);
  assert.match(output, new RegExp(base.slice(0, 9)));
  assert.deepEqual(calls(), []);
}));
