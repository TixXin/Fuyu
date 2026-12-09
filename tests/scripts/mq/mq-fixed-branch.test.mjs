import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { ensureAutoMerge, land, pushBranch, safeLandBranchRef, sameEffectiveCommit } from "../../../scripts/mq/land.mjs";
import { latestLandPr } from "../../../scripts/mq/wait.mjs";

const git = (args, cwd) => execFileSync("git", ["-c", "user.email=t@t", "-c", "user.name=t", ...args], { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();

async function quietly(run) {
  let out = "";
  const [log, error] = [console.log, console.error];
  console.log = (...args) => { out += `${args.join(" ")}\n`; };
  console.error = (...args) => { out += `${args.join(" ")}\n`; };
  try {
    await run();
  } finally {
    console.log = log;
    console.error = error;
  }
  return out;
}

async function inRepo(run) {
  const saved = Object.fromEntries(Object.entries(process.env).filter(([key]) => key.startsWith("GIT_")));
  for (const key of Object.keys(saved)) delete process.env[key];
  const prev = process.cwd();
  const root = realpathSync(mkdtempSync(path.join(tmpdir(), "mq-fixed-")));
  const remote = path.join(root, "remote.git");
  const main = path.join(root, "app");
  const commit = (cwd, file, body, message) => {
    writeFileSync(path.join(cwd, file), body);
    git(["add", file], cwd);
    git(["commit", "-q", "-m", message], cwd);
    return git(["rev-parse", "HEAD"], cwd);
  };
  try {
    git(["init", "-q", "--bare", "-b", "main", remote], root);
    git(["clone", "-q", remote, main], root);
    assert.ok(path.resolve(main, git(["rev-parse", "--git-dir"], main)).startsWith(root + path.sep));
    commit(main, "base.txt", "base\n", "base");
    git(["push", "-q", "origin", "main"], main);
    process.chdir(main);
    await run({ root, remote, main, commit });
  } finally {
    process.chdir(prev);
    Object.assign(process.env, saved);
    try {
      rmSync(root, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    } catch {}
  }
}

test("safeLandBranchRef and pushBranch refuse main and foreign branches while passing explicit lease SHA for own land/ branch", () => {
  const identity = { login: "TixXin", host: "My-Mac", branch: "main" };
  assert.deepEqual(safeLandBranchRef("land/TixXin/my-mac-main", identity), { ref: "refs/heads/land/TixXin/my-mac-main" });
  assert.deepEqual(safeLandBranchRef("land/TixXin/my-mac-main-only-1234567", identity), { ref: "refs/heads/land/TixXin/my-mac-main-only-1234567" });
  for (const bad of ["main", "", "try/TixXin/my-mac-main", "land/other/my-mac-main", "land/TixXin/other-pc-main", "land/TixXin/my-mac-other"]) {
    assert.ok(safeLandBranchRef(bad, identity).error, `must refuse ${bad}`);
  }

  const pushes = [];
  const fakeGit = {
    remoteSha: (ref) => (ref === "refs/heads/land/TixXin/my-mac-main" ? "1111111111111111111111111111111111111111" : ""),
    pushLease: (ref, expected, rev) => {
      pushes.push({ ref, expected, rev });
      return true;
    },
  };
  assert.equal(pushBranch("main", "2222222", { ...identity, git: fakeGit }), false);
  assert.equal(pushBranch("land/TixXin/other-pc-main", "2222222", { ...identity, git: fakeGit }), false);
  assert.equal(pushes.length, 0);

  assert.equal(pushBranch("land/TixXin/my-mac-main", "2222222", { ...identity, git: fakeGit }), true);
  assert.deepEqual(pushes, [{
    ref: "refs/heads/land/TixXin/my-mac-main",
    expected: "1111111111111111111111111111111111111111",
    rev: "2222222",
  }]);
});

test("ensureAutoMerge re-enables auto-merge and treats already-enabled as success", () => {
  const enabled = [];
  assert.deepEqual(ensureAutoMerge({ autoMerge: (n) => enabled.push(n) }, 42), { ok: true, already: false });
  assert.deepEqual(enabled, [42]);
  assert.deepEqual(ensureAutoMerge({ autoMerge: () => { throw new Error("Pull request auto-merge is already enabled"); } }, 42), { ok: true, already: true });
  assert.throws(() => ensureAutoMerge({ autoMerge: () => { throw new Error("permission denied"); } }, 42), /permission denied/);
});

test("repeated land --upto reuses one fixed machine branch and PR, passes previous remote SHA as lease, updates title/body, re-enables auto-merge, and respects lock", () => inRepo(async ({ root, main, commit }) => {
  const first = commit(main, "a.txt", "a\n", "feat: first");
  const second = commit(main, "b.txt", "b\n", "feat: second");
  const body1 = path.join(root, "b1.md");
  const body2 = path.join(root, "b2.md");
  writeFileSync(body1, "## 改了什么\n- 第一批\n");
  writeFileSync(body2, "## 改了什么\n- 第一批加第二批\n");

  const branch = "land/tester/my-mac-main";
  const ref = `refs/heads/${branch}`;
  let remoteTip = "";
  const leaseCalls = [];
  const fakeGit = {
    contains: () => false,
    remoteSha: (askedRef) => (askedRef === ref ? remoteTip : ""),
    pushLease: (askedRef, expected, rev) => {
      leaseCalls.push({ ref: askedRef, expected, rev });
      assert.equal(expected, remoteTip);
      remoteTip = rev;
      return true;
    },
  };

  let openPr = null;
  const created = [];
  const edited = [];
  const autoMerged = [];
  const gh = {
    login: () => "tester",
    findPr: (head) => (openPr && openPr.head === head ? openPr : null),
    createPr: (pr) => {
      created.push(pr);
      openPr = { number: 12, url: "https://example.invalid/pull/12", head: pr.head, state: "OPEN", autoMergeOn: false };
      return openPr;
    },
    editPr: (pr) => {
      edited.push(pr);
      if (openPr) openPr.autoMergeOn = false;
    },
    openPrHeads: () => (openPr ? [{ number: openPr.number, url: openPr.url, headRefName: openPr.head, headRefOid: remoteTip }] : []),
    autoMerge: (number) => {
      autoMerged.push(number);
      if (openPr) openPr.autoMergeOn = true;
    },
  };

  let lockAcquires = 0;
  const lock = () => {
    lockAcquires += 1;
    return { ok: true, release: () => {} };
  };

  await quietly(async () => assert.equal(await land({ github: gh, git: fakeGit, host: "My-Mac", upto: first, title: "First title", bodyFile: body1, lock }), 0));
  assert.equal(created.length, 1);
  assert.equal(created[0].head, branch);
  assert.equal(created[0].title, "First title");
  assert.equal(edited.length, 0);
  assert.deepEqual(autoMerged, [12]);
  assert.equal(leaseCalls[0].expected, "");
  assert.equal(leaseCalls[0].rev, first);

  openPr.autoMergeOn = false;
  await quietly(async () => assert.equal(await land({ github: gh, git: fakeGit, host: "My-Mac", upto: second, title: "Second title", bodyFile: body2, lock }), 0));
  assert.equal(created.length, 1, "reuses the existing open PR instead of opening a second one");
  assert.equal(edited.length, 1);
  assert.equal(edited[0].number, 12);
  assert.equal(edited[0].title, "Second title");
  assert.match(edited[0].body, /第一批加第二批/);
  assert.deepEqual(autoMerged, [12, 12], "re-enables auto-merge after force-push");
  assert.equal(openPr.autoMergeOn, true);
  assert.equal(leaseCalls[1].expected, first, "force-with-lease carries previous remote SHA");
  assert.equal(leaseCalls[1].rev, second);
  assert.equal(lockAcquires, 2, "--upto shares the machine land lock");

  await quietly(async () => assert.equal(await land({ github: gh, git: fakeGit, host: "My-Mac", upto: first, title: "Rollback to first", bodyFile: body1, lock }), 0));
  assert.equal(created.length, 1);
  assert.equal(edited.length, 2);
  assert.equal(leaseCalls[2].expected, second);
  assert.equal(leaseCalls[2].rev, first);

  const busy = await quietly(async () => assert.equal(await land({
    github: gh,
    git: fakeGit,
    host: "My-Mac",
    upto: second,
    lock: () => ({ ok: false, holder: { pid: 999, cwd: "/other", startedAt: new Date().toISOString() } }),
  }), 0));
  assert.match(busy, /已经有一个整批 land 在跑（pid 999/);
  assert.equal(leaseCalls.length, 3);
}));

test("latestLandPr prefers an active OPEN fixed-branch PR over a higher-numbered closed alias PR", () => {
  const prs = new Map([
    ["land/TixXin/my-mac-main", { number: 108, state: "OPEN", url: "u108" }],
    ["land/TixXin/old-mac-main", { number: 110, state: "CLOSED", url: "u110" }],
  ]);
  const gh = { login: () => "TixXin", findPr: (head) => prs.get(head) ?? null };
  assert.equal(latestLandPr(gh, { host: "my-mac", aliases: ["old-mac"] }, "main")?.number, 108);
});

test("land skips force-push and promotes a draft PR to ready when remote already holds the equivalent verified commit", () => inRepo(async ({ root, main, commit }) => {
  const first = commit(main, "draft.txt", "ok\n", "feat: verified in draft");
  const body = path.join(root, "draft-body.md");
  writeFileSync(body, "## 改了什么\n- 草稿转正\n");
  const branch = "land/tester/my-mac-main";
  const ref = `refs/heads/${branch}`;
  const pushes = [];
  const fakeGit = {
    contains: () => false,
    remoteSha: (askedRef) => (askedRef === ref ? first : ""),
    pushLease: (...args) => {
      pushes.push(args);
      return true;
    },
  };
  const readyCalls = [];
  const edited = [];
  const autoMerged = [];
  const openPr = { number: 77, url: "https://example.invalid/pull/77", head: branch, state: "OPEN", isDraft: true, headRefOid: first };
  const gh = {
    login: () => "tester",
    findPr: (head) => (head === branch ? openPr : null),
    editPr: (pr) => edited.push(pr),
    readyPr: (n) => {
      readyCalls.push(n);
      openPr.isDraft = false;
    },
    openPrHeads: () => [{ number: 77, url: openPr.url, headRefName: branch, headRefOid: first }],
    autoMerge: (n) => autoMerged.push(n),
  };

  assert.equal(sameEffectiveCommit(first, first, main), true);
  await quietly(async () => assert.equal(await land({
    github: gh,
    git: fakeGit,
    host: "My-Mac",
    upto: first,
    title: "feat: promote draft",
    bodyFile: body,
    lock: () => ({ ok: true, release: () => {} }),
  }), 0));
  assert.equal(pushes.length, 0, "does not re-push when remote already has the equivalent commit");
  assert.equal(edited.length, 1);
  assert.equal(edited[0].title, "feat: promote draft");
  assert.deepEqual(readyCalls, [77]);
  assert.deepEqual(autoMerged, [77]);
}));
